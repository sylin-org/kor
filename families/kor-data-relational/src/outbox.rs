//! Read the committed work for a managed table, including all tenants.

use crate::execute::scalar;
use crate::mapping::{Layout, REVISION, TENANT, check_name, native, quote};
use crate::{Column, Database, Dialect, Error, Table, Value};
use kor_data::{Pending, Tenant};
use linqr::entity::ColType;
use linqr::{FromRow, HasKey};
use std::marker::PhantomData;
use std::sync::Arc;

pub(crate) fn layout(source: &Layout, dialect: Dialect) -> Result<Layout, Error> {
    let name = format!("__kor_work_{}", source.name);
    check_name(&name)?;
    let mut columns = Vec::new();
    let mut append = |name, declared| {
        columns.push(Column {
            name,
            declared,
            nullable: false,
            primary: columns.len() + 1,
        });
    };
    if source.has_tenant() {
        append(TENANT.into(), native(ColType::I64, dialect)?);
    }
    append("__kor_job".into(), native(ColType::Text, dialect)?);
    append(REVISION.into(), native(ColType::I64, dialect)?);
    // Preserve the entire business key after any legacy prefix.
    let prefix = usize::from(source.has_tenant());
    for (i, key) in source.keys().into_iter().skip(prefix).enumerate() {
        append(format!("key_{i}"), key.declared.clone());
    }
    Ok(Layout {
        name,
        columns,
        unique: Vec::new(),
    })
}

/// Administrative access to the work recorded for one table.
pub struct Outbox<T> {
    db: Database,
    work: Arc<Layout>,
    model: PhantomData<fn() -> T>,
}

impl<T: HasKey> Table<T> {
    /// Obtain a reader before handing this table to the application.
    pub fn outbox(&self) -> Result<Outbox<T>, Error> {
        self.effective_layout()?;
        let work = self.work_layout()?.ok_or(Error::Unsupported)?;
        Ok(Outbox {
            db: self.db.clone(),
            work: Arc::new(work),
            model: PhantomData,
        })
    }
}

impl<T: HasKey> Outbox<T>
where
    T::Key: FromRow,
{
    /// List pending work by job, revision and key within each scope.
    /// For unscoped tables, `Pending::tenant` keeps its compatibility default.
    /// Reading an entry neither claims it nor marks it complete.
    pub async fn pending(&self) -> Result<Vec<Pending<T::Key>>, Error> {
        if T::Key::WIDTH != T::KEY_FIELDS.len() {
            return Err(Error::Schema);
        }
        let work = self.work.clone();
        let rows = self
            .db
            .snapshot(move |session| {
                work.verify(session)?;
                let fields = work
                    .columns
                    .iter()
                    .map(|col| quote(&col.name))
                    .collect::<Vec<_>>()
                    .join(", ");
                let sql = format!(
                    "SELECT {fields} FROM {} ORDER BY {fields}",
                    quote(&work.name)
                );
                session.query(&sql, &[])
            })
            .await?;
        rows.into_iter()
            .map(|row| decode::<T>(row, self.db.dialect(), self.work.has_tenant()))
            .collect()
    }
}

fn decode<T: HasKey>(
    row: Vec<Value>,
    dialect: Dialect,
    has_tenant: bool,
) -> Result<Pending<T::Key>, Error>
where
    T::Key: FromRow,
{
    let mut row = row.into_iter();
    let tenant = if has_tenant {
        let Some(Value::I64(id)) = row.next() else {
            return Err(Error::InvalidValue);
        };
        Tenant(id)
    } else {
        Tenant::default()
    };
    let (Some(Value::Text(name)), Some(Value::I64(revision))) = (row.next(), row.next()) else {
        return Err(Error::InvalidValue);
    };
    if revision <= 0
        || name.trim().is_empty()
        || name.contains('\0')
        || row.len() != T::KEY_FIELDS.len()
    {
        return Err(Error::InvalidValue);
    }
    let mut key = row
        .zip(T::KEY_FIELDS)
        .map(|(value, &id)| {
            let field = T::schema().col(id);
            scalar(value, field.value_type(), dialect).map_err(|_| Error::InvalidValue)
        })
        .collect::<Result<Vec<_>, _>>()?
        .into_iter();
    let decoded = T::Key::try_from_row(&mut key).map_err(|_| Error::InvalidValue)?;
    if key.next().is_some() {
        return Err(Error::InvalidValue);
    }
    Ok(Pending {
        tenant,
        name,
        revision,
        key: decoded,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use Value::{I64, Null, Text};

    #[derive(linqr::Queryable)]
    struct Edition {
        #[linqr(key)]
        language: String,
        released: bool,
        #[linqr(key)]
        number: i64,
    }

    #[test]
    fn pending_work_needs_a_positive_revision_and_the_exact_typed_key() {
        let read = |revision, key: Vec<Value>| {
            let mut row = vec![I64(2), Text("publish".into()), I64(revision)];
            row.extend(key);
            decode::<Edition>(row, Dialect::SqliteHeadless, true)
        };
        let language = || Text("pt".into());
        let valid = read(1, vec![language(), I64(3)]).unwrap();
        assert_eq!(valid.key, ("pt".to_owned(), 3));
        assert_eq!(valid.tenant, Tenant(2));
        let fresh = vec![Text("publish".into()), I64(1), language(), I64(3)];
        assert_eq!(
            decode::<Edition>(fresh.clone(), Dialect::SqliteHeadless, true),
            Err(Error::InvalidValue)
        );
        let unscoped = decode::<Edition>(fresh, Dialect::SqliteHeadless, false).unwrap();
        assert_eq!(unscoped.key, valid.key);
        assert_eq!(unscoped.tenant, Tenant::default());
        for (revision, key) in [
            (0, vec![language(), I64(3)]),
            (1, vec![language()]),
            (1, vec![language(), I64(3), I64(4)]),
            (1, vec![language(), Null]),
            (1, vec![I64(3), language()]),
        ] {
            assert_eq!(read(revision, key), Err(Error::InvalidValue));
        }
    }
}
