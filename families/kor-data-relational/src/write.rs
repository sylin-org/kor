//! Bind the requested operation to its keys and selected partition.

mod group;

use crate::mapping::{ARCHIVED, Layout, REVISION, quote};
use crate::transaction::Operation;
use crate::{Dialect, Error, Session, Table, Value, contract};
use kor_data::Tenant;
use kor_data::provider::{Group, Intent, Partition, Proposal, Write};
use linqr::ir::Scalar;
use linqr::policy::Policy;
use linqr::{BoxFuture, HasKey};
use linqr_store::sql::{check_relational_scalar, scalar_to_relational};
use std::any::Any;
use std::sync::Arc;

impl<T: HasKey> Write<T> for Table<T> {
    fn group(
        self: Arc<Self>,
        partition: &Partition,
        intent: Intent,
        retained: bool,
    ) -> Option<Group<T>> {
        group::plan(self, partition, intent, retained)
    }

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

    fn move_from(
        &self,
        source: &dyn Write<T>,
        remove: Proposal<'_, T>,
        create: Proposal<'_, T>,
    ) -> Result<BoxFuture<'static, Result<(), kor_data::Error>>, kor_data::Error> {
        let source = (source as &dyn Any)
            .downcast_ref::<Self>()
            .ok_or(kor_data::Error::SplitTransaction)?;
        let db = self.db.clone();
        if !Arc::ptr_eq(&db.open, &source.db.open) || db.owner != source.db.owner {
            return Err(kor_data::Error::SplitTransaction);
        }
        if self.has_auxiliary() || source.has_auxiliary() || remove.retained() || create.retained()
        {
            return Err(kor_data::Error::Incompatible);
        }
        let (from, stored, delete, old_policy) = remove.into_parts();
        let (to, proposed, insert, new_policy) = create.into_parts();
        let (Intent::Delete, Intent::Create) = (delete, insert) else {
            return Err(kor_data::Error::Incompatible);
        };
        let mut retire = source.prepare_write(from, false, stored, delete, old_policy)?;
        let mut save = self.prepare_write(to, false, proposed, insert, new_policy)?;
        // Both statements share one savepoint. A caller can handle a
        // collision or a stale source and still commit unrelated work.
        Ok(Box::pin(async move {
            let dialect = db.dialect();
            db.managed(Operation::Write, move |session, parents| {
                save.verify(session, dialect, parents)?;
                save.execute(session, dialect)?;
                retire.verify(session, dialect, parents)?;
                retire.execute(session, dialect)?;
                Ok(())
            })
            .await
        }))
    }

    fn write(&self, proposal: Proposal<'_, T>) -> BoxFuture<'static, Result<(), kor_data::Error>> {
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
        let prepared = self.prepare_write(partition, retained, values, intent, policy);
        let changes = self.changes();
        let standalone = !self.can_enlist();
        Box::pin(async move {
            if standalone && kor_data::provider::in_transaction() {
                return Err(kor_data::Error::SplitTransaction);
            }
            let mut write = prepared?;
            let changes = changes?;
            #[cfg(feature = "blob")]
            let content = crate::content::prepare(content?, tenant, &db).await?;
            db.managed(Operation::Write, move |session, parents| {
                write.verify(session, dialect, parents)?;
                let prior = changes
                    .map(|work| work.before(session, &write.layout, dialect, &write.params, intent))
                    .transpose()?;
                let stamp = write.execute(session, dialect)?;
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
                return Ok(content);
                #[cfg(not(feature = "blob"))]
                Ok(())
            })
            .await?;
            Ok(())
        })
    }
}

// Keep only owned SQL inputs once the policy and model have been checked.
// A move needs both statements ready before it opens the destination.
struct Prepared {
    relation: Option<(Arc<crate::limit::Bound>, Partition)>,
    layout: Arc<Layout>,
    description: Vec<u8>,
    intent: Intent,
    sql: String,
    params: Vec<Value>,
}

impl<T: HasKey> Table<T> {
    fn prepare_write(
        &self,
        partition: Partition,
        retained: bool,
        values: Vec<Scalar>,
        intent: Intent,
        policy: &Policy<T>,
    ) -> Result<Prepared, kor_data::Error> {
        if matches!(intent, Intent::Delete)
            && (retained || !kor_data::provider::content_fields::<T>().is_empty())
        {
            return Err(kor_data::Error::Incompatible);
        }
        let layout = self.partition_layout(&partition, retained)?;
        let description = self.requirements(policy)?;
        let params = self.parameters(&layout, &partition, values)?;
        Ok(Prepared {
            relation: self.limit.clone().map(|bound| (bound, partition)),
            sql: statement(&layout, intent, self.db.dialect(), 1),
            layout,
            description,
            intent,
            params,
        })
    }

    fn parameters(
        &self,
        layout: &Layout,
        partition: &Partition,
        values: Vec<Scalar>,
    ) -> Result<Vec<Value>, Error> {
        let tenant = layout
            .has_tenant()
            .then_some(partition.tenant.unwrap_or_default());
        let mut params = bind::<T>(tenant, values, self.db.dialect())?;
        params.extend(
            partition
                .keys
                .iter()
                .map(|(_, v)| Value::Bytes(v.as_bytes().to_vec())),
        );
        Ok(params)
    }
}

// Capture the affected parent before changing the row. Check it against
// the final state after the last write, including a parent created later.
pub(crate) struct Parent {
    bound: Arc<crate::limit::Bound>,
    partition: Partition,
    key: Value,
    retention: crate::limit::Retention,
}

impl Parent {
    fn same_as(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.bound, &other.bound)
            && (self.bound.shared || self.partition == other.partition)
            && self.key == other.key
    }

    fn check(self, session: &mut dyn Session) -> Result<(), Error> {
        self.bound
            .check(session, &self.partition, self.key, self.retention)
    }

    pub(crate) fn check_all(parents: Vec<Self>, session: &mut dyn Session) -> Result<(), Error> {
        for parent in parents {
            parent.check(session)?;
        }
        Ok(())
    }
}

impl Prepared {
    fn verify(
        &mut self,
        session: &mut dyn Session,
        dialect: Dialect,
        parents: &mut Vec<Parent>,
    ) -> Result<(), Error> {
        let layout = &self.layout;
        layout.verify(session)?;
        let deleting = matches!(self.intent, Intent::Delete);
        let (seed, actual) = contract::locked(session, dialect, &layout.name, deleting)?;
        let affected = match self.relation.take() {
            Some((bound, partition)) => {
                let retention = bound.retention(layout, &self.description, &actual)?;
                bound
                    .affected(session, layout, &self.params, self.intent)?
                    .map(|key| Parent {
                        bound,
                        partition,
                        key,
                        retention,
                    })
            }
            None if actual == self.description => None,
            None => return Err(Error::Incompatible),
        };
        if matches!(self.intent, Intent::Create | Intent::Replace) {
            self.params[layout.offset() - 1] = Value::I64(seed);
        }
        if let Some(parent) = affected
            && !parents.iter().any(|other| parent.same_as(other))
        {
            parents.push(parent);
        }
        Ok(())
    }

    fn execute(&self, session: &mut dyn Session, dialect: Dialect) -> Result<i64, Error> {
        let mut payload;
        let params = if matches!(self.intent, Intent::Create | Intent::Replace) {
            &self.params
        } else {
            // Archive and delete carry only the model and scope fields.
            payload = self.params.clone();
            payload.remove(self.layout.offset() - 1);
            &payload
        };
        let rows = session.query(&self.sql, params)?;
        if rows.is_empty() && !matches!(self.intent, Intent::Create | Intent::Replace) {
            let mut args = Vec::new();
            let key = self.layout.key_filter(dialect, &self.params, &mut args);
            let sql = format!(
                "SELECT CAST(1 AS BIGINT) FROM {} WHERE {key}",
                quote(&self.layout.name)
            );
            return if session.query(&sql, &args)?.is_empty() {
                Err(Error::Conflict)
            } else {
                Err(Error::UnsavedChanges)
            };
        }
        if rows.is_empty() && self.intent == Intent::Replace && self.layout.retained() {
            return Err(Error::Conflict);
        }
        let [row] = rows.as_slice() else {
            return Err(Error::InvalidValue);
        };
        let stamp = revision(row)?;
        if self.intent == Intent::Delete {
            // Retire the sequence the database actually removed. The caller supplies no version.
            let (seed, required) = contract::locked(session, dialect, &self.layout.name, true)?;
            contract::retire(session, dialect, &self.layout.name, seed, required, stamp)?;
            return stamp.checked_add(1).ok_or(Error::InvalidValue);
        }
        Ok(stamp)
    }
}

fn bind<T: HasKey>(
    tenant: Option<Tenant>,
    values: Vec<Scalar>,
    dialect: Dialect,
) -> Result<Vec<Value>, Error> {
    let fields = &T::schema().columns;
    if values.len() != fields.len() {
        return Err(Error::InvalidValue);
    }
    let mut params = Vec::with_capacity(fields.len() + 1 + usize::from(tenant.is_some()));
    if let Some(tenant) = tenant {
        params.push(Value::I64(tenant.0));
    }
    params.push(Value::I64(1));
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

fn statement(layout: &Layout, intent: Intent, dialect: Dialect, count: usize) -> String {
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
            .filter(|c| c.primary == 0 && c.name != ARCHIVED)
            .map(|c| {
                let name = quote(&c.name);
                if c.name == REVISION {
                    format!("{name} = _old.{name} + 1")
                } else {
                    format!("{name} = excluded.{name}")
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut sql = match intent {
        Intent::Archive | Intent::Restore | Intent::Delete => {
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
                .filter(|(_, c)| c.name != ARCHIVED && c.name != REVISION)
                .enumerate()
                .map(|(i, (_, c))| format!("{} {comparison} {}", quote(&c.name), slot(i)))
                .collect::<Vec<_>>()
                .join(" AND ");
            if matches!(intent, Intent::Delete) {
                return format!("DELETE FROM {table} WHERE {guards} RETURNING {revision}");
            }
            let prior = if matches!(intent, Intent::Restore) {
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
            let width = layout.columns.len() - usize::from(layout.retained());
            let values = (0..count)
                .map(|row| {
                    let start = row * width;
                    let mut fields = (start..start + width).map(slot).collect::<Vec<_>>();
                    if layout.retained() {
                        fields.push("FALSE".to_owned());
                    }
                    format!("({})", fields.join(", "))
                })
                .collect::<Vec<_>>()
                .join(", ");
            let mut insert = format!("INSERT INTO {table} AS _old ({names}) VALUES {values}");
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

fn revision(row: &[Value]) -> Result<i64, Error> {
    match row {
        [Value::I64(n)] if *n > 0 => Ok(*n),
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
    fn parameters_keep_declaration_order_without_a_caller_revision() {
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
            let params = bind::<Entry>(Some(Tenant(42)), values.clone(), dialect).unwrap();
            let fresh = bind::<Entry>(None, values, dialect).unwrap();
            assert_eq!(fresh, params[1..]);
            assert_eq!(
                params,
                [
                    Value::I64(42),
                    Value::I64(1),
                    Value::Text("B".into()),
                    flag,
                    Value::I64(12),
                    Value::Null,
                ]
            );
        }
    }

    #[test]
    fn refuse_unsigned_overflow_before_submitting_a_write() {
        let mut entry = Entry {
            shelf: "B".into(),
            available: true,
            number: 12,
            note: None,
        };
        entry.number = i64::MAX as u64 + 1;
        assert_eq!(
            bind::<Entry>(None, entry.try_leaf_scalars().unwrap(), Dialect::Postgres),
            Err(Error::InvalidValue)
        );
    }
}
