#![forbid(unsafe_code)]

//! KoR Prelude operations shared by the SQL adapters.

#[cfg(feature = "blob")]
mod content;
mod contract;
mod execute;
mod handoff;
mod limit;
mod mapping;
mod outbox;
mod ownership;
mod reaction;
mod read;
mod transaction;
#[cfg(feature = "watch")]
mod watch;
mod write;

pub use handoff::Handoff;
pub use kor_data::provider::{Adapter, Settings};
pub use limit::{Audit, Related};
pub use mapping::{SchemaChange, Table};
pub use outbox::Outbox;

pub use linqr_store::sql::{RelationalDialect as Dialect, RelationalValue as Value};
use std::num::NonZeroUsize;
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
    Rules(linqr::policy::RuleError),
    Unique,
    Busy,
    Unavailable,
    InvalidValue,
    Unsupported,
    Incomplete,
    IncompleteCoverage,
    Schema,
    UnknownCommit,
    RollbackFailed {
        cause: Box<Error>,
        rollback: Box<Error>,
    },
    Conflict,
    UnsavedChanges,
    Incompatible,
    MissingParent,
    OverLimit,
    Mismatch,
    Driver(&'static str),
}

/// Native calls on a private connection. The relational family keeps the
/// entire operation, including rollback, on one blocking worker.
pub trait Session {
    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error>;
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error>;
    /// Deliver rows as they arrive. Stop when the consumer drops demand.
    fn scan(
        &mut self,
        _sql: &str,
        _params: &[Value],
        _emit: &mut dyn FnMut(Vec<Value>) -> bool,
    ) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
    fn columns(&mut self, table: &str) -> Result<Vec<Column>, Error>;

    /// The ordered columns of each non-primary unique index. Refuse
    /// filtered indexes or equality semantics that cannot be represented.
    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, Error>;

    /// Abort a managed transaction that has not committed. An engine that
    /// already cancelled it may confirm that fact from its native state.
    fn rollback(&mut self) -> Result<(), Error> {
        self.execute("ROLLBACK", &[]).map(|_| ())
    }
}

/// A snapshot can inspect existing storage without creating it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    ReadOnly,
    ReadWrite,
    /// The owner permits first creation. Existing contents are never replaced.
    Provision,
}

type Open = dyn Fn(Option<&str>, Access) -> Result<Box<dyn Session>, Error> + Send + Sync;
#[derive(Clone)]
pub struct Database {
    dialect: Dialect,
    legacy_tenants: bool,
    owner: Option<Arc<str>>,
    keys_per_query: NonZeroUsize,
    #[cfg(feature = "watch")]
    interval: std::time::Duration,
    open: Arc<Open>,
}

impl kor_data::provider::Database for Database {
    type Binding<T: kor_data::Entity> = Table<T>;

    fn bind<T: kor_data::Entity>(
        &self,
        partition: &kor_data::provider::Partition,
    ) -> Result<Self::Binding<T>, kor_data::Error> {
        let mut db = self.clone();
        db.owner = partition.owner().map(Arc::from);
        let mut table = db.table::<T>()?;
        table.layout = table.partition_layout(partition, kor_data::retains::<T>()?)?;
        table.bound = Some(Box::new(partition.clone()));
        Ok(table)
    }

    fn identifier<T: kor_data::Entity>(
        binding: &Self::Binding<T>,
        partition: &kor_data::provider::Partition,
    ) -> Result<Option<String>, kor_data::Error> {
        let layout = binding.partition_layout(partition, kor_data::retains::<T>()?)?;
        Ok(Some(layout.name.clone()))
    }

    fn identifier_key(&self, name: Arc<str>) -> Arc<str> {
        if self.dialect == Dialect::SqliteHeadless && name.bytes().any(|c| c.is_ascii_uppercase()) {
            return name.to_ascii_lowercase().into();
        }
        name
    }

    fn catalog<T: kor_data::Entity>(
        binding: Arc<Self::Binding<T>>,
    ) -> Result<Arc<dyn kor_data::provider::Catalog<T>>, kor_data::Error> {
        Ok(binding)
    }

    async fn provision<T: kor_data::Entity>(
        binding: &Self::Binding<T>,
        partition: &kor_data::provider::Partition,
    ) -> Result<(), kor_data::Error> {
        binding.ensure_partition(partition).await?;
        Ok(())
    }
}

impl Database {
    pub fn new<S: Session + 'static>(
        dialect: Dialect,
        open: impl Fn() -> Result<S, Error> + Send + Sync + 'static,
    ) -> Self {
        Self::with_access(dialect, move |_| open())
    }

    pub fn with_access<S: Session + 'static>(
        dialect: Dialect,
        open: impl Fn(Access) -> Result<S, Error> + Send + Sync + 'static,
    ) -> Self {
        Self {
            dialect,
            legacy_tenants: false,
            owner: None,
            keys_per_query: NonZeroUsize::new(128).unwrap(),
            #[cfg(feature = "watch")]
            interval: std::time::Duration::from_secs(1),
            open: Arc::new(move |owner, access| {
                // Every use of a dedicated database depends on its existing assignment.
                let access = match (owner, access) {
                    (Some(_), Access::Provision) => Access::ReadWrite,
                    _ => access,
                };
                let mut session = open(access)?;
                ownership::verify(&mut session, owner, dialect)?;
                Ok(Box::new(session))
            }),
        }
    }

    /// Use the original integer tenant column and tenant-prefixed keys on
    /// every table mapped by this handle. Existing tables are never rewritten.
    pub fn with_legacy_tenants(mut self) -> Self {
        self.legacy_tenants = true;
        self
    }

    /// Limit the number of distinct identities in one data statement.
    /// All parts of the lookup still share one read snapshot.
    pub fn keys_per_query(mut self, limit: NonZeroUsize) -> Self {
        self.keys_per_query = limit;
        self
    }

    /// Decorate the real session at the provider boundary. The wrapper runs
    /// on the same worker and inherits the original mapping and dialect.
    pub fn wrap_sessions<S: Session + 'static>(
        mut self,
        wrap: impl Fn(Box<dyn Session>) -> S + Send + Sync + 'static,
    ) -> Self {
        let open = self.open;
        self.open = Arc::new(move |owner, access| Ok(Box::new(wrap(open(owner, access)?))));
        self
    }

    pub fn dialect(&self) -> Dialect {
        self.dialect
    }

    /// Run one native operation in its own session on a blocking worker.
    /// This raw entry point allows opening a new, unassigned SQLite file.
    pub async fn run<R: Send + 'static>(
        &self,
        operation: impl FnOnce(&mut dyn Session) -> Result<R, Error> + Send + 'static,
    ) -> Result<R, Error> {
        self.session(Access::Provision, operation).await
    }

    async fn session<R: Send + 'static>(
        &self,
        access: Access,
        operation: impl FnOnce(&mut dyn Session) -> Result<R, Error> + Send + 'static,
    ) -> Result<R, Error> {
        // A raw operation can issue its own COMMIT. Neither expose the
        // managed session to it nor let it open an independent connection.
        if kor_data::provider::in_transaction() {
            return Err(Error::Unsupported);
        }
        let open = self.open.clone();
        let owner = self.owner.clone();
        blocking::unblock(move || operation(open(owner.as_deref(), access)?.as_mut())).await
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::UnsavedChanges => "Save or discard local changes before deleting this record.",
            Self::Conflict => "The observed row changed. Read it again before retrying.",
            Self::Incompatible => "The store requires a different write contract. Check the installed rules.",
            Self::Mismatch => "The transferred values differ. The destination remains inactive.",
            Self::MissingParent => "A referenced parent is absent from its declared scope.",
            Self::OverLimit => "The matching records exceed their parent's limit.",
            Self::Unique => "An existing row has this key.",
            Self::Busy => "A competing transaction prevented the operation. Retry the whole operation.",
            Self::Unavailable => "Could not access this store. Check its location and credentials.",
            Self::Rules(error) => return error.fmt(f),
            Self::InvalidValue => "A value is outside the supported column domain.",
            Self::IncompleteCoverage => "The selection does not cover every required table. Include each placement before making changes.",
            Self::Incomplete => "This mapping cannot preserve every declared field. Check for skipped or unrecognized values.",
            Self::Unsupported => "This operation needs a capability the binding cannot supply.",
            Self::Schema => "The catalog does not match the requested mapping. Verify the table before writing.",
            Self::UnknownCommit => "The commit result is unknown. Check the original operation before retrying.",
            Self::RollbackFailed { cause, rollback } => return write!(f, "{cause} Rollback also failed. {rollback}"),
            Self::Driver(message) => message,
        })
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Rules(error) => Some(error),
            Self::RollbackFailed { cause, .. } => Some(cause),
            _ => None,
        }
    }
}

impl From<linqr::policy::RuleError> for Error {
    fn from(error: linqr::policy::RuleError) -> Self {
        Self::Rules(error)
    }
}

impl Database {
    /// Submit a single indivisible operation. Native transaction details stay
    /// inside the family. Dropping a pending reply cannot undo a commit.
    pub async fn transaction<R: Send + 'static>(
        &self,
        work: impl FnOnce(&mut dyn Session) -> Result<R, Error> + Send + 'static,
    ) -> Result<R, Error> {
        self.modify(Access::ReadWrite, work).await
    }

    async fn provision<R: Send + 'static>(
        &self,
        work: impl FnOnce(&mut dyn Session) -> Result<R, Error> + Send + 'static,
    ) -> Result<R, Error> {
        self.modify(Access::Provision, work).await
    }

    async fn modify<R: Send + 'static>(
        &self,
        access: Access,
        work: impl FnOnce(&mut dyn Session) -> Result<R, Error> + Send + 'static,
    ) -> Result<R, Error> {
        self.in_transaction(self.begin()?, access, work).await
    }

    fn begin(&self) -> Result<&'static str, Error> {
        match self.dialect {
            Dialect::SqliteHeadless => Ok("BEGIN IMMEDIATE"),
            Dialect::Postgres => Ok("BEGIN ISOLATION LEVEL SERIALIZABLE"),
            _ => Err(Error::Unsupported),
        }
    }

    async fn snapshot<R: Send + 'static>(
        &self,
        work: impl FnOnce(&mut dyn Session) -> Result<R, Error> + Send + 'static,
    ) -> Result<R, Error> {
        let begin = match self.dialect {
            Dialect::SqliteHeadless => "BEGIN",
            Dialect::Postgres => "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY",
            _ => return Err(Error::Unsupported),
        };
        self.in_transaction(begin, Access::ReadOnly, work).await
    }

    async fn in_transaction<R: Send + 'static>(
        &self,
        begin: &'static str,
        access: Access,
        work: impl FnOnce(&mut dyn Session) -> Result<R, Error> + Send + 'static,
    ) -> Result<R, Error> {
        self.session(access, move |session| {
            session.execute(begin, &[])?;
            match work(session) {
                Ok(value) => commit(session).map(|()| value),
                Err(cause) => match session.rollback() {
                    Ok(()) => Err(cause),
                    Err(rollback) => Err(Error::RollbackFailed {
                        cause: Box::new(cause),
                        rollback: Box::new(rollback),
                    }),
                },
            }
        })
        .await
    }
}

fn commit(session: &mut dyn Session) -> Result<(), Error> {
    match session.execute("COMMIT", &[]) {
        Ok(_) => Ok(()),
        Err(error @ (Error::Busy | Error::Unique | Error::InvalidValue)) => Err(error),
        Err(_) => Err(Error::UnknownCommit),
    }
}

impl From<Error> for kor_data::Error {
    fn from(error: Error) -> Self {
        match error {
            Error::Unique | Error::Conflict | Error::Busy => Self::Conflict,
            Error::UnsavedChanges => Self::UnsavedChanges,
            Error::InvalidValue => Self::InvalidValue,
            Error::Incompatible => Self::Incompatible,
            Error::IncompleteCoverage => Self::IncompleteCoverage,
            Error::MissingParent => Self::Rejected(vec!["missing_parent".into()]),
            Error::OverLimit => Self::Rejected(vec!["over_limit".into()]),
            Error::UnknownCommit => Self::UnknownCommit,
            Error::RollbackFailed { cause, rollback } => Self::RollbackFailed {
                cause: Box::new((*cause).into()),
                rollback: Box::new((*rollback).into()),
            },
            other => Self::Provider(Box::new(other)),
        }
    }
}
