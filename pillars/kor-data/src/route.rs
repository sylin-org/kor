//! Resolve a model's source once, before a provider prepares any work.
use crate::{
    Error, Manage,
    databases::{Allocation, allocation, host_default},
    provider::{Partition, Read, Write},
    record::Source,
};
use kor::{AppBuilder, Contribution, Entity, Scope, assemble};
use linqr::HasKey;
use std::borrow::Cow;
use std::sync::Arc;

/// A name for a record store. Supply one on a request with
/// `app.scope(work).with(store)` to choose explicitly for that work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Store(Cow<'static, str>);

impl Store {
    pub const fn named(name: &'static str) -> Self {
        Self(Cow::Borrowed(name))
    }
    pub fn new(name: impl Into<String>) -> Self {
        Self(Cow::Owned(name.into()))
    }
    pub fn name(&self) -> &str {
        &self.0
    }

    /// Choose this store for nested work in the current host. The outer
    /// choice returns when the work ends, including on cancellation.
    pub async fn scope<F: IntoFuture>(self, work: F) -> Result<F::Output, kor::ScopeError> {
        Scope::current()?.carry(work.into_future()).with(self).await
    }
}

/// Application placement for the current partition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Placement {
    Default,
    Prefer(Store),
    Require(Store),
    Deny,
}

pub(crate) type Choose = dyn Fn(&Partition) -> Placement + Send + Sync;

/// Approved bindings for a model. Each entry represents one stable source.
/// Keep shared handles if the host needs to provision them after assembly.
#[must_use]
pub struct Stores<T: HasKey> {
    entries: Vec<(Store, Arc<Source<T>>)>,
    model: Option<Store>,
    place: Option<Box<Choose>>,
    repeated: bool,
}

impl<T: HasKey> Default for Stores<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: HasKey> Stores<T> {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            model: None,
            place: None,
            repeated: false,
        }
    }

    pub fn at(mut self, name: Store, store: Arc<impl Read<T> + Write<T>>) -> Self {
        self.entries.push((
            name,
            Arc::new(Source {
                database: None,
                create: None,
                read: store.clone(),
                write: Some(store),
            }),
        ));
        self
    }

    /// A save routed here returns [`Error::ReadOnly`] without trying another store.
    pub fn read_only(mut self, name: Store, source: Arc<impl Read<T>>) -> Self {
        self.entries.push((
            name,
            Arc::new(Source {
                database: None,
                create: None,
                read: source,
                write: None,
            }),
        ));
        self
    }

    /// Choose the model default ahead of the host default.
    pub fn prefer(mut self, store: Store) -> Self {
        self.repeated |= self.model.replace(store).is_some();
        self
    }

    /// Decide from the scope keys already resolved for the operation, without I/O.
    pub fn place(
        mut self,
        choose: impl Fn(&Partition) -> Placement + Send + Sync + 'static,
    ) -> Self {
        self.repeated |= self.place.replace(Box::new(choose)).is_some();
        self
    }

    fn source(&self, name: &Store) -> Result<Arc<Source<T>>, Error> {
        self.entries
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, source)| source.clone())
            .ok_or_else(|| Error::UnknownStore(name.clone()))
    }

    fn check(
        self: &Arc<Self>,
        parts: &[Contribution<'_, crate::Database>],
    ) -> Result<Sources<T>, Error> {
        let default = host_default(parts)?;
        let allocation = allocation(parts)?;
        if self.repeated {
            return Err(Error::AmbiguousStore);
        }
        for (index, (name, _)) in self.entries.iter().enumerate() {
            if name.0.is_empty() || self.entries[..index].iter().any(|(other, _)| other == name) {
                return Err(Error::AmbiguousStore);
            }
        }
        let first = self.entries.first().ok_or(Error::NoSource)?;
        let fallback = if let Some(name) = self.model.clone().or(default) {
            self.source(&name)?;
            Some(name)
        } else if self.entries.len() == 1 {
            Some(first.0.clone())
        } else if self.place.is_some() || allocation.is_some() {
            None
        } else {
            return Err(Error::AmbiguousStore);
        };
        Ok(Sources::Named {
            stores: self.clone(),
            fallback,
            allocation,
        })
    }

    #[track_caller]
    pub(super) fn install(self, builder: AppBuilder) -> AppBuilder
    where
        T: Entity,
    {
        let stores = Arc::new(self);
        builder
            .manage::<T>()
            .with(assemble(
                move |parts: &[Contribution<'_, crate::Database>]| stores.check(parts),
            ))
            .context_from::<Sources<T>>()
    }
}

pub(super) enum Sources<T: HasKey> {
    Fixed(Arc<Source<T>>),
    Configured(crate::databases::Model<T>),
    Named {
        stores: Arc<Stores<T>>,
        fallback: Option<Store>,
        allocation: Option<Allocation>,
    },
}

impl<T: HasKey> Sources<T> {
    pub(super) fn select(&self, partition: &mut Partition) -> Result<Arc<Source<T>>, Error> {
        let request = Scope::get::<Store>().as_deref().ok().cloned();
        match self {
            Self::Configured(model) => model.select(partition, request),
            Self::Named {
                stores,
                fallback,
                allocation,
            } => {
                let request = requested(allocation.as_ref(), request)?;
                let name = decide(stores.place.as_deref(), partition, request)?
                    .or_else(|| fallback.clone())
                    .ok_or(Error::AmbiguousStore)?;
                stores.source(&name)
            }
            Self::Fixed(source) => {
                if let Some(name) = request {
                    return Err(Error::UnknownStore(name));
                }
                Ok(source.clone())
            }
        }
    }
}

pub(super) fn requested(
    allocation: Option<&Allocation>,
    request: Option<Store>,
) -> Result<Option<Store>, Error> {
    let Some(read) = allocation else {
        return Ok(request);
    };
    let required = read()?;
    if request.is_some_and(|name| name != required) {
        return Err(Error::StoreDenied);
    }
    Ok(Some(required))
}

pub(crate) fn decide(
    choose: Option<&Choose>,
    partition: &Partition,
    requested: Option<Store>,
) -> Result<Option<Store>, Error> {
    let placement = choose.map_or(Placement::Default, |choose| choose(partition));
    Ok(Some(match (placement, requested) {
        (Placement::Deny, _) => return Err(Error::StoreDenied),
        (Placement::Require(store), Some(other)) if store != other => {
            return Err(Error::StoreDenied);
        }
        (Placement::Require(store), _) => store,
        (_, Some(store)) => store,
        (Placement::Prefer(store), None) => store,
        (Placement::Default, None) => return Ok(None),
    }))
}

/// Can operations on this model choose a named binding? An independent
/// index that cannot distinguish stores must refuse those subjects.
pub fn uses_named_stores<T: HasKey>() -> bool {
    Scope::get::<Sources<T>>().is_ok_and(|sources| !matches!(&*sources, Sources::Fixed(_)))
}
