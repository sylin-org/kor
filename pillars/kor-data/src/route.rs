//! Resolve a model's source once, before a provider prepares any work.
use crate::{
    Error, Manage,
    databases::host_default,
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
        Scope::current()?.carry(work).with(self).await
    }
}

/// A named database supplied by deployment or a scoped contributor.
/// With no choice the host resolves its ordinary model or provider default.
pub const DATABASE: kor::Setting<Option<Store>> =
    kor::Setting::parse("data.database.store", None, |name| {
        (!name.trim().is_empty()).then(|| Some(Store::new(name)))
    });

struct Installed;
pub(super) fn install(app: AppBuilder) -> AppBuilder {
    if app.values::<Installed>().next().is_some() {
        app
    } else {
        app.with(Installed).with(DATABASE.offer())
    }
}

/// Approved bindings for a model. Each entry represents one stable source.
/// Keep shared handles if the host needs to provision them after assembly.
#[must_use]
pub struct Stores<T: HasKey> {
    entries: Vec<(Store, Arc<Source<T>>)>,
    model: Option<Store>,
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
            repeated: false,
        }
    }

    pub fn at(
        mut self,
        name: Store,
        store: Arc<impl Read + crate::provider::Mapped<T> + Write>,
    ) -> Self {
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
    pub fn read_only(
        mut self,
        name: Store,
        source: Arc<impl Read + crate::provider::Mapped<T>>,
    ) -> Self {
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
        } else {
            None
        };
        Ok(Sources::Named {
            stores: self.clone(),
            fallback,
        })
    }

    #[track_caller]
    pub(super) fn install(self, builder: AppBuilder) -> AppBuilder
    where
        T: Entity,
    {
        let stores = Arc::new(self);
        install(builder)
            .manage::<T>()
            .with(assemble(
                move |parts: &[Contribution<'_, crate::Database>]| stores.check(parts),
            ))
            .context_from::<Sources<T>>()
    }
}

pub(super) enum Sources<T: HasKey> {
    Fixed(Arc<Source<T>>),
    Configured(crate::databases::Managed<T>),
    Named {
        stores: Arc<Stores<T>>,
        fallback: Option<Store>,
    },
}

impl<T: Entity> Sources<T> {
    pub(super) fn select(&self, partition: Partition) -> Result<crate::record::Selected<T>, Error> {
        let explicit = Scope::get::<Store>().ok();
        let mut supplier = None;
        let source = if let Self::Fixed(source) = self {
            if let Some(name) = explicit {
                return Err(Error::UnknownStore((*name).clone()));
            }
            source.clone()
        } else {
            let request = if let Some(name) = explicit {
                Some((*name).clone())
            } else {
                let setting = DATABASE.current().map_err(|_| Error::AmbiguousStore)?;
                if let kor::SettingSource::Contributor { id } = setting.source
                    && setting.value.is_some()
                {
                    supplier = Some(id);
                }
                setting.value.as_ref().clone()
            };
            match self {
                Self::Configured(model) => model.select(&partition, request)?,
                Self::Named { stores, fallback } => stores.source(
                    request
                        .as_ref()
                        .or(fallback.as_ref())
                        .ok_or(Error::AmbiguousStore)?,
                )?,
                Self::Fixed(_) => unreachable!(),
            }
        };
        Ok(crate::record::Selected {
            source,
            partition,
            supplier,
        })
    }
}

/// Can operations on this model choose a named binding? An independent
/// index that cannot distinguish stores must refuse those subjects.
pub fn uses_named_stores<T: HasKey>() -> bool {
    crate::databases::conventional::<T>().is_some()
        || Scope::get::<Sources<T>>().is_ok_and(|sources| !matches!(&*sources, Sources::Fixed(_)))
}
