//! Adapters describe kinds of databases. An owner supplies their locations.
use crate::provider::{Partition, Read, Write};
use crate::record::Source;
use crate::route::{Choose, Sources, decide};
use crate::{Error, Manage, Placement, Route, Store, Writer};
use kor::{AppBuilder, Contribution, Entity, Module, assemble};
use linqr::HasKey;
use std::any::{Any, TypeId};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

/// The family's conventional binding. Construction and binding are passive.
pub trait DatabaseProvider: Send + Sync + 'static {
    type Binding<T: Entity>: Read<T> + Write<T>;
    fn bind<T: Entity>(&self) -> Result<Self::Binding<T>, Error>;
    fn provision<T: Entity>(
        binding: &Self::Binding<T>,
    ) -> impl Future<Output = Result<(), Error>> + Send;
}

/// Provider-specific connection data. Keep it out of diagnostics and route receipts.
pub struct Settings {
    address: String,
    database: Option<String>,
}

impl Settings {
    pub fn address(&self) -> &str {
        &self.address
    }
    pub fn database(&self) -> Option<&str> {
        self.database.as_deref()
    }
}

/// A direct contributor. Higher priority wins. Ties go to the smaller provider ID.
pub struct Adapter<D> {
    id: &'static str,
    priority: i32,
    configure: fn(&Settings) -> Result<D, Error>,
}

impl<D: DatabaseProvider> Adapter<D> {
    pub fn new(
        id: &'static str,
        priority: i32,
        configure: fn(&Settings) -> Result<D, Error>,
    ) -> Self {
        Self {
            id,
            priority,
            configure,
        }
    }
}

type Handle = dyn Any + Send + Sync;
type Configure = dyn Fn(&Settings) -> Result<Box<Handle>, Error> + Send + Sync;

struct Provider {
    id: &'static str,
    priority: i32,
    configure: Box<Configure>,
}

impl<D: DatabaseProvider> From<Adapter<D>> for Module {
    fn from(adapter: Adapter<D>) -> Self {
        let configure = adapter.configure;
        Module::new().with(Database(Input::Provider(Arc::new(Provider {
            id: adapter.id,
            priority: adapter.priority,
            configure: Box::new(move |settings| Ok(Box::new(configure(settings)?))),
        }))))
    }
}

struct Location {
    provider: String,
    name: Store,
    settings: Settings,
    create: bool,
}

enum Input {
    Provider(Arc<Provider>),
    Location(Location),
    Default(Store),
    Model {
        slot: Arc<OnceLock<Databases>>,
        preference: Option<Store>,
        adapters: Vec<&'static str>,
    },
}

/// One configured instance. Name it when using several instances of a kind.
#[must_use]
pub struct Database(Input);

impl Database {
    pub fn new(provider: impl Into<String>, address: impl Into<String>) -> Self {
        let provider = provider.into();
        Self(Input::Location(Location {
            name: Store::new(&provider),
            provider,
            settings: Settings {
                address: address.into(),
                database: None,
            },
            create: false,
        }))
    }

    pub fn named(mut self, name: Store) -> Self {
        if let Input::Location(location) = &mut self.0 {
            location.name = name;
        }
        self
    }

    /// The database within a server, for providers that take it separately.
    pub fn database(mut self, name: impl Into<String>) -> Self {
        if let Input::Location(location) = &mut self.0 {
            location.settings.database = Some(name.into());
        }
        self
    }

    /// Authorize creation of missing managed storage at first use.
    pub fn create_if_missing(mut self) -> Self {
        if let Input::Location(location) = &mut self.0 {
            location.create = true;
        }
        self
    }

    pub(super) fn host(name: Store) -> Self {
        Self(Input::Default(name))
    }
}

pub(super) fn host_default(parts: &[Contribution<'_, Database>]) -> Result<Option<Store>, Error> {
    let mut defaults = parts.iter().filter_map(|part| match &part.value.0 {
        Input::Default(name) => Some(name.clone()),
        _ => None,
    });
    let first = defaults.next();
    if defaults.next().is_some() {
        return Err(Error::AmbiguousStore);
    }
    Ok(first)
}

/// The conventional Data contributor. All models share this installation.
pub fn module() -> Module {
    Module::new().package(kor::package!()).with(assemble(
        |parts: &[Contribution<'_, Database>]| {
            let mut providers = BTreeMap::new();
            for part in parts {
                if let Input::Provider(p) = &part.value.0
                    && (p.id.trim().is_empty() || providers.insert(p.id, p.clone()).is_some())
                {
                    return Err(Error::AmbiguousStore);
                }
            }
            let db = Databases {
                providers,
                inventory: Arc::default(),
            };
            for part in parts {
                if let Input::Location(location) = &part.value.0 {
                    db.configure(location)?;
                }
            }
            for part in parts {
                if let Input::Model {
                    slot,
                    preference,
                    adapters,
                } = &part.value.0
                {
                    if adapters.is_empty() || !db.providers.keys().eq(adapters.iter()) {
                        return Err(Error::NoSource);
                    }
                    if let Some(name) = preference {
                        db.inventory.read().unwrap().get(name)?;
                    }
                    slot.set(db.clone()).map_err(|_| Error::AmbiguousStore)?;
                }
            }
            if !db.providers.is_empty()
                && let Some(name) = host_default(parts)?
            {
                db.set_default(name)?;
            }
            Ok(db)
        },
    ))
}

struct Instance {
    provider: &'static str,
    priority: i32,
    handle: Box<Handle>,
    create: bool,
    // Keep one live binding per resource and model for reads and edits.
    sources: Mutex<HashMap<TypeId, Arc<Handle>>>,
}

#[derive(Default)]
struct Inventory {
    active: Vec<(Store, Arc<Instance>)>,
    retired: Vec<Store>,
    default: Option<Store>,
}

impl Inventory {
    fn get(&self, name: &Store) -> Result<Arc<Instance>, Error> {
        self.active
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, db)| db.clone())
            .ok_or_else(|| Error::UnknownStore(name.clone()))
    }

    fn fallback(&self, preferred: Option<&Store>) -> Result<Route, Error> {
        if let Some(model) = preferred {
            return Ok(Route::Model(model.clone()));
        }
        if let Some(host) = &self.default {
            return Ok(Route::Host(host.clone()));
        }
        match self.active.as_slice() {
            [] => Err(Error::NoSource),
            [(name, _)] => Ok(Route::Only(name.clone())),
            entries => {
                let (name, winner) = entries
                    .iter()
                    .min_by_key(|(_, p)| (std::cmp::Reverse(p.priority), p.provider))
                    .unwrap();
                if entries
                    .iter()
                    .any(|(other, p)| other != name && p.provider == winner.provider)
                {
                    return Err(Error::AmbiguousStore);
                }
                Ok(Route::Elected(name.clone()))
            }
        }
    }
}

/// Owner operations. Ask for `&Databases` through `app.run`.
#[derive(Clone)]
pub struct Databases {
    providers: BTreeMap<&'static str, Arc<Provider>>,
    inventory: Arc<RwLock<Inventory>>,
}

impl Databases {
    pub fn providers(&self) -> Vec<&'static str> {
        self.providers.keys().copied().collect()
    }
    pub fn stores(&self) -> Vec<Store> {
        self.inventory
            .read()
            .unwrap()
            .active
            .iter()
            .map(|(key, _)| key.clone())
            .collect()
    }

    pub fn add(&self, database: Database) -> Result<(), Error> {
        let Input::Location(location) = database.0 else {
            return Err(Error::InvalidValue);
        };
        self.configure(&location)
    }

    fn configure(&self, location: &Location) -> Result<(), Error> {
        let provider = self
            .providers
            .get(location.provider.as_str())
            .ok_or_else(|| Error::UnknownProvider(location.provider.clone()))?;
        if location.name.name().trim().is_empty() {
            return Err(Error::AmbiguousStore);
        }
        let instance = Instance {
            provider: provider.id,
            priority: provider.priority,
            handle: (provider.configure)(&location.settings)?,
            create: location.create,
            sources: Mutex::default(),
        };
        let mut locations = self.inventory.write().unwrap();
        if locations.retired.contains(&location.name)
            || locations
                .active
                .iter()
                .any(|(key, _)| key == &location.name)
        {
            return Err(Error::AmbiguousStore);
        }
        locations
            .active
            .push((location.name.clone(), Arc::new(instance)));
        Ok(())
    }

    pub fn set_default(&self, name: Store) -> Result<(), Error> {
        let mut locations = self.inventory.write().unwrap();
        locations.get(&name)?;
        locations.default = Some(name);
        Ok(())
    }

    /// New work can no longer select this name. In-flight uses retain their
    /// original binding. A retired default remains unavailable until replaced.
    pub fn retire(&self, name: Store) -> Result<(), Error> {
        let mut locations = self.inventory.write().unwrap();
        let index = locations
            .active
            .iter()
            .position(|(key, _)| key == &name)
            .ok_or_else(|| Error::UnknownStore(name.clone()))?;
        let retired = locations.active.remove(index);
        locations.retired.push(name);
        drop(locations);
        drop(retired);
        Ok(())
    }
}

/// Teach a model how to use a direct contributor before its type is erased.
pub trait Offer<T: Entity> {
    fn offer(&self, model: &mut Model<T>);
}

impl<T: Entity> Offer<T> for Module {
    fn offer(&self, _: &mut Model<T>) {}
}

impl<T: Entity, D: DatabaseProvider> Offer<T> for Adapter<D> {
    fn offer(&self, model: &mut Model<T>) {
        model.bind.insert(self.id, bind::<T, D>);
    }
}

type Bind<T> = fn(&Instance) -> Result<Arc<Source<T>>, Error>;
fn bind<T: Entity, D: DatabaseProvider>(db: &Instance) -> Result<Arc<Source<T>>, Error> {
    let driver = db.handle.downcast_ref::<D>().ok_or(Error::Incompatible)?;
    let binding = Arc::new(driver.bind::<T>()?);
    let mut source = Source {
        read: binding.clone(),
        write: Some(binding.clone()),
        create: None,
    };
    if db.create {
        source.create = Some(Provision {
            ready: OnceLock::new(),
            first: kor::Shared::new(move || {
                let binding = binding.clone();
                async move { D::provision::<T>(&binding).await }
            }),
        });
    }
    Ok(Arc::new(source))
}

// Share concurrent first uses and hold success for this binding only.
// A failed or cancelled first attempt leaves the next request free to retry.
pub(crate) struct Provision {
    first: kor::Shared<(), Error>,
    ready: OnceLock<kor::Lease<(), Error>>,
}

impl Provision {
    pub(crate) async fn ensure(&self) -> Result<(), Error> {
        if self.ready.get().is_none() {
            let lease = self
                .first
                .lease()
                .await
                .map_err(|err| Error::Provider(Box::new(err)))?;
            let _ = self.ready.set(lease);
        }
        Ok(())
    }
}

/// Choose the conventional databases for a model.
#[must_use]
pub struct Model<T: HasKey> {
    databases: Arc<OnceLock<Databases>>,
    bind: BTreeMap<&'static str, Bind<T>>,
    preferred: Option<Store>,
    place: Option<Box<Choose>>,
}

pub fn manage<T: Entity>() -> Model<T> {
    Model {
        databases: Arc::default(),
        bind: BTreeMap::new(),
        preferred: None,
        place: None,
    }
}

impl<T: Entity> Model<T> {
    pub fn prefer(mut self, name: Store) -> Self {
        self.preferred = Some(name);
        self
    }
    pub fn place(
        mut self,
        choose: impl Fn(&Partition) -> Placement + Send + Sync + 'static,
    ) -> Self {
        self.place = Some(Box::new(choose));
        self
    }
    pub fn accept(&mut self, contributor: &impl Offer<T>) {
        contributor.offer(self)
    }
    pub fn install(self, app: AppBuilder) -> AppBuilder {
        app.manage::<T>()
            .with(Database(Input::Model {
                slot: self.databases.clone(),
                preference: self.preferred.clone(),
                adapters: self.bind.keys().copied().collect(),
            }))
            .require::<Databases>()
            .context(Sources::Configured(self))
            .with(Writer::<T>::new())
    }
}

impl<T: HasKey> Model<T> {
    pub(super) fn select(
        &self,
        partition: &Partition,
        request: Option<Store>,
    ) -> Result<(Arc<Source<T>>, Route), Error> {
        let db = self.databases.get().ok_or(Error::NoSource)?;
        let chosen = decide(self.place.as_deref(), partition, request)?;
        let (route, instance) = {
            let inventory = db.inventory.read().unwrap();
            let route = chosen.map_or_else(|| inventory.fallback(self.preferred.as_ref()), Ok)?;
            let instance = inventory.get(&route.store().ok_or(Error::NoSource)?)?;
            (route, instance)
        };
        let key = TypeId::of::<T>();
        let mut sources = instance.sources.lock().unwrap();
        let source = match sources.get(&key) {
            Some(existing) => existing
                .clone()
                .downcast::<Source<T>>()
                .map_err(|_| Error::Incompatible)?,
            None => {
                let bind = self
                    .bind
                    .get(instance.provider)
                    .ok_or(Error::Incompatible)?;
                let source = bind(&instance)?;
                sources.insert(key, source.clone());
                source
            }
        };
        Ok((source, route))
    }
}
