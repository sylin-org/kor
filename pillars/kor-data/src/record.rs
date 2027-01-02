#[cfg(feature = "guard")]
mod comparison;
#[cfg(feature = "guard")]
pub use comparison::Conflict;
mod lookup;
pub use lookup::KeySelection;
pub use lookup::{FindMany, WithinSelection};

use std::fmt;
use std::sync::Arc;

use kor::Scope;
use linqr::exec::KeyArg;
use linqr::ir::Scalar;
use linqr::query::{IntoFilter, Query};
use linqr::{BoxFuture, Fetch, FromRow, HasKey, LinqSource, Question};

use crate::operation::{Choices, Save};
use crate::provider::{Intent, Observation, Partition, Proposal, Read, Rows, Write};
use crate::{AccessError, Records, Retention, Store, retention, route::Sources, rules};

pub(crate) struct Source<T: HasKey> {
    // A configured database can bind more than one partition. Its
    // identity changes when a host replaces it under the same name.
    pub database: Option<crate::databases::Destination<T>>,
    pub create: Option<crate::databases::Provision>,
    pub read: Arc<dyn Read<T>>,
    pub write: Option<Arc<dyn Write<T>>>,
}

impl<T: HasKey> Source<T> {
    pub(super) async fn prepare(&self) -> Result<(), Error> {
        if let Some(first) = &self.create {
            first.ensure().await?;
        }
        Ok(())
    }
}

pub(super) struct Selected<T: HasKey> {
    pub supplier: Option<usize>,
    pub source: Arc<Source<T>>,
    pub partition: Partition,
}

impl<T: HasKey> Selected<T> {
    pub fn same_binding(&self, other: &Self) -> bool {
        self.partition == other.partition && Arc::ptr_eq(&self.source, &other.source)
    }
}

// Collected reads can enlist in a transaction. Only the streaming cursor
// needs the additional prohibition in rows::selected.
pub(crate) fn selected<T: Record>() -> Result<Selected<T>, Error> {
    rules::<T>().map_err(Error::Access)?;
    let selected = current::<T>()?;
    if Scope::get::<Arc<Selected<T>>>().is_ok_and(|p| !selected.same_binding(&p)) {
        return Err(Error::RouteChanged);
    }
    Ok(selected)
}

impl<T: Record> Selected<T> {
    pub(crate) fn check(&self, membership: Option<Rows>) -> Result<(), Error> {
        if !self.same_binding(&selected::<T>()?)
            || retention::selection::<T>(membership.unwrap_or(Rows::Live))? != membership
        {
            return Err(Error::RouteChanged);
        }
        Ok(())
    }
}

pub(super) fn current<T: HasKey>() -> Result<Selected<T>, Error> {
    let sources = Scope::get::<Sources<T>>().map_err(|_| Error::NoSource)?;
    let partition = crate::container::current::<T>()?;
    let selected = sources.select(partition)?;
    if crate::provider::in_transaction() && !selected.source.read.supports_transactions() {
        return Err(Error::SplitTransaction);
    }
    Ok(selected)
}

/// Operations available on a managed model.
pub trait Record: HasKey + Send + Sync {
    /// Await all records or feed the lazy selection directly into a write.
    #[cfg(feature = "store")]
    fn all() -> crate::ReadMany<Self> {
        crate::ReadMany::new(Self::records().take(None))
    }
    fn records() -> Records<Self> {
        Records::new()
    }
    fn query<R: IntoFilter<Self>>(f: impl Fn(&Self::Proxy) -> R) -> Query<Records<Self>> {
        Self::records().query(f)
    }
    /// Follow the current matching records in this scope. Only the first
    /// listener starts observation. Use [`crate::WatchQuery`] on an existing query.
    #[cfg(feature = "watch")]
    fn watch<R: IntoFilter<Self>>(
        f: impl Fn(&Self::Proxy) -> R,
    ) -> kor::watch::Watch<Self, Self::Key> {
        crate::WatchQuery::watch(Self::query(f))
    }
    fn find(key: impl KeyArg<Self::Key>) -> impl Future<Output = Result<Option<Self>, Error>> {
        Self::records().find(key)
    }

    /// Look up keys together, preserving input order, duplicates and gaps.
    fn find_many(keys: impl IntoIterator<Item = impl KeyArg<Self::Key>>) -> FindMany<Self> {
        FindMany::new(keys)
    }

    /// Return `Error::NotFound` when no visible record has this key.
    fn require(key: impl KeyArg<Self::Key>) -> impl Future<Output = Result<Self, Error>> {
        let lookup = Self::find(key);
        async move { lookup.await?.ok_or(Error::NotFound) }
    }

    /// Require each child to name a live parent through this key.
    fn reference<C: Record>(
        field: impl Fn(&C::Proxy) -> linqr::capture::Val<Self::Key>,
    ) -> Result<crate::Reference<Self, C>, crate::LimitError>
    where
        Self::Key: linqr::ColumnType,
    {
        crate::Reference::new(field)
    }

    /// Limit matching children by a field on the parent they name.
    fn limit<C: Record>(
        rows: linqr::Rule<C>,
        owner: impl Fn(&C::Proxy) -> linqr::capture::Val<Option<Self::Key>>,
        capacity: impl Fn(&Self::Proxy) -> linqr::capture::Val<u64>,
    ) -> Result<crate::CountLimit<Self, C>, crate::LimitError>
    where
        Self::Key: linqr::ColumnType,
    {
        crate::CountLimit::new(rows, owner, capacity)
    }

    /// Save under this key in the current scope, creating or replacing a live value.
    fn save(&self) -> Save<Self> {
        Save::new(self.duplicate(), Intent::Replace)
    }
    /// Require a new key.
    fn insert(&self) -> Save<Self> {
        Save::new(self.duplicate(), Intent::Create)
    }
    fn upsert(&self) -> Save<Self> {
        self.save()
    }
    /// Remove the stored value, applying any contributed retention choice.
    fn delete(self) -> impl Future<Output = Result<(), Box<Refused<Self>>>> + Send {
        async move {
            persist(self, Intent::Delete)
                .await
                .map(drop)
                .map_err(Box::new)
        }
    }
    /// Copy these values and remove the source in one operation.
    fn move_to(
        self,
        destination: crate::PartitionScope,
    ) -> impl Future<Output = Result<Self, Box<Refused<Self>>>> + Send {
        async move {
            #[cfg(feature = "watch")]
            let mut report = crate::outcomes::Report::start(crate::WriteUnit::Record);
            let result = transfer(
                &self,
                destination,
                #[cfg(feature = "watch")]
                &mut report,
            )
            .await;
            #[cfg(feature = "watch")]
            report.record(&result);
            match result {
                Ok(()) => Ok(self),
                Err(reason) => Err(Box::new(Refused {
                    proposal: self,
                    reason,
                })),
            }
        }
    }
    /// Compare this proposal with the permitted fields at the current destination.
    #[cfg(feature = "guard")]
    fn compare<P>(
        &self,
        permit: &linqr::guard::Permit<'_, Self>,
        select: impl Fn(&Self::Proxy) -> P,
    ) -> impl Future<Output = Result<Conflict<P::Out>, Error>>
    where
        P: linqr::query::IntoSelect<Self>,
        P::Out: kor::Projection,
    {
        comparison::compare(self, permit, select)
    }
}

impl<T: HasKey + Send + Sync> Record for T {}

pub(crate) struct Row<T: HasKey> {
    pub(crate) data: Observation,
    pub(crate) partition: Partition,
    pub(crate) source: Arc<Source<T>>,
}

fn decode<U: FromRow>(values: Vec<Scalar>) -> Result<U, Error> {
    if values.len() != U::WIDTH {
        return Err(Error::Decode);
    }
    let mut values = values.into_iter();
    let result = U::try_from_row(&mut values).map_err(|_| Error::Decode)?;
    if values.next().is_some() {
        return Err(Error::Decode);
    }
    Ok(result)
}

impl<T: HasKey> Row<T> {
    pub(crate) fn entity(self) -> Result<T, Error> {
        let value = decode(self.data.values)?;
        self.source.read.bind(&self.partition, &value)?;
        Ok(value)
    }

    pub(crate) fn plain<U: FromRow>(self) -> Result<U, Error> {
        decode(self.data.values)
    }
}

pub(crate) fn selection<T: Record>(
    request: &Records<T>,
) -> Result<(Selected<T>, Option<Rows>), Error> {
    Ok((selected::<T>()?, retention::selection::<T>(request.rows)?))
}

pub(crate) fn fetch<T: Record, K, R: 'static>(
    request: &Records<T>,
    question: &Question<T, K>,
    batch: Option<&KeySelection<T>>,
    fetch: Fetch,
    whole: bool,
    decode: fn(Row<T>) -> Result<R, Error>,
) -> BoxFuture<'static, Result<Vec<R>, Error>> {
    // LinqR's Dispatch enters here on first poll, in the caller's scope.
    let (origin, rows) = match selection(request) {
        Ok(pair) => pair,
        Err(e) => return Box::pin(async move { Err(e) }),
    };
    let visible = request.visible.as_ref();
    let scope = crate::provider::ReadScope {
        partition: &origin.partition,
        visible,
        rows,
    };
    let pending = if let Some(batch) = batch {
        if batch.keys.is_empty() {
            return Box::pin(async { Ok(Vec::new()) });
        }
        origin.source.read.read_many(&scope, batch)
    } else {
        origin
            .source
            .read
            .read(&scope, question.plan(), fetch, whole)
    };
    let lookup = batch.is_some();
    Box::pin(async move {
        origin.source.prepare().await?;
        let result = pending.await;
        if lookup {
            origin.check(rows)?;
        }
        result?
            .into_iter()
            .map(|data| {
                decode(Row {
                    data,
                    partition: origin.partition.clone(),
                    source: origin.source.clone(),
                })
            })
            .collect()
    })
}

#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    Access(AccessError),
    Scope(kor::ScopeError),
    NoSource,
    UnknownStore(Store),
    UnknownProvider(String),
    AmbiguousStore,
    NameCollision,
    IncompleteCoverage,
    AtStore(Store, Box<Error>),
    AmbiguousContainer(&'static str, &'static str),
    ResourceConflict(
        &'static std::panic::Location<'static>,
        &'static std::panic::Location<'static>,
    ),
    SplitTransaction,
    TransactionAborted,
    NestedTransaction,
    RollbackRequested(String),
    RollbackFailed {
        cause: Box<Error>,
        rollback: Box<Error>,
    },
    ReadOnly,
    RouteChanged,
    #[cfg(feature = "blob")]
    MissingDestination(&'static str),
    #[cfg(feature = "blob")]
    AmbiguousDestination,
    NotFound,
    Unavailable,
    Conflict,
    Incompatible,
    DuplicateReaction(
        String,
        &'static std::panic::Location<'static>,
        &'static std::panic::Location<'static>,
    ),
    DuplicateRetention(&'static str),
    RetentionRequired,
    UnsavedChanges,
    UnknownCommit,
    Rejected(Vec<String>),
    InvalidValue,
    Decode,
    Provider(Box<dyn std::error::Error + Send + Sync>),
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Access(e) => e.fmt(f),
            Self::NameCollision => f.write_str("Two model or partition mappings address the same resource. Choose distinct physical names."),
            Self::ResourceConflict(first, second) => write!(f, "Conflicting Data resource declarations at {first} and {second}. Offer one source and one contributor per name position."),
            Self::Scope(e) => e.fmt(f),
            Self::NoSource => f.write_str("Choose a source for this model before reading it."),
            Self::UnknownProvider(provider) => write!(f,"No direct database adapter supplies {provider:?}."),
            Self::UnknownStore(store) => write!(f, "Bind a store named {:?} for this model or choose a configured store.", store.name()),
            Self::AmbiguousContainer(model, name) => write!(f,"Invalid or duplicate container contribution {name:?} for {model}. Choose a distinct nonempty name."),
            Self::AtStore(store, reason) => write!(f, "Checking store {:?} failed. {reason}", store.name()),
            Self::IncompleteCoverage => f.write_str("This operation cannot cover every location. Select an explicit placement or supply the missing mapping."),
            Self::AmbiguousStore => f.write_str("Use distinct nonempty store names and choose one default or placement for this model."),
            Self::TransactionAborted => f.write_str("The transaction is no longer usable. Start again with a fresh observation."),
            Self::NestedTransaction => f.write_str("A transaction is already active. Use the current transaction for this work."),
            Self::RollbackRequested(reason) => write!(f, "Rollback requested. {reason}"),
            Self::RollbackFailed { cause, rollback } => write!(f, "{cause} Rollback could not be confirmed. {rollback}"),
            Self::SplitTransaction => f.write_str("Save these edits together through one transaction owner."),
            Self::ReadOnly => f.write_str("This binding only supports reads."),
            Self::RouteChanged => {
                f.write_str("The store or partition changed. Retry in the original scope or start a fresh read.")
            }
            #[cfg(feature = "blob")]
            Self::MissingDestination(name) => write!(
                f,
                "This field has no destination named {name:?}. Bind it or choose an available destination."
            ),
            #[cfg(feature = "blob")]
            Self::AmbiguousDestination => f.write_str(
                "Several destinations are available. Choose one for this save or set a default for this model."
            ),
            Self::NotFound => f.write_str("No record was found for this key."),
            Self::Unavailable => f.write_str("The store or data source is unavailable."),
            Self::Conflict => {
                f.write_str("The write conflicted. Read the current record before retrying.")
            }
            Self::Incompatible => {
                f.write_str("The model and store disagree. Check the mapping and installed rules.")
            }
            Self::DuplicateReaction(name, first, second) => write!(f, "Reaction {name:?} was declared at both {first} and {second}. Choose distinct names for this model."),
            Self::DuplicateRetention(model) => write!(f, "Choose a single retention declaration for {model}."),
            Self::RetentionRequired => f.write_str("Enable retention for this model to change or inspect membership."),
            Self::UnsavedChanges => f.write_str(
                "The stored fields differ from this value. Reload or save your edits before archiving or restoring it.",
            ),
            Self::UnknownCommit => {
                f.write_str("The commit result is unknown. Reconcile before retrying.")
            }
            Self::Rejected(codes) => {
                write!(f, "These rules rejected the proposal: {}", codes.join(", "))
            }
            Self::InvalidValue => {
                f.write_str("The proposal contains a value the model cannot encode.")
            }
            Self::Decode => {
                f.write_str("The store returned a row incompatible with the requested shape.")
            }
            Self::Provider(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Access(e) => Some(e),
            Self::Scope(e) => Some(e),
            Self::AtStore(_, reason) => Some(reason.as_ref()),
            Self::Provider(e) => Some(e.as_ref()),
            Self::RollbackFailed { cause, .. } => Some(cause.as_ref()),
            _ => None,
        }
    }
}

/// A refused write returns the caller's proposal, including the supplied key.
pub struct Refused<T> {
    pub proposal: T,
    pub reason: Error,
}

impl<T> fmt::Debug for Refused<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Refused")
            .field("reason", &self.reason)
            .finish_non_exhaustive()
    }
}

impl<T> fmt::Display for Refused<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let cause = match &self.reason {
            Error::Access(AccessError::Unmanaged(_)) => "The model is unmanaged.",
            Error::NoSource => "No store is bound.",
            Error::ReadOnly => "The selected store is read-only.",
            other => return other.fmt(f),
        };
        write!(
            f,
            "Cannot write {}. {cause} Choose a writable store or bind one with .store(table).",
            std::any::type_name::<T>()
        )
    }
}
impl<T> std::error::Error for Refused<T> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.reason)
    }
}

impl<T> From<Refused<T>> for Error {
    fn from(failure: Refused<T>) -> Self {
        failure.reason
    }
}

impl<T> From<Box<Refused<T>>> for Error {
    fn from(failure: Box<Refused<T>>) -> Self {
        failure.reason
    }
}

fn identity<T: Record>(value: &T) -> Result<Vec<Scalar>, Error> {
    T::KEY_FIELDS
        .iter()
        .map(|&id| {
            let key = value
                .try_field_scalar(id)
                .map_err(|_| Error::InvalidValue)?;
            T::schema()
                .col(id)
                .domain
                .contains(&key)
                .then_some(key)
                .ok_or(Error::InvalidValue)
        })
        .collect()
}

pub(super) fn prepare<'a, T: Record>(
    selected: Selected<T>,
    value: &'a T,
    intent: Intent,
    policy: &'a linqr::policy::Policy<T>,
    pinned: Option<&Selected<T>>,
) -> Result<(Arc<Source<T>>, Proposal<'a, T>), Error> {
    use linqr::policy::Rejected;
    let Selected {
        source, partition, ..
    } = selected;
    if let Some(target) = pinned
        && (!Arc::ptr_eq(&target.source, &source) || target.partition != partition)
    {
        return Err(Error::RouteChanged);
    }
    let (intent, retained) = retention::write::<T>(intent)?;
    if source.write.is_none() {
        return Err(Error::ReadOnly);
    }
    let values = if intent == Intent::Delete {
        identity(value)?
    } else {
        let values = value.try_leaf_scalars().map_err(|_| Error::InvalidValue)?;
        policy.validate(value).map_err(|reject| match reject {
            Rejected::Violations { violations, .. } => {
                Error::Rejected(violations.into_iter().map(|v| v.code).collect())
            }
            Rejected::Evaluation { .. } => Error::InvalidValue,
        })?;
        values
    };
    Ok((
        source,
        Proposal {
            retained,
            record: value,
            partition,
            values,
            intent,
            policy,
        },
    ))
}

pub(crate) async fn persist<T: Record>(value: T, intent: Intent) -> Result<T, Refused<T>> {
    persist_with(value, intent, Choices::default()).await
}

pub(crate) async fn write_checked<T: Record>(
    value: &T,
    intent: Intent,
    pinned: Option<&Selected<T>>,
    #[cfg(feature = "watch")] report: &mut crate::outcomes::Report,
) -> Result<(), Error> {
    let policy = rules::<T>().map_err(Error::Access)?;
    let (source, proposal) = prepare(current::<T>()?, value, intent, &policy, pinned)?;
    let write = source
        .write
        .as_deref()
        .ok_or(Error::ReadOnly)?
        .write(proposal);
    source.prepare().await?;
    #[cfg(feature = "watch")]
    report.pending(1);
    write.await
}

pub(crate) async fn persist_with<T: Record>(
    value: T,
    intent: Intent,
    choices: Choices,
) -> Result<T, Refused<T>> {
    // Keep the proposal even if the scope refuses to poll the write.
    #[cfg(feature = "watch")]
    let mut report = crate::outcomes::Report::start(crate::WriteUnit::Record);
    let work = write_checked(
        &value,
        intent,
        None,
        #[cfg(feature = "watch")]
        &mut report,
    );
    let result = if choices.is_empty() {
        work.await
    } else {
        choices.run(work).await.flatten()
    };
    #[cfg(feature = "watch")]
    report.record(&result);
    match result {
        Ok(()) => Ok(value),
        Err(reason) => Err(Refused {
            proposal: value,
            reason,
        }),
    }
}

impl<T: Record> Retention<T> {
    pub async fn retain(record: T) -> Result<T, Box<Refused<T>>> {
        persist(record, Intent::Archive).await.map_err(Box::new)
    }
    pub async fn release(record: T) -> Result<T, Box<Refused<T>>> {
        persist(record, Intent::Restore).await.map_err(Box::new)
    }
}

async fn transfer<T: Record>(
    value: &T,
    destination: crate::PartitionScope,
    #[cfg(feature = "watch")] report: &mut crate::outcomes::Report,
) -> Result<(), Error> {
    let policy = rules::<T>().map_err(Error::Access)?;
    let (source, remove) = prepare(current::<T>()?, value, Intent::Delete, &policy, None)?;
    let (target, create) = crate::with(destination, async {
        prepare(current::<T>()?, value, Intent::Create, &policy, None)
    })
    .await?;
    if remove.partition == create.partition && Arc::ptr_eq(&source, &target) {
        return Ok(());
    }
    if !remove.partition.different_path_only(&create.partition)
        || !source
            .database
            .as_ref()
            .zip(target.database.as_ref())
            .is_some_and(|(a, b)| Arc::ptr_eq(&a.store, &b.store))
    {
        return Err(Error::SplitTransaction);
    }
    let work = target.write.as_deref().ok_or(Error::ReadOnly)?.move_from(
        source.write.as_deref().ok_or(Error::ReadOnly)?,
        remove,
        create,
    )?;
    target.prepare().await?;
    #[cfg(feature = "watch")]
    report.pending(1);
    work.await
}
