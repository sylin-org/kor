//! Each write compares and advances the revision in the modifying statement.

use crate::mapping::{Layout, REVISION, quote};
use crate::{Dialect, Error, Table, Value, contract};
use kor_data::Tenant;
use kor_data::provider::{Intent, Proposal, Write};
use linqr::ir::Scalar;
use linqr::{BoxFuture, HasKey};
use linqr_store::sql::{check_relational_scalar, scalar_to_relational};

impl<T: HasKey> Write<T> for Table<T> {
    #[cfg(feature = "storage")]
    fn destination(
        &self,
        partition: &kor_data::provider::Partition,
        field: linqr::ir::FieldId,
        requested: Option<&'static str>,
    ) -> Result<Option<&'static str>, kor_data::Error> {
        self.scoped_layout(partition.keys.iter().map(|key| key.0))?;
        self.destination_for(field, requested)
    }

    fn write(&self, proposal: Proposal<'_, T>) -> BoxFuture<'static, Result<i64, kor_data::Error>> {
        #[cfg(feature = "blob")]
        let record = proposal.record();
        let (partition, values, intent, policy) = proposal.into_parts();
        let tenant = partition.tenant;
        #[cfg(feature = "blob")]
        let content = self.content(record, intent);
        let db = self.db.clone();
        let dialect = db.dialect();
        let layout = self.scoped_layout(partition.keys.iter().map(|key| key.0));
        let description = self.requirements(policy);
        let limit = self.limit.clone();
        let changes = self.changes();
        Box::pin(async move {
            let layout = layout?;
            let description = description?;
            let changes = changes?;
            let mut params = bind::<T>(tenant, values, intent, dialect)?;
            params.extend(
                partition
                    .keys
                    .iter()
                    .map(|(_, v)| Value::Bytes(v.as_bytes().to_vec())),
            );
            let sql = statement(&layout, intent, dialect);
            #[cfg(feature = "blob")]
            let content = crate::content::prepare(content?, tenant, &db, intent, &params).await?;
            let result = db
                .transaction(move |session| {
                    layout.verify(session)?;
                    contract::check(session, dialect, &layout.name, &description)?;
                    let affected = match &limit {
                        Some(limit) => limit.affected(session, &layout, &params, intent)?,
                        None => None,
                    };
                    let prior = changes
                        .map(|work| work.before(session, &layout, dialect, &params, intent))
                        .transpose()?;
                    let rows = session.query(&sql, &params)?;
                    let stamp = revision(&rows, intent)?;
                    if let (Some(limit), Some(parent)) = (limit, affected) {
                        limit.check(session, &partition, parent)?;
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

// Slots follow Layout for every intent. An edit uses slot two to compare
// the observed revision. Inserts use it to start the new row at one.
fn bind<T: HasKey>(
    tenant: Tenant,
    values: Vec<Scalar>,
    intent: Intent,
    dialect: Dialect,
) -> Result<Vec<Value>, Error> {
    let revision = match intent {
        Intent::Create | Intent::Replace => 1,
        Intent::Edit(n) if (1..i64::MAX).contains(&n) => n,
        Intent::Edit(_) => return Err(Error::InvalidValue),
    };
    let fields = &T::schema().columns;
    if values.len() != fields.len() {
        return Err(Error::InvalidValue);
    }
    let mut params = Vec::with_capacity(fields.len() + 2);
    params.extend([Value::I64(tenant.0), Value::I64(revision)]);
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
    let changes = || {
        layout
            .columns
            .iter()
            .enumerate()
            .filter(|(_, c)| c.primary == 0)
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
            format!("UPDATE {table} AS _old SET {} WHERE {guards}", changes())
        }
        Intent::Create | Intent::Replace => {
            let names = layout
                .columns
                .iter()
                .map(|c| quote(&c.name))
                .collect::<Vec<_>>()
                .join(", ");
            let slots = (0..layout.columns.len())
                .map(slot)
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
                    " ON CONFLICT ({keys}) DO UPDATE SET {} WHERE _old.{revision} > 0 AND _old.{revision} < {}",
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
        [] if matches!(intent, Intent::Edit(_)) => return Err(Error::Conflict),
        [row] => row,
        _ => return Err(Error::InvalidValue),
    };
    let [Value::I64(n)] = row.as_slice() else {
        return Err(Error::InvalidValue);
    };
    match intent {
        Intent::Create if *n == 1 => Ok(*n),
        Intent::Replace if *n > 0 => Ok(*n),
        Intent::Edit(expected) if expected.checked_add(1) == Some(*n) => Ok(*n),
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
            let params =
                bind::<Entry>(Tenant(42), values, Intent::Edit(i64::MAX - 1), dialect).unwrap();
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
                Tenant(7),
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
