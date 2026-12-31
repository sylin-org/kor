mod lookup;
pub use lookup::FindMany;

use std::fmt;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use kor::Scope;
use linqr::exec::{After, KeyArg};
use linqr::ir::Scalar;
use linqr::query::{IntoFilter, Query};
use linqr::{BoxFuture, Fetch, FromRow, HasKey, LinqSource, Projected, Question};

use crate::provider::{Intent, Observation, Partition, Proposal, Read, Write};
use crate::{AccessError, Records, rules};

/// The built-in tenant coordinate. An operation can also require
/// contributed keys as part of its full [`Partition`].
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
    pub read: Arc<dyn Read<T>>,
    pub write: Option<Arc<dyn Write<T>>>,
}

pub(super) fn current<T: HasKey>() -> Result<(Arc<Source<T>>, Partition), Error> {
    let source = Scope::get::<Source<T>>().map_err(|_| Error::NoSource)?;
    let keys = crate::scope_keys::<T>()
        .and_then(|keys| keys.current())
        .map_err(Error::Scope)?;
    let tenant = Tenant::current().map_err(Error::Scope)?;
    Ok((
        source,
        Partition {
            tenant,
            keys: keys.into(),
        },
    ))
}

/// Operations available on a managed model.
pub trait Record: HasKey + Send + Sync {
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
        let key = T::KEY_FIELDS
            .iter()
            .map(|id| {
                self.data
                    .values
                    .get(usize::from(id.0))
                    .cloned()
                    .ok_or(Error::Decode)
            })
            .collect::<Result<_, _>>()?;
        let value = decode(self.data.values)?;
        self.source.read.bind(&self.partition, &value)?;
        Ok(Tracked {
            value,
            receipt: Receipt {
                revision,
                partition: self.partition,
                source: self.source,
                key,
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
    let (source, partition) = match rules::<T>()
        .map_err(Error::Access)
        .and_then(|_| current::<T>())
    {
        Ok(s) => s,
        Err(e) => return Box::pin(async move { Err(e) }),
    };
    let visible = request.visible.as_ref();
    let pending = if request.keys.is_empty() {
        source
            .read
            .read(&partition, visible, &question, fetch, tracked)
    } else {
        source
            .read
            .read_many(&partition, visible, &question, &request.keys)
    };
    Box::pin(async move {
        pending
            .await?
            .into_iter()
            .map(|data| {
                decode(Row {
                    data,
                    partition: partition.clone(),
                    source: source.clone(),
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
            Self::ReadOnly => f.write_str("This binding only supports reads."),
            Self::KeyChanged => f.write_str("An observed identity cannot change on save."),
            Self::RouteChanged => {
                f.write_str("Edit the record in the same store and partition that supplied it.")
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
            Self::Provider(e) => Some(e.as_ref()),
            _ => None,
        }
    }
}

/// A detached write always returns the caller's proposal on failure.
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
    revision: i64,
    partition: Partition,
    source: Arc<Source<T>>,
    key: Vec<Scalar>,
}

async fn commit<T: Record>(
    value: &T,
    observed: Option<&Receipt<T>>,
    intent: Intent,
) -> Result<Receipt<T>, Error> {
    use linqr::policy::Rejected;
    let policy = rules::<T>().map_err(Error::Access)?;
    let (source, partition) = current::<T>()?;
    if let Some(old) = observed
        && (old.partition != partition || !Arc::ptr_eq(&old.source, &source))
    {
        return Err(Error::RouteChanged);
    }
    let writer = source.write.as_ref().ok_or(Error::ReadOnly)?;
    let values = value.try_leaf_scalars().map_err(|_| Error::InvalidValue)?;
    let key = T::KEY_FIELDS
        .iter()
        .map(|id| {
            values
                .get(usize::from(id.0))
                .cloned()
                .ok_or(Error::InvalidValue)
        })
        .collect::<Result<Vec<_>, _>>()?;
    if let Some(old) = observed
        && old.key != key
    {
        return Err(Error::KeyChanged);
    }
    policy.validate(value).map_err(|reject| match reject {
        Rejected::Violations { violations, .. } => {
            Error::Rejected(violations.into_iter().map(|v| v.code).collect())
        }
        Rejected::Evaluation { .. } => Error::InvalidValue,
    })?;
    let revision = writer
        .write(Proposal {
            record: value,
            partition: partition.clone(),
            values,
            intent,
            policy: &policy,
        })
        .await?;
    if revision <= 0 || observed.is_some_and(|old| revision <= old.revision) {
        return Err(Error::UnknownCommit);
    }
    Ok(Receipt {
        revision,
        partition,
        source,
        key,
    })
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

impl<T: Record> Tracked<T> {
    #[cfg(feature = "watch")]
    pub(super) fn into_value(self) -> T {
        self.value
    }

    /// Keep the proposal on error. Advance this observation only after commit.
    pub async fn save(&mut self) -> Result<(), Error> {
        self.receipt = commit(
            &self.value,
            Some(&self.receipt),
            Intent::Edit(self.receipt.revision),
        )
        .await?;
        Ok(())
    }
}
