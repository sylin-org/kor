//! The allocation lives in the database. Two connection strings, schemas or
//! store names do not establish exclusive use.
use crate::{Database, Dialect, Error, Session, Value};

impl Database {
    /// Assign a fresh database to one scope value before making it available
    /// to applications. Never infer an assignment from a connection string.
    /// Provision the resource offline. This operation cannot reassign a store.
    pub async fn dedicate(&self, axis: &str, value: &str) -> Result<Self, Error> {
        let token = kor_data::provider::ownership(axis, value).map_err(|_| Error::InvalidValue)?;
        let (check, create, insert) = match self.dialect() {
            Dialect::SqliteHeadless => (
                "SELECT name FROM main.sqlite_schema WHERE name NOT GLOB 'sqlite_*' LIMIT 1",
                "CREATE TABLE main.__kor_owner (allocation TEXT PRIMARY KEY NOT NULL) STRICT",
                "INSERT INTO main.__kor_owner VALUES (?1)",
            ),
            Dialect::Postgres => (
                "SELECT c.relname::text FROM pg_catalog.pg_class c
                 JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
                 WHERE left(n.nspname,3) <> 'pg_' AND n.nspname <> 'information_schema'
                 AND c.relkind IN ('r','v','p','m','f') LIMIT 1",
                "CREATE TABLE public.__kor_owner (allocation TEXT COLLATE \"C\" PRIMARY KEY NOT NULL)",
                "INSERT INTO public.__kor_owner VALUES ($1)",
            ),
            _ => return Err(Error::Unsupported),
        };
        let mut assigned = self.clone();
        assigned.owner = Some(token.as_str().into());
        self.transaction(move |session| {
            if !session.query(check, &[])?.is_empty() {
                return Err(Error::Incompatible);
            }
            session.execute(create, &[])?;
            session.execute(insert, &[Value::Text(token)])?;
            Ok(())
        })
        .await?;
        Ok(assigned)
    }
}

// Check every newly opened session. A different default schema must not
// hide a PostgreSQL database's assignment from another binding.
pub(super) fn verify(
    session: &mut dyn Session,
    owner: Option<&str>,
    dialect: Dialect,
) -> Result<(), Error> {
    let (exists, read) = match dialect {
        Dialect::SqliteHeadless => (
            !session.columns("__kor_owner")?.is_empty(),
            "SELECT allocation FROM main.__kor_owner",
        ),
        Dialect::Postgres => {
            let check =
                "SELECT 1::bigint WHERE pg_catalog.to_regclass('public.__kor_owner') IS NOT NULL";
            (
                !session.query(check, &[])?.is_empty(),
                "SELECT allocation FROM public.__kor_owner",
            )
        }
        _ => return Err(Error::Unsupported),
    };
    match (exists, owner) {
        (false, None) => Ok(()),
        (true, Some(expected)) => {
            let rows = session.query(read, &[])?;
            let [row] = rows.as_slice() else {
                return Err(Error::Incompatible);
            };
            match row.as_slice() {
                [Value::Text(actual)] if actual == expected => Ok(()),
                _ => Err(Error::Incompatible),
            }
        }
        _ => Err(Error::Incompatible),
    }
}
