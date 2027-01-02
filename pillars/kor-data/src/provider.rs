//! Contracts for a contributor that supplies managed records.

#[cfg(feature = "store")]
mod cursor;
#[cfg(feature = "store")]
mod group;
#[cfg(feature = "store")]
pub use group::{Group, GroupLimit};
#[cfg(feature = "store")]
pub mod managed;
#[cfg(feature = "store")]
pub use cursor::{Cursor, cursor};

use linqr::ir::{FieldId, LogicalPlan, Scalar};
use linqr::{BoxFuture, Fetch, HasKey};

use crate::Error;
pub use crate::databases::{Adapter, DatabaseProvider as Database, Offer, Settings};
pub use crate::transaction::{Participant, enlist, in_transaction};

#[cfg(feature = "blob")]
pub use crate::blob::fields as content_fields;

/// Models without the content feature have no managed binary handles.
#[cfg(not(feature = "blob"))]
pub fn content_fields<T: HasKey>() -> Vec<FieldId> {
    Vec::new()
}

/// Optional administration on one configured mapping. Verification
/// does not imply the ability to change the installed contract.
pub trait Catalog<T: HasKey>: Send + Sync {
    fn verify<'a>(
        &'a self,
        partition: &'a Partition,
        policy: &'a linqr::policy::Policy<T>,
    ) -> BoxFuture<'a, Result<(), Error>>;

    /// Read committed requests for this mapping without claiming them.
    fn pending(&self) -> BoxFuture<'_, Result<Vec<crate::Pending<T::Key>>, Error>>
    where
        T::Key: linqr::FromRow,
    {
        Box::pin(async { Err(Error::IncompleteCoverage) })
    }

    fn change_rules<'a>(
        &'a self,
        _partition: &'a Partition,
        _old: &'a linqr::policy::Policy<T>,
        _new: &'a linqr::policy::Policy<T>,
    ) -> BoxFuture<'a, Result<(), Error>> {
        Box::pin(async { Err(Error::IncompleteCoverage) })
    }
}

/// Use the host's complete rules when inside a host. Only standalone
/// administration may fall back to a model's own declaration.
pub fn installed_rules<T: HasKey>()
-> Result<Option<std::sync::Arc<linqr::policy::Policy<T>>>, crate::AccessError> {
    match crate::rules::<T>() {
        Err(crate::AccessError::Scope(kor::ScopeError::Outside)) => Ok(None),
        rules => rules.map(Some),
    }
}

/// Fields declared individually unique within the mapping or a named scope.
/// The provider chooses how to enforce this requirement across writers.
pub fn unique_fields<T: HasKey>() -> impl Iterator<Item = &'static linqr::entity::ColumnDef> {
    T::schema()
        .columns
        .iter()
        .filter(|column| column.note("kor.data", "unique").is_some())
}

/// The requested fields in selection order.
pub struct Observation {
    pub values: Vec<Scalar>,
}

pub use crate::container::Partition;
pub use crate::record::KeySelection;
pub use crate::resource::resource_name;

/// Membership within one partition. A retained record keeps its key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rows {
    Live,
    Archived,
    All,
}

/// All mandatory restrictions on one read, including every batch of a lookup.
/// `None` means the model has no archive. A provider must reject populated
/// restrictions it cannot apply before the first caller stage.
pub struct ReadScope<'a, T: HasKey> {
    pub partition: &'a Partition,
    pub visible: Option<&'a linqr::Rule<T>>,
    pub rows: Option<Rows>,
}

/// Apply the partition and any mandatory row rule before the first caller
/// stage. Refuse unsupported questions without returning rows.
pub trait Read<T: HasKey>: Send + Sync + 'static {
    /// The binding enlists all managed operations in a single transaction.
    fn supports_transactions(&self) -> bool {
        false
    }

    /// Start invalidating the complete answer before the first read. Drop the
    /// returned connection to stop. One-shot providers refuse this capability.
    #[cfg(feature = "watch")]
    fn observe(
        &self,
        _signal: kor::watch::Signal,
    ) -> Result<Box<dyn Send + Sync>, kor::watch::WatchError> {
        Err(kor::watch::WatchError::Source(
            "This source does not offer live answers.".into(),
        ))
    }

    /// Attach readers for this observation's content before it becomes
    /// editable. A projection never reaches this hook. A provider without
    /// content support must refuse the model before accepting writes.
    fn bind(&self, _partition: &Partition, _record: &T) -> Result<(), Error> {
        if content_fields::<T>().is_empty() {
            Ok(())
        } else {
            Err(Error::Incompatible)
        }
    }

    /// Honor the question's reduction. A count returns one
    /// observation containing a single U64, even for an empty selection.
    /// Refuse unsupported reductions before reading any values.
    fn read(
        &self,
        scope: &ReadScope<'_, T>,
        question: &LogicalPlan<T>,
        fetch: Fetch,
        whole: bool,
    ) -> BoxFuture<'static, Result<Vec<Observation>, Error>>;

    /// Stream this selection with bounded buffering. Refuse when native
    /// iteration is unavailable. A collected read cannot implement this contract.
    #[cfg(feature = "store")]
    fn scan(
        &self,
        _scope: &ReadScope<'_, T>,
        _question: &LogicalPlan<T>,
        _whole: bool,
    ) -> Result<Cursor, Error> {
        Err(Error::Incompatible)
    }

    /// One observation per matching identity, in one snapshot. The combined
    /// question covers every distinct key. A provider that splits the work
    /// must keep the same scope and snapshot for every part and use
    /// [`KeySelection::chunks`] to preserve the caller's complete window.
    fn read_many(
        &self,
        scope: &ReadScope<'_, T>,
        selection: &KeySelection<T>,
    ) -> BoxFuture<'static, Result<Vec<Observation>, Error>> {
        self.read(scope, selection.combined().plan(), Fetch::All, true)
    }
}

/// The author's write choice, independent of the provider's storage metadata.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    Create,
    Replace,
    Archive,
    Restore,
    /// Remove a live key. With retention, keep the stored row in the archive.
    Delete,
}

/// A decision Data has checked against the current model, scope and rules.
/// Only the managed write path can submit this value. The provider can
/// consume it once without copying binary fields.
pub struct Proposal<'a, T: HasKey> {
    pub(crate) retained: bool,
    pub(crate) record: &'a T,
    pub(crate) partition: Partition,
    pub(crate) values: Vec<Scalar>,
    pub(crate) intent: Intent,
    pub(crate) policy: &'a linqr::policy::Policy<T>,
}

impl<'a, T: HasKey> Proposal<'a, T> {
    /// Required even for a create or replace, so a tombstone cannot be overwritten.
    pub fn retained(&self) -> bool {
        self.retained
    }

    /// Borrow the checked value to capture pending content before consuming
    /// the scalar parameters with [`Self::into_parts`].
    pub fn record(&self) -> &'a T {
        self.record
    }

    /// Delete carries only the declared key fields in key order.
    /// Other operations carry the complete model in schema order.
    pub fn into_parts(self) -> (Partition, Vec<Scalar>, Intent, &'a linqr::policy::Policy<T>) {
        (self.partition, self.values, self.intent, self.policy)
    }
}

/// Check the store's required policy in the same transaction as the write.
pub trait Write<T: HasKey>: std::any::Any + Send + Sync {
    /// Offer bounded execution for a managed selection without opening
    /// storage. Return None to keep ordinary individually acknowledged writes.
    #[cfg(feature = "store")]
    fn group(
        self: std::sync::Arc<Self>,
        _partition: &Partition,
        _intent: Intent,
        _retained: bool,
    ) -> Option<Group<T>> {
        None
    }

    /// Move an edited value between bindings in one operation. Reject
    /// incompatible bindings before destination preparation. A failed move must leave both
    /// records alone even when the caller handles the failure locally.
    fn move_from(
        &self,
        _source: &dyn Write<T>,
        _remove: Proposal<'_, T>,
        _create: Proposal<'_, T>,
    ) -> Result<BoxFuture<'static, Result<(), Error>>, Error> {
        Err(Error::Incompatible)
    }

    /// Resolve a new copy's destination before its source bytes are opened.
    /// A provider with one unnamed placement needs no extra configuration.
    #[cfg(feature = "blob")]
    fn destination(
        &self,
        partition: &Partition,
        _field: FieldId,
        requested: Option<&'static str>,
    ) -> Result<Option<&'static str>, Error> {
        if !partition.keys.is_empty() || partition.has_name() {
            return Err(Error::Incompatible);
        }
        match requested {
            Some(name) => Err(Error::MissingDestination(name)),
            None => Ok(None),
        }
    }

    fn write(&self, proposal: Proposal<'_, T>) -> BoxFuture<'static, Result<(), Error>>;
}
