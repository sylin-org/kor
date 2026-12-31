//! Resolve a model's source once, before a provider prepares any work.
use crate::{
    Error, Manage, Writer,
    provider::{Partition, Read, Write},
    record::Source,
};
use kor::{AppBuilder, Contribution, Entity, Scope, assemble};
use linqr::HasKey;
use std::sync::{Arc, OnceLock};

/// A name for a record store. Supply one on a request with
/// `app.scope(work).with(store)` to choose explicitly for that work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Store(&'static str);

impl Store {
    pub const fn named(name: &'static str) -> Self {
        Self(name)
    }
    pub const fn name(self) -> &'static str {
        self.0
    }

    /// Choose this store for nested work in the current host. The outer
    /// choice returns when the work ends, including on cancellation.
    pub async fn scope<F: Future>(self, work: F) -> Result<F::Output, kor::ScopeError> {
        Scope::current()?.carry(work).with(self).await
    }
}

/// Application placement for the current partition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Default,
    Prefer(Store),
    Require(Store),
    Deny,
}

/// The winning choice, without membership or connection data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Fixed,
    Only(Store),
    Host(Store),
    Model(Store),
    Preferred(Store),
    Required(Store),
    Explicit(Store),
}

impl Route {
    pub fn store(self) -> Option<Store> {
        match self {
            Self::Fixed => None,
            Self::Only(s)
            | Self::Host(s)
            | Self::Model(s)
            | Self::Preferred(s)
            | Self::Required(s)
            | Self::Explicit(s) => Some(s),
        }
    }
}

type Choose = dyn Fn(&Partition) -> Placement + Send + Sync;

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
                read: store.clone(),
                write: Some(store),
            }),
        ));
        self
    }

    /// A set with a read-only option cannot promise an unconditional writer.
    pub fn read_only(mut self, name: Store, source: Arc<impl Read<T>>) -> Self {
        self.entries.push((
            name,
            Arc::new(Source {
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

    fn source(&self, name: Store) -> Result<Arc<Source<T>>, Error> {
        self.entries
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, source)| source.clone())
            .ok_or(Error::UnknownStore(name))
    }

    fn check(&self, defaults: &[Contribution<'_, HostDefault>]) -> Result<Option<Route>, Error> {
        if self.repeated || defaults.len() > 1 {
            return Err(Error::AmbiguousStore);
        }
        for (index, (name, _)) in self.entries.iter().enumerate() {
            if name.0.is_empty() || self.entries[..index].iter().any(|(other, _)| other == name) {
                return Err(Error::AmbiguousStore);
            }
        }
        let first = self.entries.first().ok_or(Error::NoSource)?;
        if let Some(name) = self.model {
            self.source(name)?;
            Ok(Some(Route::Model(name)))
        } else if let Some(choice) = defaults.first() {
            let name = choice.value.0;
            self.source(name)?;
            Ok(Some(Route::Host(name)))
        } else if self.entries.len() == 1 {
            Ok(Some(Route::Only(first.0)))
        } else if self.place.is_some() {
            Ok(None)
        } else {
            Err(Error::AmbiguousStore)
        }
    }

    #[track_caller]
    pub(super) fn install(self, builder: AppBuilder) -> AppBuilder
    where
        T: Entity,
    {
        let mut builder = builder.manage::<T>();
        if !self.entries.is_empty()
            && self
                .entries
                .iter()
                .all(|(_, source)| source.write.is_some())
        {
            builder = builder.with(Writer::<T>::new());
        }
        let stores = Arc::new(self);
        let slot = Arc::new(OnceLock::new());
        builder
            .context(Sources::<T>::Named(slot.clone()))
            .with(assemble(
                move |defaults: &[Contribution<'_, HostDefault>]| {
                    let bindings = Arc::new(Bindings {
                        fallback: stores.check(defaults)?,
                        stores: stores.clone(),
                    });
                    assert!(
                        slot.set(bindings.clone()).is_ok(),
                        "one assembly per store set"
                    );
                    Ok::<_, Error>(bindings)
                },
            ))
    }
}

pub(super) struct HostDefault(pub Store);

pub(super) struct Bindings<T: HasKey> {
    stores: Arc<Stores<T>>,
    fallback: Option<Route>,
}

pub(super) enum Sources<T: HasKey> {
    Fixed(Arc<Source<T>>),
    Named(Arc<OnceLock<Arc<Bindings<T>>>>),
}

impl<T: HasKey> Sources<T> {
    pub(super) fn select(&self, partition: &Partition) -> Result<(Arc<Source<T>>, Route), Error> {
        let requested = Scope::get::<Store>().ok().map(|s| *s);
        let bindings = match self {
            Self::Named(slot) => slot.get().ok_or(Error::NoSource)?,
            Self::Fixed(source) => {
                if let Some(name) = requested {
                    return Err(Error::UnknownStore(name));
                }
                return Ok((source.clone(), Route::Fixed));
            }
        };
        let stores = &bindings.stores;
        let placement = stores
            .place
            .as_ref()
            .map_or(Placement::Default, |choose| choose(partition));
        let route = match (placement, requested) {
            (Placement::Deny, _) => return Err(Error::StoreDenied),
            (Placement::Require(store), Some(other)) if store != other => {
                return Err(Error::StoreDenied);
            }
            (Placement::Require(store), _) => Route::Required(store),
            (_, Some(store)) => Route::Explicit(store),
            (Placement::Prefer(store), None) => Route::Preferred(store),
            (Placement::Default, None) => bindings.fallback.ok_or(Error::AmbiguousStore)?,
        };
        let name = route.store().ok_or(Error::NoSource)?;
        Ok((stores.source(name)?, route))
    }
}

/// Can operations on this model choose a named binding? An independent
/// index that cannot distinguish stores must refuse those subjects.
pub fn uses_named_stores<T: HasKey>() -> bool {
    Scope::get::<Sources<T>>().is_ok_and(|sources| matches!(&*sources, Sources::Named(_)))
}
