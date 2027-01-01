#[cfg(feature = "guard")]
mod comparison;
#[cfg(feature = "guard")]
pub use comparison::Conflict;
mod lookup;
mod together;
pub use lookup::FindMany;
pub use together::{Edit, save_together};

use std::fmt;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use kor::Scope;
use linqr::exec::{After, KeyArg};
use linqr::ir::Scalar;
use linqr::query::{IntoFilter, Query};
use linqr::{BoxFuture, Fetch, FromRow, HasKey, LinqSource, Projected, Question};

use crate::provider::{Intent, Observation, Partition, Proposal, Read, Write};
use crate::{AccessError, Records, Retention, Route, Store, retention, route::Sources, rules};

/// Compatibility coordinate for a store opened with `with_legacy_tenants()`.
/// Fresh stores use only the required scope keys in their [`Partition`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tenant(pub i64);

impl Tenant {
    /// Resolve this tenant alone, using zero when the caller supplies none.
    /// It cannot stand in for an account required by a scope contributor.
    pub fn current() -> Result<Self, kor::ScopeError> {
        match Scope::get::<Self>() {
            Ok(tenant) => Ok(*tenant),
            Err(kor::ScopeError::Missing { .. }) => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }
}

pub(crate) struct Source<T: HasKey> {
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
    pub source: Arc<Source<T>>,
    pub partition: Partition,
    pub route: Route,
}

#[cfg(any(feature = "watch", feature = "guard"))]
impl<T: HasKey> Selected<T> {
    pub fn same_binding(&self, other: &Self) -> bool {
        self.partition == other.partition && Arc::ptr_eq(&self.source, &other.source)
    }
}

pub(super) fn current<T: HasKey>() -> Result<Selected<T>, Error> {
    let sources = Scope::get::<Sources<T>>().map_err(|_| Error::NoSource)?;
    let mut partition = crate::container::current::<T>()?;
    let (source, route) = sources.select(&mut partition)?;
    Ok(Selected {
        source,
        partition,
        route,
    })
}

/// Operations available on a managed model.
pub trait Record: HasKey + Send + Sync {
    /// Explain the choice in this scope without touching a provider.
    /// A later operation makes its own choice.
    fn route() -> Result<Route, Error> {
        current::<Self>().map(|selected| selected.route)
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
    fn find(
        key: impl KeyArg<Self::Key>,
    ) -> impl Future<Output = Result<Option<Tracked<Self>>, Error>> {
        Self::records().find(key)
    }

    /// Look up keys together, preserving input order, duplicates and gaps.
    fn find_many(keys: impl IntoIterator<Item = impl KeyArg<Self::Key>>) -> FindMany<Self> {
        FindMany::new(keys)
    }

    fn require(key: impl KeyArg<Self::Key>) -> impl Future<Output = Result<Tracked<Self>, Error>> {
        let lookup = Self::find(key);
        async move { lookup.await?.ok_or(Error::Unavailable) }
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

    /// Create once. A conflicting key leaves the proposed value with the caller.
    fn save(self) -> impl Future<Output = Result<Tracked<Self>, Refused<Self>>> + Send {
        detached(self, Intent::Create)
    }

    /// Explicitly replace a live row or create it if absent.
    fn upsert(self) -> impl Future<Output = Result<Tracked<Self>, Refused<Self>>> + Send {
        detached(self, Intent::Replace)
    }
}

impl<T: HasKey + Send + Sync> Record for T {}

/// An editable value and the full observation made by a single read.
pub struct Tracked<T: HasKey> {
    value: T,
    receipt: Receipt<T>,
}

// Keep record contents, stamps and routing details out of diagnostics.
impl<T: HasKey> fmt::Debug for Tracked<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tracked").finish_non_exhaustive()
    }
}

impl<T: HasKey> Deref for Tracked<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T: HasKey> DerefMut for Tracked<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.value
    }
}

pub(crate) struct Row<T: HasKey> {
    data: Observation,
    retained: bool,
    route: Route,
    partition: Partition,
    source: Arc<Source<T>>,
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
    pub(crate) fn tracked(self) -> Result<Tracked<T>, Error> {
        let revision = self.data.revision.filter(|n| *n > 0).ok_or(Error::Decode)?;
        let baseline = Baseline::capture::<T>(&self.data.values, self.retained, self.data.archived)
            .ok_or(Error::Decode)?;
        let value = decode(self.data.values)?;
        self.source.read.bind(&self.partition, &value)?;
        Ok(Tracked {
            value,
            receipt: Receipt {
                stamp: Stamp {
                    revision,
                    route: self.route,
                    baseline,
                },
                partition: self.partition,
                source: self.source,
            },
        })
    }

    pub(crate) fn plain<U: FromRow>(self) -> Result<U, Error> {
        if self.data.revision.is_some() {
            return Err(Error::Decode);
        }
        decode(self.data.values)
    }
}

pub(crate) fn fetch<T: Record, K: After<Projected>, R: 'static>(
    request: &Records<T>,
    question: Question<T, K>,
    fetch: Fetch,
    tracked: bool,
    decode: fn(Row<T>) -> Result<R, Error>,
) -> BoxFuture<'static, Result<Vec<R>, Error>> {
    // LinqR's Dispatch enters here on first poll, in the caller's scope.
    let Selected {
        source,
        partition,
        route,
    } = match rules::<T>()
        .map_err(Error::Access)
        .and_then(|_| current::<T>())
    {
        #[cfg(any(feature = "watch", feature = "guard"))]
        Ok(s) if Scope::get::<Arc<Selected<T>>>().is_ok_and(|pinned| !s.same_binding(&pinned)) => {
            return Box::pin(async { Err(Error::RouteChanged) });
        }
        Ok(s) => s,
        Err(e) => return Box::pin(async move { Err(e) }),
    };
    let rows = match retention::selection::<T>(request.rows) {
        Ok(rows) => rows,
        Err(e) => return Box::pin(async move { Err(e) }),
    };
    let visible = request.visible.as_ref();
    let scope = crate::provider::ReadScope {
        partition: &partition,
        visible,
        rows,
    };
    let pending = if request.keys.is_empty() {
        source.read.read(&scope, &question, fetch, tracked)
    } else {
        source.read.read_many(&scope, &question, &request.keys)
    };
    Box::pin(async move {
        source.prepare().await?;
        pending
            .await?
            .into_iter()
            .map(|data| {
                decode(Row {
                    data,
                    retained: rows.is_some(),
                    partition: partition.clone(),
                    source: source.clone(),
                    route: route.clone(),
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
    IncompleteCoverage,
    AtStore(Store, Box<Error>),
    AmbiguousContainer(&'static str),
    StoreDenied,
    SplitTransaction,
    ReadOnly,
    KeyChanged,
    RouteChanged,
    #[cfg(feature = "blob")]
    MissingDestination(&'static str),
    #[cfg(feature = "blob")]
    AmbiguousDestination,
    Unavailable,
    Conflict,
    Incompatible,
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
            Self::Scope(e) => e.fmt(f),
            Self::NoSource => f.write_str("Choose a source for this model before reading it."),
            Self::UnknownProvider(provider) => write!(f,"No direct database adapter supplies {provider:?}."),
            Self::UnknownStore(store) => write!(f, "Bind a store named {:?} for this model or choose a configured store.", store.name()),
            Self::AmbiguousContainer(model) => write!(f,"Give each container contribution for {model} a distinct name."),
            Self::AtStore(store, reason) => write!(f, "Checking store {:?} failed. {reason}", store.name()),
            Self::IncompleteCoverage => f.write_str("This operation cannot cover every location. Select an explicit placement or supply the missing mapping."),
            Self::AmbiguousStore => f.write_str("Use distinct nonempty store names and choose one default or placement for this model."),
            Self::StoreDenied => f.write_str("The application does not allow this store for the current scope."),
            Self::SplitTransaction => f.write_str("Save these edits together through one transaction owner."),
            Self::ReadOnly => f.write_str("This binding only supports reads."),
            Self::KeyChanged => f.write_str("An observed identity cannot change on save."),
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
            Self::Unavailable => f.write_str("No record is available for this key."),
            Self::Conflict => {
                f.write_str("The write conflicted. Read the current record before retrying.")
            }
            Self::Incompatible => {
                f.write_str("The model and store disagree. Check the mapping and installed rules.")
            }
            Self::DuplicateRetention(model) => write!(f, "Choose a single retention declaration for {model}."),
            Self::RetentionRequired => f.write_str("Enable retention for this model to change or inspect membership."),
            Self::UnsavedChanges => f.write_str(
                "Save or undo local edits before removing or restoring the record.",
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
            _ => None,
        }
    }
}

/// A refused write returns the caller's proposal, including any observation.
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
        self.reason.fmt(f)
    }
}
impl<T> std::error::Error for Refused<T> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.reason)
    }
}

struct Receipt<T: HasKey> {
    stamp: Stamp,
    partition: Partition,
    source: Arc<Source<T>>,
}

// Single and grouped writes publish the complete stamp only after commit.
#[derive(Clone)]
struct Stamp {
    route: Route,
    revision: i64,
    baseline: Baseline,
}

// Only models with retention need the other fields for membership-only
// changes. A plain receipt still keeps just the key, in the same allocation.
#[derive(Clone)]
enum Baseline {
    Key(Vec<Scalar>),
    Retained {
        values: Arc<[Scalar]>,
        archived: bool,
    },
}

fn key<T: HasKey>(values: &[Scalar]) -> Option<Vec<Scalar>> {
    T::KEY_FIELDS
        .iter()
        .map(|id| values.get(usize::from(id.0)).cloned())
        .collect()
}

impl Baseline {
    fn capture<T: HasKey>(values: &[Scalar], retained: bool, archived: bool) -> Option<Self> {
        if retained {
            Some(Self::Retained {
                values: values.into(),
                archived,
            })
        } else if archived {
            None
        } else {
            key::<T>(values).map(Self::Key)
        }
    }

    fn matches_key<T: HasKey>(&self, proposed: &[Scalar]) -> bool {
        T::KEY_FIELDS.iter().enumerate().all(|(position, field)| {
            let column = usize::from(field.0);
            let original = match self {
                Self::Key(key) => key.get(position),
                Self::Retained { values, .. } => values.get(column),
            };
            original.is_some() && original == proposed.get(column)
        })
    }

    fn archived(&self) -> bool {
        matches!(self, Self::Retained { archived: true, .. })
    }
}

#[test]
fn ordinary_observation_keeps_only_the_key() {
    #[derive(linqr::Queryable)]
    struct Item {
        description: String,
        id: i64,
    }
    let fields = [Scalar::Str("x".repeat(64 * 1024)), Scalar::I64(42)];
    let original = Baseline::capture::<Item>(&fields, false, false).unwrap();
    assert!(matches!(&original, Baseline::Key(key) if key == &[Scalar::I64(42)]));
    // Baseline replaces the previous key vector and membership bit.
    assert!(size_of::<Baseline>() <= size_of::<(Vec<Scalar>, bool)>());
    assert!(original.matches_key::<Item>(&[Scalar::Str(String::new()), Scalar::I64(42)]));
    assert!(!original.matches_key::<Item>(&[Scalar::Str(String::new()), Scalar::I64(43)]));
}

// Single and grouped edits must use identical routing, validation and key checks.
// Only the selected writer receives the checked proposal.
fn prepare<T: Record, R>(
    value: &T,
    observed: Option<&Receipt<T>>,
    intent: Intent,
    submit: impl FnOnce(&dyn Write<T>, Proposal<'_, T>) -> Result<R, Error>,
) -> Result<(Receipt<T>, R), Error> {
    use linqr::policy::Rejected;
    let policy = rules::<T>().map_err(Error::Access)?;
    let Selected {
        source,
        partition,
        route,
    } = current::<T>()?;
    if let Some(old) = observed
        && (old.partition != partition || !Arc::ptr_eq(&old.source, &source))
    {
        return Err(Error::RouteChanged);
    }
    if observed
        .is_some_and(|old| old.stamp.baseline.archived() != matches!(intent, Intent::Restore(_)))
    {
        return Err(Error::Conflict);
    }
    let (intent, retained) = retention::write::<T>(intent)?;
    let writer = source.write.as_ref().ok_or(Error::ReadOnly)?;
    let values = value.try_leaf_scalars().map_err(|_| Error::InvalidValue)?;
    if let Some(old) = observed
        && !old.stamp.baseline.matches_key::<T>(&values)
    {
        return Err(Error::KeyChanged);
    }
    policy.validate(value).map_err(|reject| match reject {
        Rejected::Violations { violations, .. } => {
            Error::Rejected(violations.into_iter().map(|v| v.code).collect())
        }
        Rejected::Evaluation { .. } => Error::InvalidValue,
    })?;
    let baseline = if matches!(intent, Intent::Archive(_) | Intent::Restore(_)) {
        let Some(Baseline::Retained { values: prior, .. }) =
            observed.map(|old| &old.stamp.baseline)
        else {
            return Err(Error::Incompatible);
        };
        if prior.as_ref() != values {
            return Err(Error::UnsavedChanges);
        }
        Baseline::Retained {
            values: prior.clone(),
            archived: matches!(intent, Intent::Archive(_)),
        }
    } else {
        Baseline::capture::<T>(&values, retained, false).ok_or(Error::InvalidValue)?
    };
    let work = submit(
        writer.as_ref(),
        Proposal {
            retained,
            record: value,
            partition: partition.clone(),
            values,
            intent,
            policy: &policy,
        },
    )?;
    Ok((
        Receipt {
            stamp: Stamp {
                revision: observed.map_or(0, |old| old.stamp.revision),
                route,
                baseline,
            },
            partition,
            source,
        },
        work,
    ))
}

async fn commit<T: Record>(
    value: &T,
    observed: Option<&Receipt<T>>,
    intent: Intent,
) -> Result<Receipt<T>, Error> {
    let (mut receipt, work) = prepare(value, observed, intent, |writer, proposal| {
        Ok(writer.write(proposal))
    })?;
    // A tracked operation already owns its binding. Losing that storage
    // cannot turn an edit or a deletion into a request to create it.
    if observed.is_none() {
        receipt.source.prepare().await?;
    }
    let revision = work.await?;
    if revision <= receipt.stamp.revision {
        return Err(Error::UnknownCommit);
    }
    receipt.stamp.revision = revision;
    Ok(receipt)
}

async fn detached<T: Record>(value: T, intent: Intent) -> Result<Tracked<T>, Refused<T>> {
    match commit(&value, None, intent).await {
        Ok(receipt) => Ok(Tracked { value, receipt }),
        Err(reason) => Err(Refused {
            proposal: value,
            reason,
        }),
    }
}

impl<T: Record> Retention<T> {
    /// Membership at the last successful observation or transition.
    pub fn is_retained(record: &Tracked<T>) -> bool {
        record.receipt.stamp.baseline.archived()
    }

    /// Keep the current observation under its key without saving any edits.
    pub async fn retain(record: Tracked<T>) -> Result<Tracked<T>, Box<Refused<Tracked<T>>>> {
        record.transition(Intent::Archive).await
    }

    /// Return the observation to live membership under the current rules.
    pub async fn release(record: Tracked<T>) -> Result<Tracked<T>, Box<Refused<Tracked<T>>>> {
        record.transition(Intent::Restore).await
    }
}

impl<T: Record> Tracked<T> {
    async fn transition(mut self, change: fn(i64) -> Intent) -> Result<Self, Box<Refused<Self>>> {
        let intent = change(self.receipt.stamp.revision);
        match commit(&self.value, Some(&self.receipt), intent).await {
            Ok(receipt) => {
                self.receipt = receipt;
                Ok(self)
            }
            Err(reason) => Err(Box::new(Refused {
                proposal: self,
                reason,
            })),
        }
    }

    /// The actual route of the last successful read or save.
    pub fn route(&self) -> Route {
        self.receipt.stamp.route.clone()
    }

    #[cfg(feature = "watch")]
    pub(super) fn into_value(self) -> T {
        self.value
    }

    /// Remove this observation. A retention contributor keeps the record
    /// under its key. Otherwise the store must support permanent deletion
    /// without reusing this lifetime's revisions. A refusal returns the handle.
    pub async fn delete(self) -> Result<(), Box<Refused<Self>>> {
        self.transition(Intent::Delete).await.map(drop)
    }

    /// Keep the proposal on error. Advance this observation only after commit.
    pub async fn save(&mut self) -> Result<(), Error> {
        self.receipt = commit(
            &self.value,
            Some(&self.receipt),
            Intent::Edit(self.receipt.stamp.revision),
        )
        .await?;
        Ok(())
    }
}
