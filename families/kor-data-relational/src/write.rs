//! Each write compares and advances the revision in the modifying statement.

use crate::mapping::{ARCHIVED, Layout, REVISION, quote};
use crate::{Database, Dialect, Error, Session, Table, Value, contract};
use kor_data::Tenant;
use kor_data::provider::{Intent, Partition, Proposal, StagedWrite, Write};
use linqr::ir::Scalar;
use linqr::policy::Policy;
use linqr::{BoxFuture, HasKey};
use linqr_store::sql::{check_relational_scalar, scalar_to_relational};
use std::any::Any;
use std::sync::Arc;

impl<T: HasKey> Write<T> for Table<T> {
    #[cfg(feature = "storage")]
    fn destination(
        &self,
        partition: &Partition,
        field: linqr::ir::FieldId,
        requested: Option<&'static str>,
    ) -> Result<Option<&'static str>, kor_data::Error> {
        self.partition_layout(partition, kor_data::retains::<T>()?)?;
        self.destination_for(field, requested)
    }

    fn stage(&self, proposal: Proposal<'_, T>) -> Result<Box<dyn StagedWrite>, kor_data::Error> {
        let retained = proposal.retained();
        let (partition, values, intent, policy) = proposal.into_parts();
        // A group needs final-state checks and coordinated publication before
        // it can include relationships, durable reactions or external content.
        if !matches!(intent, Intent::Edit(_))
            || self.limit.is_some()
            || !self.reactions.is_empty()
            || !kor_data::provider::content_fields::<T>().is_empty()
        {
            return Err(kor_data::Error::Incompatible);
        }
        Ok(Box::new(StagedEdit {
            db: self.db.clone(),
            edit: self.prepare_write(&partition, retained, values, intent, policy)?,
        }))
    }

    fn write(&self, proposal: Proposal<'_, T>) -> BoxFuture<'static, Result<i64, kor_data::Error>> {
        #[cfg(feature = "blob")]
        let record = proposal.record();
        let retained = proposal.retained();
        let (partition, values, intent, policy) = proposal.into_parts();
        #[cfg(feature = "blob")]
        let tenant = partition.tenant.unwrap_or_default();
        #[cfg(feature = "blob")]
        let content = self.content(record, intent);
        let db = self.db.clone();
        let dialect = db.dialect();
        let prepared = self.prepare_write(&partition, retained, values, intent, policy);
        let limit = self.limit.clone();
        let changes = self.changes();
        Box::pin(async move {
            let mut write = prepared?;
            let changes = changes?;
            #[cfg(feature = "blob")]
            let content =
                crate::content::prepare(content?, tenant, &db, intent, &write.params).await?;
            let result = db
                .transaction(move |session| {
                    let retention = write.verify(session, dialect, limit.as_deref())?;
                    let affected = match &limit {
                        Some(limit) => {
                            limit.affected(session, &write.layout, &write.params, intent)?
                        }
                        None => None,
                    };
                    let prior = changes
                        .map(|work| {
                            work.before(session, &write.layout, dialect, &write.params, intent)
                        })
                        .transpose()?;
                    let stamp = write.execute(session, dialect)?;
                    if let (Some(limit), Some(parent)) = (limit, affected) {
                        limit.check(session, &partition, parent, retention)?;
                    }
                    #[cfg(feature = "blob")]
                    if let Some(content) = &content {
                        content.commit(session, dialect, tenant)?;
                    }
                    if let Some(prior) = prior {
                        prior.reconcile(session, stamp)?;
                    }
                    // Keep private storage access on this worker until COMMIT,
                    // including when the caller has already dropped its future.
                    #[cfg(feature = "blob")]
                    return Ok((stamp, content));
                    #[cfg(not(feature = "blob"))]
                    Ok(stamp)
                })
                .await?;
            #[cfg(feature = "blob")]
            let result = result.0;
            Ok(result)
        })
    }
}

// Keep only owned SQL inputs once the policy and model have been checked.
// This lets one transaction apply edits to different types of record.
struct Prepared {
    layout: Arc<Layout>,
    description: Vec<u8>,
    intent: Intent,
    sql: String,
    params: Vec<Value>,
}

impl<T: HasKey> Table<T> {
    fn prepare_write(
        &self,
        partition: &Partition,
        retained: bool,
        values: Vec<Scalar>,
        intent: Intent,
        policy: &Policy<T>,
    ) -> Result<Prepared, kor_data::Error> {
        if matches!(intent, Intent::Delete(_))
            && (retained || !kor_data::provider::content_fields::<T>().is_empty())
        {
            return Err(kor_data::Error::Incompatible);
        }
        let layout = self.partition_layout(partition, retained)?;
        let description = self.requirements(policy)?;
        let tenant = layout
            .has_tenant()
            .then_some(partition.tenant.unwrap_or_default());
        let mut params = bind::<T>(tenant, values, intent, self.db.dialect())?;
        params.extend(
            partition
                .keys
                .iter()
                .map(|(_, v)| Value::Bytes(v.as_bytes().to_vec())),
        );
        Ok(Prepared {
            sql: statement(&layout, intent, self.db.dialect()),
            layout,
            description,
            intent,
            params,
        })
    }
}

impl Prepared {
    fn verify(
        &mut self,
        session: &mut dyn Session,
        dialect: Dialect,
        limit: Option<&crate::limit::Bound>,
    ) -> Result<crate::limit::Retention, Error> {
        let layout = &self.layout;
        layout.verify(session)?;
        let deleting = matches!(self.intent, Intent::Delete(_));
        let (seed, actual) = contract::locked(session, dialect, &layout.name, deleting)?;
        let retention = match limit {
            Some(limit) => limit.retention(layout, &self.description, &actual)?,
            None if actual == self.description => crate::limit::Retention::default(),
            None => return Err(Error::Incompatible),
        };
        match self.intent {
            Intent::Create | Intent::Replace => {
                self.params[layout.offset() - 1] = Value::I64(seed);
            }
            Intent::Delete(observed) => {
                contract::retire(session, dialect, &layout.name, seed, actual, observed)?;
            }
            _ => {}
        }
        Ok(retention)
    }

    fn execute(&self, session: &mut dyn Session, dialect: Dialect) -> Result<i64, Error> {
        let rows = session.query(&self.sql, &self.params)?;
        if rows.is_empty() && self.intent == Intent::Replace && self.layout.retained() {
            return Err(Error::Conflict);
        }
        if let Intent::Delete(old) = self.intent {
            return match rows.as_slice() {
                [] => {
                    // Only a failed delete pays for distinguishing a stale
                    // observation from unsaved local edits. No extra baseline.
                    let mut args = Vec::new();
                    let key = self.layout.key_filter(dialect, &self.params, &mut args);
                    let sql = format!(
                        "SELECT {} FROM {} WHERE {key}",
                        quote(REVISION),
                        quote(&self.layout.name)
                    );
                    match session.query(&sql, &args)?.as_slice() {
                        [row] if row.as_slice() == [Value::I64(old)] => Err(Error::UnsavedChanges),
                        _ => Err(Error::Conflict),
                    }
                }
                [row] if row.as_slice() == [Value::I64(old)] => {
                    old.checked_add(1).ok_or(Error::InvalidValue)
                }
                _ => Err(Error::InvalidValue),
            };
        }
        let stamp = revision(&rows, self.intent)?;
        if self.intent == Intent::Create
            && self.params[self.layout.offset() - 1] != Value::I64(stamp)
        {
            return Err(Error::InvalidValue);
        }
        Ok(stamp)
    }
}

struct StagedEdit {
    db: Database,
    edit: Prepared,
}

impl StagedWrite for StagedEdit {
    fn commit(
        self: Box<Self>,
        rest: Vec<Box<dyn StagedWrite>>,
    ) -> BoxFuture<'static, Result<Vec<i64>, kor_data::Error>> {
        Box::pin(async move {
            let Self { db, edit } = *self;
            let mut edits = Vec::with_capacity(rest.len() + 1);
            edits.push(edit);
            // Verify the family and the exact connection factory of every
            // participant before opening even the first session.
            for next in rest {
                let erased: Box<dyn Any + Send> = next;
                let other = erased
                    .downcast::<Self>()
                    .map_err(|_| kor_data::Error::SplitTransaction)?;
                if !Arc::ptr_eq(&db.open, &other.db.open) || db.owner != other.db.owner {
                    return Err(kor_data::Error::SplitTransaction);
                }
                edits.push(other.edit);
            }
            let dialect = db.dialect();
            db.transaction(move |session| {
                edits
                    .into_iter()
                    .map(|mut edit| {
                        edit.verify(session, dialect, None)?;
                        edit.execute(session, dialect)
                    })
                    .collect::<Result<Vec<_>, Error>>()
            })
            .await
            .map_err(Into::into)
        })
    }
}

// Slots follow Layout for every intent. The revision immediately precedes
// the first model field, whether or not the table carries a legacy tenant.
fn bind<T: HasKey>(
    tenant: Option<Tenant>,
    values: Vec<Scalar>,
    intent: Intent,
    dialect: Dialect,
) -> Result<Vec<Value>, Error> {
    let revision = match intent {
        Intent::Create | Intent::Replace => 1,
        Intent::Edit(n) | Intent::Archive(n) | Intent::Restore(n) | Intent::Delete(n)
            if (1..i64::MAX).contains(&n) =>
        {
            n
        }
        _ => return Err(Error::InvalidValue),
    };
    let fields = &T::schema().columns;
    if values.len() != fields.len() {
        return Err(Error::InvalidValue);
    }
    let mut params = Vec::with_capacity(fields.len() + 1 + usize::from(tenant.is_some()));
    if let Some(tenant) = tenant {
        params.push(Value::I64(tenant.0));
    }
    params.push(Value::I64(revision));
    for (field, value) in fields.iter().zip(&values) {
        if !(field.domain.contains(value) || (field.nullable && matches!(value, Scalar::Null))) {
            return Err(Error::InvalidValue);
        }
        check_relational_scalar(value, params.len()).map_err(|_| Error::InvalidValue)?;
        params.push(
            scalar_to_relational(value, dialect.capabilities()).map_err(|_| Error::InvalidValue)?,
        );
    }
    Ok(params)
}

fn statement(layout: &Layout, intent: Intent, dialect: Dialect) -> String {
    let slot = |i| crate::mapping::slot(dialect, i);
    let table = quote(&layout.name);
    let revision = quote(REVISION);
    let archived = quote(ARCHIVED);
    let live = if layout.retained() {
        format!(" AND NOT _old.{archived}")
    } else {
        String::new()
    };
    let changes = || {
        layout
            .columns
            .iter()
            .enumerate()
            .filter(|(_, c)| c.primary == 0 && c.name != ARCHIVED)
            .map(|(i, c)| {
                let name = quote(&c.name);
                if c.name == REVISION {
                    format!("{name} = _old.{name} + 1")
                } else if intent == Intent::Replace {
                    format!("{name} = excluded.{name}")
                } else {
                    format!("{name} = {}", slot(i))
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut sql = match intent {
        Intent::Edit(_) => {
            let guards = layout
                .columns
                .iter()
                .enumerate()
                .filter(|(_, c)| c.primary != 0 || c.name == REVISION)
                .map(|(i, c)| format!("{} = {}", quote(&c.name), slot(i)))
                .collect::<Vec<_>>()
                .join(" AND ");
            format!(
                "UPDATE {table} AS _old SET {} WHERE {guards}{live}",
                changes()
            )
        }
        Intent::Archive(_) | Intent::Restore(_) | Intent::Delete(_) => {
            // Compare the complete proposal, including nullable fields. A dirty
            // handle must neither smuggle in edits nor discard them on success.
            let comparison = if dialect == Dialect::Postgres {
                "IS NOT DISTINCT FROM"
            } else {
                "IS"
            };
            let guards = layout
                .columns
                .iter()
                .enumerate()
                .filter(|(_, c)| c.name != ARCHIVED)
                .map(|(i, c)| format!("{} {comparison} {}", quote(&c.name), slot(i)))
                .collect::<Vec<_>>()
                .join(" AND ");
            if matches!(intent, Intent::Delete(_)) {
                return format!("DELETE FROM {table} WHERE {guards} RETURNING {revision}");
            }
            let prior = if matches!(intent, Intent::Restore(_)) {
                "TRUE"
            } else {
                "FALSE"
            };
            format!(
                "UPDATE {table} SET {archived} = NOT {archived}, {revision} = {revision} + 1 WHERE {guards} AND {archived} = {prior}"
            )
        }
        Intent::Create | Intent::Replace => {
            let names = layout
                .columns
                .iter()
                .map(|c| quote(&c.name))
                .collect::<Vec<_>>()
                .join(", ");
            let slots = layout
                .columns
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    if c.name == ARCHIVED {
                        "FALSE".to_owned()
                    } else {
                        slot(i)
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            let mut insert = format!("INSERT INTO {table} AS _old ({names}) VALUES ({slots})");
            if intent == Intent::Replace {
                let keys = layout
                    .keys()
                    .iter()
                    .map(|c| quote(&c.name))
                    .collect::<Vec<_>>()
                    .join(", ");
                // Guard before incrementing. SQLite can promote an overflowing
                // integer to REAL while PostgreSQL fails the statement.
                insert.push_str(&format!(
                    " ON CONFLICT ({keys}) DO UPDATE SET {} WHERE _old.{revision} > 0 AND _old.{revision} < {}{live}",
                    changes(), i64::MAX
                ));
            }
            insert
        }
    };
    sql.push_str(&format!(" RETURNING {revision}"));
    sql
}

fn revision(rows: &[Vec<Value>], intent: Intent) -> Result<i64, Error> {
    let row = match rows {
        [] if matches!(
            intent,
            Intent::Edit(_) | Intent::Archive(_) | Intent::Restore(_)
        ) =>
        {
            return Err(Error::Conflict);
        }
        [row] => row,
        _ => return Err(Error::InvalidValue),
    };
    let [Value::I64(n)] = row.as_slice() else {
        return Err(Error::InvalidValue);
    };
    match intent {
        Intent::Create | Intent::Replace if *n > 0 => Ok(*n),
        Intent::Edit(expected) | Intent::Archive(expected) | Intent::Restore(expected)
            if expected.checked_add(1) == Some(*n) =>
        {
            Ok(*n)
        }
        _ => Err(Error::InvalidValue),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use linqr::Queryable;

    #[derive(Queryable)]
    struct Entry {
        #[linqr(key)]
        shelf: String,
        available: bool,
        #[linqr(key)]
        number: u64,
        note: Option<String>,
    }

    #[test]
    fn parameters_keep_declaration_order_and_the_full_observed_revision() {
        let entry = Entry {
            shelf: "B".into(),
            available: true,
            number: 12,
            note: None,
        };
        for (dialect, flag) in [
            (Dialect::Postgres, Value::Bool(true)),
            (Dialect::SqliteHeadless, Value::I64(1)),
        ] {
            let values = entry.try_leaf_scalars().unwrap();
            let intent = Intent::Edit(i64::MAX - 1);
            let params = bind::<Entry>(Some(Tenant(42)), values.clone(), intent, dialect).unwrap();
            let fresh = bind::<Entry>(None, values, intent, dialect).unwrap();
            assert_eq!(fresh, params[1..]);
            assert_eq!(
                params,
                [
                    Value::I64(42),
                    Value::I64(i64::MAX - 1),
                    Value::Text("B".into()),
                    flag,
                    Value::I64(12),
                    Value::Null,
                ]
            );
        }
    }

    #[test]
    fn refuse_revision_and_unsigned_overflow_before_submitting_a_write() {
        let mut entry = Entry {
            shelf: "B".into(),
            available: true,
            number: 12,
            note: None,
        };
        let check = |entry: &Entry, intent| {
            bind::<Entry>(
                None,
                entry.try_leaf_scalars().unwrap(),
                intent,
                Dialect::Postgres,
            )
        };
        assert_eq!(
            check(&entry, Intent::Edit(i64::MAX)),
            Err(Error::InvalidValue)
        );
        entry.number = i64::MAX as u64 + 1;
        assert_eq!(check(&entry, Intent::Create), Err(Error::InvalidValue));
    }

    #[test]
    fn an_edit_must_return_exactly_one_successor_or_conflict() {
        let edit = Intent::Edit(i64::MAX - 1);
        assert_eq!(revision(&[], edit), Err(Error::Conflict));
        assert_eq!(
            revision(&[vec![Value::I64(1)]], edit),
            Err(Error::InvalidValue)
        );
        assert_eq!(revision(&[vec![Value::I64(i64::MAX)]], edit), Ok(i64::MAX));
        assert_eq!(revision(&[], Intent::Replace), Err(Error::InvalidValue));
    }
}
