//! Read the committed work for a managed table.

use crate::execute::scalar;
use crate::mapping::{Layout, REVISION, check_name, native, quote};
use crate::{Column, Database, Dialect, Error, Table, Value};
use kor_data::Pending;
use linqr::entity::ColType;
use linqr::{FromRow, HasKey, entity::Schema, ir::Scalar};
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
    append("__kor_job".into(), native(ColType::Text, dialect)?);
    append(REVISION.into(), native(ColType::I64, dialect)?);
    for (i, key) in source.keys().into_iter().enumerate() {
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
        // A configured binding already resolved the owner's share of the keys.
        // Only a standalone table still needs the host's declared layout.
        if self.bound.is_none() {
            self.effective_layout()?;
        }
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
    /// List pending work by job, revision and key.
    /// Reading an entry neither claims it nor marks it complete.
    pub async fn pending(&self) -> Result<Vec<Pending<T::Key>>, Error> {
        if T::Key::WIDTH != T::KEY_FIELDS.len() {
            return Err(Error::Schema);
        }
        rows(&self.db, self.work.clone(), T::schema())
            .await?
            .into_iter()
            .map(decode_key::<T>)
            .collect()
    }
}

pub(crate) async fn rows(
    db: &Database,
    work: Arc<Layout>,
    schema: &'static Schema,
) -> Result<Vec<Pending<Vec<Scalar>>>, Error> {
    let rows = db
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
        .map(|row| decode(row, db.dialect(), schema))
        .collect()
}
fn decode(
    row: Vec<Value>,
    dialect: Dialect,
    schema: &'static Schema,
) -> Result<Pending<Vec<Scalar>>, Error> {
    let mut row = row.into_iter();
    let (Some(Value::Text(name)), Some(Value::I64(revision))) = (row.next(), row.next()) else {
        return Err(Error::InvalidValue);
    };
    if revision <= 0
        || !kor_data::provider::Obligation::valid_name(&name)
        || row.len() != schema.key.len()
    {
        return Err(Error::InvalidValue);
    }
    let key = row
        .zip(schema.key)
        .map(|(value, &id)| {
            let field = schema.col(id);
            scalar(value, field.value_type(), dialect).map_err(|_| Error::InvalidValue)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Pending {
        name,
        revision,
        key,
    })
}
fn decode_key<T: HasKey>(
    Pending {
        name,
        revision,
        key,
    }: Pending<Vec<Scalar>>,
) -> Result<Pending<T::Key>, Error>
where
    T::Key: FromRow,
{
    let mut key = key.into_iter();
    let decoded = T::Key::try_from_row(&mut key).map_err(|_| Error::InvalidValue)?;
    if key.next().is_some() {
        return Err(Error::InvalidValue);
    }
    Ok(Pending {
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
            let mut row = vec![Text("publish".into()), I64(revision)];
            row.extend(key);
            decode(
                row,
                Dialect::SqliteHeadless,
                <Edition as linqr::Queryable>::schema(),
            )
            .and_then(decode_key::<Edition>)
        };
        let language = || Text("pt".into());
        let valid = read(1, vec![language(), I64(3)]).unwrap();
        assert_eq!(valid.key, ("pt".to_owned(), 3));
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
