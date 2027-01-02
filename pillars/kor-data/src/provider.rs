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

use linqr::ir::{FieldId, Scalar};
use linqr::{BoxFuture, HasKey};
use std::any::Any;

use crate::Error;
pub use crate::databases::{Adapter, DatabaseProvider as Database, Settings};
pub use crate::transaction::{Participant, enlist, in_transaction};
pub use kor::library as family;

#[cfg(feature = "blob")]
pub use crate::blob::fields as content_fields;

/// Models without the content feature have no managed binary handles.
#[cfg(not(feature = "blob"))]
pub fn content_fields<T: HasKey>() -> Vec<FieldId> {
    Vec::new()
}

/// Optional administration on one configured mapping. Verification
/// does not imply the ability to change the installed contract.
pub trait Catalog: Send + Sync {
    fn verify<'a>(
        &'a self,
        partition: &'a Partition,
        policy: &'a dyn Requirements,
    ) -> BoxFuture<'a, Result<(), Error>>;

    /// Read committed requests for this mapping without claiming them.
    fn pending(&self) -> BoxFuture<'_, Result<Vec<crate::Pending<Vec<Scalar>>>, Error>> {
        Box::pin(async { Err(Error::IncompleteCoverage) })
    }

    fn change_rules<'a>(
        &'a self,
        _partition: &'a Partition,
        _old: &'a dyn Requirements,
        _new: &'a dyn Requirements,
    ) -> BoxFuture<'a, Result<(), Error>> {
        Box::pin(async { Err(Error::IncompleteCoverage) })
    }
}

/// Use the host's complete rules when inside a host. Only standalone
/// administration may fall back to a model's own declaration.
pub fn installed_rules<T: crate::Entity>()
-> Result<Option<std::sync::Arc<linqr::policy::Policy<T>>>, crate::AccessError> {
    match crate::rules::<T>() {
        Err(crate::AccessError::Scope(kor::ScopeError::Outside)) => Ok(None),
        rules => rules.map(Some),
    }
}

/// Fields declared individually unique within the mapping or a named scope.
/// The provider chooses how to enforce this requirement across writers.
pub fn unique_fields(
    schema: &'static linqr::entity::Schema,
) -> impl Iterator<Item = &'static linqr::entity::ColumnDef> {
    schema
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

/// A typed handle supplied directly by an author. Conventional bindings
/// instead receive a checked descriptor from the host.
pub trait Mapped<T: HasKey> {}

/// The schema information a family needs when choosing a physical layout.
#[derive(Clone, Copy)]
pub struct Descriptor {
    pub schema: &'static linqr::entity::Schema,
    pub name: Option<&'static str>,
    pub retained: fn() -> Result<bool, Error>,
    #[cfg(feature = "store")]
    pub content: fn() -> Result<Vec<FieldId>, managed::Error>,
}
impl Descriptor {
    pub fn of<T: crate::Entity>() -> Result<Self, Error> {
        if T::schema().key != T::KEY_FIELDS
            || T::KEY_FIELDS.is_empty()
            || T::schema().columns.len() != T::LEAVES
        {
            return Err(Error::InvalidValue);
        }
        Ok(Self {
            schema: T::schema(),
            name: resource_name::<T>()?,
            retained: crate::retains::<T>,
            #[cfg(feature = "store")]
            content: managed::owned_content::<T>,
        })
    }
}

/// Lower an author's typed policy only when the family needs to check a writer.
pub trait Requirements: Any + Send + Sync {
    #[cfg(feature = "store")]
    fn lower(&self) -> Result<(linqr_store::PhysicalTemplate, Vec<Scalar>), managed::Error>;
}
impl<T: HasKey> Requirements for linqr::policy::Policy<T> {
    #[cfg(feature = "store")]
    fn lower(&self) -> Result<(linqr_store::PhysicalTemplate, Vec<Scalar>), managed::Error> {
        self.passing().lower()
    }
}

#[cfg(feature = "store")]
fn check_fields<T: HasKey>(rule: &linqr::Rule<T>) -> Result<(), managed::Error> {
    let content = content_fields::<T>();
    if !content.is_empty()
        && rule
            .needed_fields(false)
            .iter()
            .any(|f| content.contains(f))
    {
        return Err(managed::Error::Unsupported);
    }
    Ok(())
}

/// Access only the owned fields the family must attach or persist.
pub trait Content: Any {
    #[cfg(feature = "blob")]
    fn has_content(&self) -> bool;
    #[cfg(feature = "blob")]
    fn blob(&self, field: FieldId) -> Result<crate::Blob, Error>;
    #[cfg(feature = "blob")]
    fn preferred(&self) -> Option<&'static str>;
    #[cfg(feature = "blob")]
    fn scoped(&self) -> Option<&'static str>;
}
impl<T: HasKey> Content for T {
    #[cfg(feature = "blob")]
    fn has_content(&self) -> bool {
        !content_fields::<T>().is_empty()
    }
    #[cfg(feature = "blob")]
    fn blob(&self, field: FieldId) -> Result<crate::Blob, Error> {
        crate::blob::get(self, field)
    }
    #[cfg(feature = "blob")]
    fn preferred(&self) -> Option<&'static str> {
        crate::Destination::<T>::preferred()
    }
    #[cfg(feature = "blob")]
    fn scoped(&self) -> Option<&'static str> {
        crate::Destination::<T>::scoped()
    }
}

#[derive(Clone, Copy)]
pub struct ReadScope<'a> {
    pub partition: &'a Partition,
    pub rows: Option<Rows>,
}

/// The model and its visibility rule stay together until lowering. A family
/// can request key chunks without rebuilding the caller's selection.
pub struct Selection<'a> {
    pub scope: ReadScope<'a>,
    pub whole: bool,
    pub fetch: linqr::Fetch,
    question: &'a dyn Any,
    visible: Option<&'a dyn Any>,
    #[cfg(feature = "store")]
    lower: &'a dyn Fn(
        Option<std::num::NonZeroUsize>,
    ) -> Result<Vec<managed::Lowered<ReadScope<'a>>>, managed::Error>,
}

/// The native LinqR inputs for a reader that knows its model.
pub struct TypedSelection<'a, T: HasKey> {
    pub question: &'a linqr::ir::LogicalPlan<T>,
    pub visible: Option<&'a linqr::Rule<T>>,
}

impl<'a> Selection<'a> {
    /// Apply visibility before any caller stages, including a lookup window.
    pub fn typed<T: HasKey>(&self) -> Result<TypedSelection<'a, T>, Error> {
        Ok(TypedSelection {
            question: self.question.downcast_ref().ok_or(Error::Incompatible)?,
            visible: self
                .visible
                .map(|rule| rule.downcast_ref().ok_or(Error::Incompatible))
                .transpose()?,
        })
    }
    /// When splitting a key lookup, execute all parts in one snapshot.
    #[cfg(feature = "store")]
    pub fn lower(
        &self,
        limit: Option<std::num::NonZeroUsize>,
    ) -> Result<Vec<managed::Lowered<ReadScope<'a>>>, managed::Error> {
        (self.lower)(limit)
    }
    #[cfg(feature = "store")]
    pub fn single(&self) -> Result<managed::Lowered<ReadScope<'a>>, managed::Error> {
        self.lower(None)?.pop().ok_or(managed::Error::Unsupported)
    }
}

pub(crate) fn select<T: HasKey, R>(
    scope: ReadScope<'_>,
    visible: Option<&linqr::Rule<T>>,
    question: &linqr::ir::LogicalPlan<T>,
    batch: Option<&KeySelection<T>>,
    fetch: linqr::Fetch,
    whole: bool,
    run: impl FnOnce(Selection<'_>) -> R,
) -> R {
    #[cfg(feature = "store")]
    let lower = |limit| {
        let one =
            |plan: &linqr::ir::LogicalPlan<T>| managed::lower(scope, visible, plan, fetch, whole);
        if let (Some(batch), Some(size)) = (batch, limit) {
            return batch.chunks(size).map(|q| one(q.plan())).collect();
        }
        Ok(vec![one(question)?])
    };
    #[cfg(not(feature = "store"))]
    let _ = batch;
    run(Selection {
        question,
        visible: visible.map(|rule| rule as &dyn Any),
        fetch,
        scope,
        // A prepared page includes extra cursor values after the model.
        whole: whole && question.cursor_keys().is_empty(),
        #[cfg(feature = "store")]
        lower: &lower,
    })
}

/// Apply the partition and mandatory restrictions before the caller's question.
/// Refuse unsupported selections before returning rows.
pub trait Read: Send + Sync + 'static {
    fn supports_transactions(&self) -> bool {
        false
    }
    #[cfg(feature = "watch")]
    fn observe(
        &self,
        _signal: kor::watch::Signal,
    ) -> Result<Box<dyn Send + Sync>, kor::watch::WatchError> {
        Err(kor::watch::WatchError::Source(
            "This source does not offer live answers.".into(),
        ))
    }
    #[cfg(feature = "blob")]
    fn attach(&self, _partition: &Partition, record: &dyn Content) -> Result<(), Error> {
        if record.has_content() {
            Err(Error::Incompatible)
        } else {
            Ok(())
        }
    }
    fn read(&self, selection: Selection<'_>)
    -> BoxFuture<'static, Result<Vec<Observation>, Error>>;
    #[cfg(feature = "store")]
    fn scan(&self, _selection: Selection<'_>) -> Result<Cursor, Error> {
        Err(Error::Incompatible)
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
pub struct Proposal<'a> {
    pub(crate) retained: bool,
    pub(crate) record: &'a (dyn Content + Sync),
    pub(crate) partition: Partition,
    pub(crate) values: Vec<Scalar>,
    pub(crate) intent: Intent,
    pub(crate) policy: &'a dyn Requirements,
}

impl<'a> Proposal<'a> {
    /// Required even for a create or replace, so a tombstone cannot be overwritten.
    pub fn retained(&self) -> bool {
        self.retained
    }

    /// Borrow the checked value to capture pending content before consuming
    /// the scalar parameters with [`Self::into_parts`].
    pub fn record(&self) -> &'a dyn Content {
        self.record
    }

    /// Delete carries only the declared key fields in key order.
    /// Other operations carry the complete model in schema order.
    pub fn into_parts(self) -> (Partition, Vec<Scalar>, Intent, &'a dyn Requirements) {
        (self.partition, self.values, self.intent, self.policy)
    }
}

/// Check the store's required policy in the same transaction as the write.
pub trait Write: std::any::Any + Send + Sync {
    /// Offer bounded execution for a managed selection without opening
    /// storage. Return None to keep ordinary individually acknowledged writes.
    #[cfg(feature = "store")]
    fn group(
        self: std::sync::Arc<Self>,
        _partition: &Partition,
        _intent: Intent,
        _retained: bool,
    ) -> Option<Group> {
        None
    }

    /// Move an edited value between bindings in one operation. Reject
    /// incompatible bindings before destination preparation. A failed move must leave both
    /// records alone even when the caller handles the failure locally.
    fn move_from(
        &self,
        _source: &dyn Write,
        _remove: Proposal<'_>,
        _create: Proposal<'_>,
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

    fn write(&self, proposal: Proposal<'_>) -> BoxFuture<'static, Result<(), Error>>;
}

/// Durable work for a bound model. The author retains the typed predicate.
#[derive(Clone)]
pub struct Obligation {
    pub name: String,
    pub transition: crate::Transition,
    pub when: std::sync::Arc<dyn Predicate>,
}

/// The same predicate can be lowered by any managed family.
pub trait Predicate: Any + Send + Sync {
    #[cfg(feature = "store")]
    fn lower(&self) -> Result<(linqr_store::PhysicalTemplate, Vec<Scalar>), managed::Error>;

    /// LinqR requires the original typed rule for this compiler entry.
    #[cfg(feature = "sql")]
    fn relational(
        &self,
        dialect: linqr_store::sql::RelationalDialect,
    ) -> Result<RelationalPredicate, managed::Error>;
}

#[cfg(feature = "sql")]
pub type RelationalPredicate = (
    linqr_store::sql::ChunkList,
    Vec<linqr_store::sql::BindRecipe>,
    Vec<Scalar>,
);

impl<T: HasKey> Predicate for linqr::Rule<T> {
    #[cfg(feature = "store")]
    fn lower(&self) -> Result<(linqr_store::PhysicalTemplate, Vec<Scalar>), managed::Error> {
        check_fields(self)?;
        linqr_store::lower_to_physical(None, self, linqr::Fetch::All)
            .map_err(|_| managed::Error::Unsupported)
    }
    #[cfg(feature = "sql")]
    fn relational(
        &self,
        dialect: linqr_store::sql::RelationalDialect,
    ) -> Result<RelationalPredicate, managed::Error> {
        check_fields(self)?;
        linqr_store::sql::compile_relational_where(
            self,
            dialect,
            linqr_store::StorageError::unsupported,
        )
        .map_err(|_| managed::Error::Unsupported)
    }
}

impl Obligation {
    pub fn new<T: HasKey>(reaction: &crate::Reaction<T>) -> Self {
        Self {
            name: reaction.name.clone(),
            transition: reaction.transition,
            when: std::sync::Arc::new(reaction.when.clone()),
        }
    }
    pub fn valid_name(name: &str) -> bool {
        !name.trim().is_empty() && !name.contains('\0')
    }
}
