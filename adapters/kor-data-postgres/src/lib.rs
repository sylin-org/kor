#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use kor_data_relational::{Adapter, Column, Database, Dialect, Error, Session, Settings, Value};
use postgres::error::SqlState;
use postgres::types::{FromSqlOwned, ToSql, Type};
use postgres::{Client, NoTls, Row, Statement};
use uuid::Uuid;

/// Offer PostgreSQL connection strings to the host without opening a connection.
pub fn module() -> Adapter<Database> {
    Adapter::new("postgres", 20, |settings: &Settings| {
        let address = settings.address();
        let config = address
            .parse::<postgres::Config>()
            .map_err(|_| Error::InvalidValue)?;
        if settings.database().is_some()
            || address.contains('\0')
            || (config.get_hosts().is_empty() && config.get_hostaddrs().is_empty())
        {
            return Err(Error::InvalidValue.into());
        }
        Ok(postgres(address))
    })
    // A distinct engine can feed this destination. Two connection strings
    // alone cannot establish separate PostgreSQL databases.
    .locations("postgres", |_| Some(String::new()), |_, _| false)
}

/// Open a fresh, non-TLS connection on the family worker for each operation.
pub fn postgres(config: impl Into<String>) -> Database {
    let config = config.into();
    Database::new(Dialect::Postgres, move || {
        let mut client = Client::connect(&config, NoTls).map_err(|_| Error::Unavailable)?;
        // Unqualified reads and writes must stay in the schema we inspect.
        client
            .query_opt(
                "SELECT pg_catalog.set_config('search_path',
                        pg_catalog.quote_ident(pg_catalog.current_schema()), false)
                 WHERE pg_catalog.current_schema() IS NOT NULL",
                &[],
            )
            .map_err(driver)?
            .ok_or(Error::Schema)?;
        Ok(Pg(client))
    })
}

struct Pg(Client);

fn driver(error: postgres::Error) -> Error {
    match error.code() {
        Some(&SqlState::UNIQUE_VIOLATION) => Error::Unique,
        Some(
            &SqlState::T_R_SERIALIZATION_FAILURE
            | &SqlState::T_R_DEADLOCK_DETECTED
            | &SqlState::LOCK_NOT_AVAILABLE,
        ) => Error::Busy,
        Some(
            &SqlState::UNDEFINED_TABLE | &SqlState::UNDEFINED_COLUMN | &SqlState::WRONG_OBJECT_TYPE,
        ) => Error::Schema,
        Some(&SqlState::INDETERMINATE_DATATYPE) => Error::Unsupported,
        Some(code) if code.code().starts_with("22") || code.code().starts_with("23") => {
            Error::InvalidValue
        }
        Some(code) if code.code().starts_with("08") => Error::Unavailable,
        _ if error.is_closed() => Error::Unavailable,
        _ => Error::Driver("PostgreSQL statement failed"),
    }
}

fn declared(ty: &Type) -> Option<&'static str> {
    match *ty {
        Type::BOOL => Some("BOOLEAN"),
        Type::INT8 => Some("BIGINT"),
        Type::TEXT => Some("TEXT"),
        Type::BYTEA => Some("BYTEA"),
        Type::UUID => Some("UUID"),
        _ => None,
    }
}

// UUID is the only input that needs a different Rust representation.
enum Param<'a> {
    Borrowed(&'a (dyn ToSql + Sync)),
    Id(Uuid),
}

impl Param<'_> {
    fn native(&self) -> &(dyn ToSql + Sync) {
        match self {
            Self::Borrowed(value) => *value,
            Self::Id(id) => id,
        }
    }
}

fn bind<'a>(ty: &Type, value: &'a Value) -> Result<Param<'a>, Error> {
    let native: &(dyn ToSql + Sync) = match (ty, value) {
        (&Type::BOOL, Value::Bool(v)) => v,
        (&Type::INT8, Value::I64(v)) => v,
        (&Type::TEXT, Value::Text(v)) if !v.contains('\0') => v,
        (&Type::BYTEA, Value::Bytes(v)) => v,
        (&Type::UUID, Value::Uuid(v)) => return Ok(Param::Id(Uuid::from_u128(*v))),
        (&Type::BOOL, Value::Null) => &None::<bool>,
        (&Type::INT8, Value::Null) => &None::<i64>,
        (&Type::TEXT, Value::Null) => &None::<&str>,
        (&Type::BYTEA, Value::Null) => &None::<&[u8]>,
        (&Type::UUID, Value::Null) => &None::<Uuid>,
        (_, Value::F64(_) | Value::Date(_) | Value::Timestamp(_) | Value::Array(..)) => {
            return Err(Error::Unsupported);
        }
        _ if declared(ty).is_none() => return Err(Error::Unsupported),
        _ => return Err(Error::InvalidValue),
    };
    Ok(Param::Borrowed(native))
}

impl Pg {
    fn run<R>(
        &mut self,
        sql: &str,
        values: &[Value],
        call: impl FnOnce(&mut Client, &Statement, &[&(dyn ToSql + Sync)]) -> Result<R, postgres::Error>,
    ) -> Result<R, Error> {
        // A length returns INT4. Its comparison threshold can exceed i32,
        // so keep integer parameters wide and let the server infer NULLs.
        let types = values
            .iter()
            .map(|v| match v {
                Value::I64(_) => Type::INT8,
                _ => Type::UNKNOWN,
            })
            .collect::<Vec<_>>();
        let statement = self.0.prepare_typed(sql, &types).map_err(driver)?;
        if statement.params().len() != values.len() {
            return Err(Error::InvalidValue);
        }
        if statement
            .columns()
            .iter()
            .any(|c| declared(c.type_()).is_none())
        {
            return Err(Error::Unsupported);
        }
        let params = statement
            .params()
            .iter()
            .zip(values)
            .map(|(ty, value)| bind(ty, value))
            .collect::<Result<Vec<_>, _>>()?;
        let refs: Vec<_> = params.iter().map(Param::native).collect();
        call(&mut self.0, &statement, &refs).map_err(driver)
    }
}

fn decode(row: &Row, index: usize) -> Result<Value, Error> {
    fn read<T: FromSqlOwned>(row: &Row, index: usize) -> Result<Option<T>, Error> {
        row.try_get(index).map_err(|_| Error::InvalidValue)
    }

    let value = match *row.columns()[index].type_() {
        Type::BOOL => read(row, index)?.map(Value::Bool),
        Type::INT8 => read(row, index)?.map(Value::I64),
        Type::TEXT => read(row, index)?.map(Value::Text),
        Type::BYTEA => read(row, index)?.map(Value::Bytes),
        Type::UUID => read::<Uuid>(row, index)?.map(|id| Value::Uuid(id.as_u128())),
        _ => return Err(Error::Unsupported),
    };
    Ok(value.unwrap_or(Value::Null))
}

impl Session for Pg {
    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error> {
        self.run(sql, params, Client::execute)
    }

    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
        self.run(sql, params, Client::query)?
            .iter()
            .map(|row| (0..row.len()).map(|i| decode(row, i)).collect())
            .collect()
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, Error> {
        // A left join distinguishes an existing zero-column relation from absence.
        let rows = self
            .0
            .query(
                r#"SELECT n.nspname = pg_catalog.current_schema()
                    AND c.relkind = 'r' AND c.relpersistence = 'p'
                    AND NOT EXISTS (SELECT FROM pg_catalog.pg_inherits
                                    WHERE inhrelid = c.oid OR inhparent = c.oid)
                    AND a.attnum IS NOT NULL AND a.attgenerated = '' AND a.attidentity = ''
                    AND a.attcollation IN (0::oid, 'pg_catalog."C"'::regcollation::oid)
                    AND NOT COALESCE(k.condeferrable, false),
                    a.attname::text, a.atttypid, NOT a.attnotnull,
                    COALESCE(pg_catalog.array_position(k.conkey, a.attnum), 0)
             FROM pg_catalog.pg_class c
             JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
             LEFT JOIN pg_catalog.pg_attribute a
               ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped
             LEFT JOIN pg_catalog.pg_constraint k ON k.conrelid = c.oid AND k.contype = 'p'
             WHERE c.relname::text = $1 AND pg_catalog.pg_table_is_visible(c.oid)
             ORDER BY a.attnum"#,
                &[&table],
            )
            .map_err(driver)?;
        rows.iter().map(column).collect()
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, Error> {
        // Index vectors start at zero. Only key positions affect uniqueness.
        // Keep unsupported indexes in the result so none can silently disappear.
        let rows = self
            .0
            .query(
                r#"SELECT i.indisprimary,
                      CASE WHEN pg_catalog.bool_and((
                          i.indisunique AND NOT i.indisexclusion AND i.indimmediate
                          AND i.indisvalid AND i.indisready AND i.indislive
                          AND i.indpred IS NULL AND i.indexprs IS NULL AND NOT i.indnullsnotdistinct
                          AND a.attnum > 0 AND NOT a.attisdropped
                          AND i.indcollation[k] = a.attcollation
                          AND a.attcollation IN (0::oid, 'pg_catalog."C"'::regcollation::oid)
                          AND am.amname = 'btree' AND op.opcdefault AND op.opcintype = a.atttypid
                          AND op.opcnamespace = 'pg_catalog'::regnamespace
                      ) IS TRUE) THEN pg_catalog.array_agg(a.attname::text ORDER BY k) END
               FROM pg_catalog.pg_index i
               JOIN pg_catalog.pg_class c ON c.oid = i.indrelid
               JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
               CROSS JOIN pg_catalog.generate_series(0, i.indnkeyatts - 1) AS pos(k)
               LEFT JOIN pg_catalog.pg_attribute a ON a.attrelid = c.oid AND a.attnum = i.indkey[k]
               LEFT JOIN pg_catalog.pg_opclass op ON op.oid = i.indclass[k]
               LEFT JOIN pg_catalog.pg_am am ON am.oid = op.opcmethod
               WHERE c.relname::text = $1 AND n.nspname = pg_catalog.current_schema()
                 AND pg_catalog.pg_table_is_visible(c.oid) AND (i.indisunique OR i.indisexclusion)
               GROUP BY i.indexrelid, i.indisprimary ORDER BY i.indexrelid"#,
                &[&table],
            )
            .map_err(driver)?;
        let mut keys = Vec::new();
        for row in rows {
            let key = row
                .try_get::<_, Option<Vec<String>>>(1)
                .map_err(driver)?
                .ok_or(Error::Schema)?;
            if !row.try_get::<_, bool>(0).map_err(driver)? {
                keys.push(key);
            }
        }
        Ok(keys)
    }
}

fn column(row: &Row) -> Result<Column, Error> {
    if !row.try_get::<_, bool>(0).map_err(driver)? {
        return Err(Error::Schema);
    }
    let ty = Type::from_oid(row.try_get(2).map_err(driver)?).ok_or(Error::Schema)?;
    let position: i32 = row.try_get(4).map_err(driver)?;
    Ok(Column {
        name: row.try_get(1).map_err(driver)?,
        declared: declared(&ty).ok_or(Error::Schema)?.into(),
        nullable: row.try_get(3).map_err(driver)?,
        primary: position.try_into().map_err(|_| Error::Schema)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use postgres::types::IsNull;

    #[test]
    fn native_parameters_distinguish_typed_nulls_from_empty_values() {
        fn wire(ty: &Type, value: &Value) -> Option<Vec<u8>> {
            let param = bind(ty, value).unwrap();
            let mut bytes = Default::default();
            match param.native().to_sql_checked(ty, &mut bytes).unwrap() {
                IsNull::Yes => None,
                IsNull::No => Some(bytes.to_vec()),
            }
        }

        let id = 0x12345678_9abc_7def_89ab_0123456789ab_u128;
        for (ty, value, expected) in [
            (Type::BOOL, Value::Bool(false), vec![0]),
            (
                Type::INT8,
                Value::I64(-42),
                (-42_i64).to_be_bytes().to_vec(),
            ),
            (Type::TEXT, Value::Text(String::new()), vec![]),
            (Type::BYTEA, Value::Bytes(vec![0, 255]), vec![0, 255]),
            (Type::UUID, Value::Uuid(id), id.to_be_bytes().to_vec()),
        ] {
            assert_eq!(wire(&ty, &value), Some(expected));
            assert_eq!(wire(&ty, &Value::Null), None);
        }
    }

    #[test]
    fn refuse_unavailable_types_and_mismatched_values_before_execution() {
        assert!(matches!(
            bind(&Type::INT4, &Value::Null),
            Err(Error::Unsupported)
        ));
        assert!(matches!(
            bind(&Type::TEXT, &Value::I64(1)),
            Err(Error::InvalidValue)
        ));
        assert!(matches!(
            bind(&Type::TEXT, &Value::Text("a\0b".into())),
            Err(Error::InvalidValue)
        ));
    }
}
