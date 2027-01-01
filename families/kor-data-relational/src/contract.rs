//! A writer compares its required rules under the same lock as the edit.
//! Persist the compiled condition and its exact parameters, never just a
//! value-free plan. Changes to advisory text do not alter this contract.

use linqr::policy::Policy;
use linqr::{Fetch, HasKey};
use linqr_store::sql::{bind_relational_params, column_name, compile_relational};
use linqr_store::{lower_to_physical, schema_fingerprint};

use crate::{Dialect, Error, Session, Value};

pub(crate) fn segment(bytes: &mut Vec<u8>, part: &[u8]) {
    bytes.extend_from_slice(&(part.len() as u64).to_be_bytes());
    bytes.extend_from_slice(part);
}

pub(crate) fn describe<T: HasKey>(policy: &Policy<T>, dialect: Dialect) -> Result<Vec<u8>, Error> {
    let layout = schema_fingerprint(T::schema(), "kor/relational/1", column_name)
        .map_err(|_| Error::Schema)?;
    let required = policy.passing();
    check_fields(&required)?;
    let (plan, params) =
        lower_to_physical(None, &required, Fetch::All).map_err(|_| Error::Unsupported)?;
    let compiled = compile_relational(&plan, dialect, false).map_err(|_| Error::Unsupported)?;
    let sql = compiled
        .render_sql_with_tables(dialect.capabilities().placeholder_style, &["row"])
        .map_err(|_| Error::Unsupported)?;
    let values = bind_relational_params(&compiled.binds, &params, dialect)
        .map_err(|_| Error::Unsupported)?;
    let mut bytes = Vec::new();
    segment(&mut bytes, layout.as_bytes());
    segment(&mut bytes, sql.as_bytes());
    encode(&mut bytes, values)?;
    // LinqR's schema fingerprint excludes contributor notes. Preserve the
    // existing contract when a model has no additional requirements.
    for field in kor_data::provider::unique_fields::<T>() {
        bytes.push(0xff);
        segment(&mut bytes, column_name(field).as_bytes());
    }
    Ok(bytes)
}

pub(crate) fn install(
    session: &mut dyn Session,
    dialect: Dialect,
    table: &str,
    contract: Vec<u8>,
) -> Result<(), Error> {
    let (create, insert) = match dialect {
        Dialect::SqliteHeadless => (
            "CREATE TABLE IF NOT EXISTS __kor_writers (model TEXT PRIMARY KEY NOT NULL, required BLOB NOT NULL, namespace BLOB NOT NULL DEFAULT (randomblob(16))) STRICT",
            "INSERT INTO __kor_writers (model, required) VALUES (?1, ?2)",
        ),
        Dialect::Postgres => (
            "CREATE TABLE IF NOT EXISTS __kor_writers (model TEXT COLLATE \"C\" PRIMARY KEY NOT NULL, required BYTEA NOT NULL, namespace UUID NOT NULL DEFAULT gen_random_uuid())",
            "INSERT INTO __kor_writers (model, required) VALUES ($1, $2)",
        ),
        _ => return Err(Error::Unsupported),
    };
    session.execute(create, &[])?;
    // A reserved or retired store cannot take on additional writers.
    if !session
        .query("SELECT model FROM __kor_writers WHERE model = ''", &[])?
        .is_empty()
    {
        return Err(Error::Incompatible);
    }
    session.execute(insert, &[Value::Text(table.into()), Value::Bytes(contract)])?;
    Ok(())
}

// Original requirements start with a length. Handoff reservations start
// with 0xff. Only tables that retired a key carry this prefix. Older
// writers comparing raw requirements stop at the first hard deletion.
const SEEDED: u8 = 0xfc;

pub(crate) fn unpack(mut bytes: Vec<u8>) -> Result<(i64, Vec<u8>), Error> {
    if bytes.first() != Some(&SEEDED) {
        return Ok((1, bytes));
    }
    let Some((seed, required)) = bytes[1..].split_first_chunk::<8>() else {
        return Err(Error::Incompatible);
    };
    let seed = i64::from_be_bytes(*seed);
    if !(2..i64::MAX).contains(&seed) || required.is_empty() {
        return Err(Error::Incompatible);
    }
    bytes.drain(..9);
    Ok((seed, bytes))
}

fn pack(seed: i64, required: Vec<u8>) -> Result<Vec<u8>, Error> {
    if seed == 1 {
        return Ok(required);
    }
    if !(2..i64::MAX).contains(&seed) {
        return Err(Error::InvalidValue);
    }
    let mut bytes = Vec::with_capacity(9 + required.len());
    bytes.push(SEEDED);
    bytes.extend(seed.to_be_bytes());
    bytes.extend(required);
    Ok(bytes)
}

/// Observe the installed contract without taking a writer's lock.
pub(crate) fn inspect(
    session: &mut dyn Session,
    dialect: Dialect,
    table: &str,
) -> Result<Vec<u8>, Error> {
    if session.columns("__kor_writers")?.is_empty() {
        return Err(Error::Incompatible);
    }
    Ok(installed(session, dialect, table)?.1)
}

fn installed(
    session: &mut dyn Session,
    dialect: Dialect,
    table: &str,
) -> Result<(i64, Vec<u8>), Error> {
    let sql = match dialect {
        Dialect::SqliteHeadless => "SELECT required FROM __kor_writers WHERE model = ?1",
        Dialect::Postgres => "SELECT required FROM __kor_writers WHERE model = $1",
        _ => return Err(Error::Unsupported),
    };
    read(session, sql, table)
}

pub(crate) fn check(
    session: &mut dyn Session,
    dialect: Dialect,
    table: &str,
    expected: &[u8],
) -> Result<(), Error> {
    if locked(session, dialect, table, false)?.1 == expected {
        Ok(())
    } else {
        Err(Error::Incompatible)
    }
}

pub(crate) fn locked(
    session: &mut dyn Session,
    dialect: Dialect,
    table: &str,
    exclusive: bool,
) -> Result<(i64, Vec<u8>), Error> {
    let sql = match dialect {
        Dialect::SqliteHeadless => "SELECT required FROM __kor_writers WHERE model = ?1",
        Dialect::Postgres if exclusive => {
            "SELECT required FROM __kor_writers WHERE model = $1 FOR UPDATE"
        }
        Dialect::Postgres => "SELECT required FROM __kor_writers WHERE model = $1 FOR SHARE",
        _ => return Err(Error::Unsupported),
    };
    read(session, sql, table)
}

#[cfg(feature = "storage")]
pub(crate) fn drain(
    session: &mut dyn Session,
    dialect: Dialect,
    table: &str,
    expected: &[u8],
) -> Result<(), Error> {
    if locked(session, dialect, table, true)?.1 == expected {
        Ok(())
    } else {
        Err(Error::Incompatible)
    }
}

fn read(session: &mut dyn Session, sql: &str, table: &str) -> Result<(i64, Vec<u8>), Error> {
    let mut rows = session.query(sql, &[Value::Text(table.into())])?;
    if rows.len() == 1
        && rows[0].len() == 1
        && let Some(Value::Bytes(actual)) = rows[0].pop()
    {
        return unpack(actual);
    }
    Err(Error::Incompatible)
}

pub(crate) fn encode(bytes: &mut Vec<u8>, values: Vec<Value>) -> Result<(), Error> {
    for value in values {
        match value {
            Value::Null => bytes.push(0),
            Value::Bool(b) => bytes.extend([1, u8::from(b)]),
            Value::I64(n) => {
                bytes.push(2);
                bytes.extend(n.to_be_bytes());
            }
            Value::Text(t) => {
                bytes.push(3);
                segment(bytes, t.as_bytes());
            }
            Value::Bytes(v) => {
                bytes.push(4);
                segment(bytes, &v);
            }
            Value::Uuid(id) => {
                bytes.push(5);
                bytes.extend(id.to_be_bytes());
            }
            _ => return Err(Error::Unsupported),
        }
    }
    Ok(())
}

pub(crate) fn change(
    session: &mut dyn Session,
    dialect: Dialect,
    table: &str,
    expected: Vec<u8>,
    required: Vec<u8>,
) -> Result<(), Error> {
    // Include the seed in the compare-and-swap. A concurrent deletion
    // can invalidate a rule change, but a change cannot rewind the seed.
    let (seed, _) = installed(session, dialect, table)?;
    replace(
        session,
        dialect,
        table,
        pack(seed, expected)?,
        pack(seed, required)?,
    )
}

/// A reserved transfer target has never retired a key.
pub(crate) fn change_with_seed(
    session: &mut dyn Session,
    dialect: Dialect,
    table: &str,
    expected: Vec<u8>,
    required: Vec<u8>,
    seed: i64,
) -> Result<(), Error> {
    replace(session, dialect, table, expected, pack(seed, required)?)
}

/// Deletion owns observed + 1, including any durable exit job.
pub(crate) fn retire(
    session: &mut dyn Session,
    dialect: Dialect,
    table: &str,
    seed: i64,
    required: Vec<u8>,
    observed: i64,
) -> Result<(), Error> {
    let next = observed.checked_add(2).ok_or(Error::InvalidValue)?;
    if next > seed {
        replace(
            session,
            dialect,
            table,
            pack(seed, required.clone())?,
            pack(next, required)?,
        )?;
    }
    Ok(())
}

fn replace(
    session: &mut dyn Session,
    dialect: Dialect,
    table: &str,
    expected: Vec<u8>,
    required: Vec<u8>,
) -> Result<(), Error> {
    let sql = match dialect {
        Dialect::SqliteHeadless => {
            "UPDATE __kor_writers SET required=?1 WHERE model=?2 AND required=?3"
        }
        Dialect::Postgres => "UPDATE __kor_writers SET required=$1 WHERE model=$2 AND required=$3",
        _ => return Err(Error::Unsupported),
    };
    let count = session.execute(
        sql,
        &[
            crate::Value::Bytes(required),
            crate::Value::Text(table.to_owned()),
            crate::Value::Bytes(expected),
        ],
    )?;
    if count != 1 {
        return Err(Error::Incompatible);
    }
    Ok(())
}

fn check_fields<T: HasKey>(rule: &linqr::Rule<T>) -> Result<(), Error> {
    let content = kor_data::provider::content_fields::<T>();
    if !content.is_empty() {
        let mut opaque = false;
        rule.visit_columns(false, |id, _| opaque |= content.contains(&id));
        if opaque {
            return Err(Error::Unsupported);
        }
    }
    Ok(())
}

pub(crate) fn predicate<T: HasKey>(
    rule: &linqr::Rule<T>,
    dialect: Dialect,
) -> Result<(linqr_store::sql::ChunkList, Vec<Value>), Error> {
    check_fields(rule)?;
    let (chunks, recipes, params) = linqr_store::sql::compile_relational_where(
        rule,
        dialect,
        linqr_store::StorageError::unsupported,
    )
    .map_err(|_| Error::Unsupported)?;
    let values =
        bind_relational_params(&recipes, &params, dialect).map_err(|_| Error::Unsupported)?;
    Ok((chunks, values))
}
