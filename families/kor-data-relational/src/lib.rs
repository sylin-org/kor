#![forbid(unsafe_code)]

//! KoR Prelude operations shared by the SQL adapters.

mod contract;
mod execute;
mod mapping;
mod read;
mod write;
pub use mapping::{SchemaChange, Table};

pub use linqr_store::sql::{RelationalDialect as Dialect, RelationalValue as Value};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    pub declared: String,
    pub nullable: bool,
    /// One-based position, or zero for an ordinary column.
    pub primary: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    Unique,
    Busy,
    Unavailable,
    InvalidValue,
    Unsupported,
    Incomplete,
    Schema,
    UnknownCommit,
    Conflict,
    Incompatible,
    Driver(&'static str),
}

/// Native calls on a private connection. The relational family keeps the
/// entire operation, including rollback, on one blocking worker.
pub trait Session {
    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error>;
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error>;
    fn columns(&mut self, table: &str) -> Result<Vec<Column>, Error>;

    /// The ordered columns of each non-primary unique index. Refuse
    /// filtered indexes or equality semantics that cannot be represented.
    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, Error>;
}

#[derive(Clone)]
pub struct Database {
    dialect: Dialect,
    open: Arc<dyn Fn() -> Result<Box<dyn Session>, Error> + Send + Sync>,
}

impl Database {
    pub fn new<S: Session + 'static>(
        dialect: Dialect,
        open: impl Fn() -> Result<S, Error> + Send + Sync + 'static,
    ) -> Self {
        Self {
            dialect,
            open: Arc::new(move || Ok(Box::new(open()?))),
        }
    }

    pub fn dialect(&self) -> Dialect {
        self.dialect
    }

    /// Run one native operation in its own session on a blocking worker.
    pub async fn run<R: Send + 'static>(
        &self,
        operation: impl FnOnce(&mut dyn Session) -> Result<R, Error> + Send + 'static,
    ) -> Result<R, Error> {
        let open = self.open.clone();
        blocking::unblock(move || operation(open()?.as_mut())).await
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Conflict => "The observed row changed. Read it again before retrying.",
            Self::Incompatible => "The store requires a different write contract. Check the installed rules.",
            Self::Unique => "An existing row has this key.",
            Self::Busy => "A competing transaction prevented the operation. Retry the whole operation.",
            Self::Unavailable => "Could not access this store. Check its location and credentials.",
            Self::InvalidValue => "A value is outside the supported column domain.",
            Self::Incomplete => "Map every declared field to one column. This binding cannot yet store skipped or nested fields.",
            Self::Unsupported => "This operation needs a capability the binding cannot supply.",
            Self::Schema => "The catalog does not match the requested mapping. Verify the table before writing.",
            Self::UnknownCommit => "The commit result is unknown. Check the original operation before retrying.",
            Self::Driver(message) => message,
        })
    }
}

impl std::error::Error for Error {}

impl Database {
    /// Submit a single indivisible operation. Native transaction details stay
    /// inside the family. Dropping a pending reply cannot undo a commit.
    pub async fn transaction<R: Send + 'static>(
        &self,
        work: impl FnOnce(&mut dyn Session) -> Result<R, Error> + Send + 'static,
    ) -> Result<R, Error> {
        let begin = match self.dialect {
            Dialect::SqliteHeadless => "BEGIN IMMEDIATE",
            Dialect::Postgres => "BEGIN ISOLATION LEVEL SERIALIZABLE",
            _ => return Err(Error::Unsupported),
        };
        self.run(move |session| {
            session.execute(begin, &[])?;
            match work(session) {
                Ok(value) => match session.execute("COMMIT", &[]) {
                    Ok(_) => Ok(value),
                    Err(error @ (Error::Busy | Error::Unique | Error::InvalidValue)) => Err(error),
                    Err(_) => Err(Error::UnknownCommit),
                },
                Err(cause) => {
                    session.execute("ROLLBACK", &[])?;
                    Err(cause)
                }
            }
        })
        .await
    }
}

impl From<Error> for kor_data::Error {
    fn from(error: Error) -> Self {
        match error {
            Error::Unique | Error::Conflict | Error::Busy => Self::Conflict,
            Error::InvalidValue => Self::InvalidValue,
            Error::Incompatible => Self::Incompatible,
            Error::UnknownCommit => Self::UnknownCommit,
            other => Self::Provider(Box::new(other)),
        }
    }
}
