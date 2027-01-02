#![forbid(unsafe_code)]

//! File-backed SQLite for the KoR Prelude relational family.

use std::path::PathBuf;
use std::time::Duration;

use kor_data_relational::{
    Access, Adapter, Column, Database, Dialect, Error, Session, Settings, Value,
};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, ErrorCode, OpenFlags, OptionalExtension, ffi, params_from_iter};

/// Offer SQLite files to the host without opening a connection.
pub fn module() -> Adapter<Database> {
    Adapter::new("sqlite", 10, |settings: &Settings| {
        let path = settings.address();
        if settings.database().is_some()
            || path.trim().is_empty()
            || path == ":memory:"
            || path.contains('\0')
        {
            return Err(Error::InvalidValue.into());
        }
        Ok(sqlite(path))
    })
    .default_address(|| {
        let binary = std::env::current_exe().ok()?;
        Some(format!("{}.sqlite", binary.file_stem()?.to_str()?))
    })
    .read_ahead()
    .locations(
        "sqlite",
        |s| {
            std::path::absolute(s.address())
                .ok()?
                .into_os_string()
                .into_string()
                .ok()
        },
        |a, b| {
            let a = std::path::Path::new(a);
            let b = std::path::Path::new(b);
            match (a.try_exists(), b.try_exists()) {
                (Ok(true), Ok(true)) => matches!(same_file::is_same_file(a, b), Ok(false)),
                (Ok(true), Ok(false)) if !b.is_symlink() => true,
                _ => false,
            }
        },
    )
}

/// Select a file. Each family operation owns one connection until it finishes.
/// A temporary in-memory database would disappear between operations.
pub fn sqlite(path: impl Into<PathBuf>) -> Database {
    let path = path.into();
    // Resolve once, before any worker opens a connection. A later change
    // of working directory must not redirect a write to another file.
    let path = if path.as_os_str().is_empty() || path.as_os_str() == ":memory:" {
        Err(Error::Unsupported)
    } else {
        std::path::absolute(path).map_err(|_| Error::Unavailable)
    };
    Database::with_access(Dialect::SqliteHeadless, move |access| {
        let path = path.as_ref().map_err(Clone::clone)?;
        let flags = match access {
            Access::ReadOnly => OpenFlags::SQLITE_OPEN_READ_ONLY,
            Access::ReadWrite => OpenFlags::SQLITE_OPEN_READ_WRITE,
            Access::Provision => OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,
        };
        let db = Connection::open_with_flags(path, flags).map_err(failure)?;
        db.busy_timeout(Duration::from_secs(5)).map_err(failure)?;
        db.pragma_update(None, "foreign_keys", true)
            .map_err(failure)?;
        Ok(File(db))
    })
}

struct File(Connection);

fn failure(error: rusqlite::Error) -> Error {
    if let rusqlite::Error::SqliteFailure(code, _) = error {
        if matches!(
            code.extended_code.get(),
            ffi::SQLITE_CONSTRAINT_PRIMARYKEY | ffi::SQLITE_CONSTRAINT_UNIQUE
        ) {
            return Error::Unique;
        }
        return match code.code {
            ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked => Error::Busy,
            ErrorCode::CannotOpen | ErrorCode::ReadOnly | ErrorCode::SystemIoFailure => {
                Error::Unavailable
            }
            ErrorCode::ConstraintViolation | ErrorCode::TypeMismatch => Error::InvalidValue,
            ErrorCode::SchemaChanged => Error::Schema,
            _ => Error::Driver("SQLite statement failed"),
        };
    }
    Error::Driver("SQLite could not bind or decode a value")
}

fn bind(values: &[Value]) -> Result<Vec<ValueRef<'_>>, Error> {
    values
        .iter()
        .map(|v| match v {
            Value::Null => Ok(ValueRef::Null),
            Value::I64(n) => Ok(ValueRef::Integer(*n)),
            Value::Bool(b) => Ok(ValueRef::Integer(i64::from(*b))),
            Value::Bytes(bytes) => Ok(ValueRef::Blob(bytes)),
            Value::Text(text) => Ok(ValueRef::Text(text.as_bytes())),
            _ => Err(Error::Unsupported),
        })
        .collect()
}

impl Session for File {
    fn rollback(&mut self) -> Result<(), Error> {
        // SQLite can destroy the transaction and every savepoint on a
        // statement error. A second ROLLBACK would itself be an error.
        if !self.0.is_autocommit() {
            self.execute("ROLLBACK", &[])?;
        }
        Ok(())
    }

    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error> {
        let count = self
            .0
            .execute(sql, params_from_iter(bind(params)?))
            .map_err(failure)?;
        Ok(count as u64)
    }

    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
        let mut values = Vec::new();
        self.scan(sql, params, &mut |row| {
            values.push(row);
            true
        })?;
        Ok(values)
    }

    fn scan(
        &mut self,
        sql: &str,
        params: &[Value],
        emit: &mut dyn FnMut(Vec<Value>) -> bool,
    ) -> Result<(), Error> {
        let mut stmt = self.0.prepare(sql).map_err(failure)?;
        let width = stmt.column_count();
        let mut rows = stmt
            .query(params_from_iter(bind(params)?))
            .map_err(failure)?;
        while let Some(row) = rows.next().map_err(failure)? {
            let mut result = Vec::with_capacity(width);
            for index in 0..width {
                result.push(match row.get_ref(index).map_err(failure)? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(n) => Value::I64(n),
                    ValueRef::Text(text) => Value::Text(
                        std::str::from_utf8(text)
                            .map_err(|_| Error::InvalidValue)?
                            .into(),
                    ),
                    ValueRef::Blob(bytes) => Value::Bytes(bytes.to_vec()),
                    ValueRef::Real(_) => return Err(Error::Unsupported),
                });
            }
            if !emit(result) {
                break;
            }
        }
        Ok(())
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, Error> {
        let ordinary = self
            .0
            .query_row(
                "SELECT type='table' AND strict=1 FROM pragma_table_list
             WHERE schema='main' AND name=?1 COLLATE NOCASE",
                [table],
                |row| row.get::<_, bool>(0),
            )
            .optional()
            .map_err(failure)?;
        match ordinary {
            None => return Ok(Vec::new()),
            Some(false) => return Err(Error::Schema),
            Some(true) => {}
        }
        let mut stmt = self.0.prepare(
            r#"SELECT name,type,"notnull",pk,hidden FROM pragma_table_xinfo(?1,'main') ORDER BY cid"#
        ).map_err(failure)?;
        let mut rows = stmt.query([table]).map_err(failure)?;
        let mut columns = Vec::new();
        while let Some(row) = rows.next().map_err(failure)? {
            if row.get::<_, i64>(4).map_err(failure)? != 0 {
                return Err(Error::Schema);
            }
            let name: String = row.get(0).map_err(failure)?;
            let (_, collation, ..) = self
                .0
                .column_metadata(Some("main"), table, &name)
                .map_err(failure)?;
            if !collation.is_some_and(|c| c.as_bytes().eq_ignore_ascii_case(b"BINARY")) {
                return Err(Error::Schema);
            }
            columns.push(Column {
                name,
                declared: row
                    .get::<_, String>(1)
                    .map_err(failure)?
                    .to_ascii_uppercase(),
                nullable: !row.get::<_, bool>(2).map_err(failure)?,
                primary: usize::from(row.get::<_, u16>(3).map_err(failure)?),
            });
        }
        Ok(columns)
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, Error> {
        // The index can override the column's own collation. Include the
        // primary key in this check even though its positions are known.
        let mut stmt = self
            .0
            .prepare(
                r#"SELECT i.seq, i.origin='pk', i.partial, x.name, x.coll
               FROM pragma_index_list(?1,'main') AS i
               JOIN pragma_index_xinfo(i.name,'main') AS x
               WHERE i."unique"=1 AND x."key"=1 ORDER BY i.seq, x.seqno"#,
            )
            .map_err(failure)?;
        let mut rows = stmt.query([table]).map_err(failure)?;
        let mut keys = Vec::<Vec<String>>::new();
        let mut previous = None;
        while let Some(row) = rows.next().map_err(failure)? {
            let collation: String = row.get(4).map_err(failure)?;
            if row.get::<_, bool>(2).map_err(failure)? || !collation.eq_ignore_ascii_case("BINARY")
            {
                return Err(Error::Schema);
            }
            if row.get::<_, bool>(1).map_err(failure)? {
                continue;
            }
            let index: i64 = row.get(0).map_err(failure)?;
            let column = row
                .get::<_, Option<String>>(3)
                .map_err(failure)?
                .ok_or(Error::Schema)?;
            if previous != Some(index) {
                keys.push(Vec::new());
                previous = Some(index);
            }
            keys.last_mut().ok_or(Error::Schema)?.push(column);
        }
        Ok(keys)
    }
}
