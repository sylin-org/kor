//! Adapters describe kinds of databases. An owner supplies their locations.
mod catalog;
pub use catalog::DatabaseLocation;

use crate::provider::{Catalog, Partition, Read, Write};
use crate::record::Source;
use crate::route::{Choose, Sources, decide, requested};
use crate::{Error, Manage, Placement, Store};
use kor::{AppBuilder, Contribution, Entity, Module, Scope, assemble};
use linqr::HasKey;
use std::any::{Any, TypeId};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

/// The family's conventional binding. Construction and binding are passive.
pub trait DatabaseProvider: Send + Sync + 'static {
    type Binding<T: Entity>: Read<T> + Write<T>;
    fn bind<T: Entity>(&self, partition: &Partition) -> Result<Self::Binding<T>, Error>;
    /// The physical resource addressed by this binding. Families without a named
    /// resource can leave this absent. Never include connection information.
    fn identifier<T: Entity>(
        _binding: &Self::Binding<T>,
        _partition: &Partition,
    ) -> Result<Option<String>, Error> {
        Ok(None)
    }
    /// Compare names according to the provider's identifier rules. The reported
    /// name retains the original spelling.
    fn identifier_key(&self, name: Arc<str>) -> Arc<str> {
        name
    }
    /// Supply an administrative view without acquiring a writer or provisioning.
    fn catalog<T: Entity>(_binding: Arc<Self::Binding<T>>) -> Result<Arc<dyn Catalog<T>>, Error> {
        Err(Error::IncompleteCoverage)
    }
    fn provision<T: Entity>(
        binding: &Self::Binding<T>,
        partition: &Partition,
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
    #[cfg(feature = "store")]
    location: Option<DescribeLocation>,
    #[cfg(feature = "store")]
    read_ahead: bool,
}

#[cfg(feature = "store")]
type DescribeLocation = (
    &'static str,
    fn(&Settings) -> Option<String>,
    fn(&str, &str) -> bool,
);

#[cfg(feature = "store")]
struct Physical {
    space: &'static str,
    coordinate: String,
    separate: fn(&str, &str) -> bool,
    read_ahead: bool,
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
            #[cfg(feature = "store")]
            location: None,
            #[cfg(feature = "store")]
            read_ahead: false,
        }
    }

    /// Allow bounded pulls before a destination confirms the previous row.
    /// Offer this only when the cursor can make progress independently
    /// of downstream writes. A wrapper must uphold the same guarantee.
    #[cfg(feature = "store")]
    pub fn read_ahead(mut self) -> Self {
        self.read_ahead = true;
        self
    }

    /// Distinguish two independently opened stores for simultaneous reads
    /// and writes. Capture a stable, credential-free coordinate at configuration.
    /// Return false when aliases cannot be ruled out.
    #[cfg(feature = "store")]
    /// Use the same storage space for all wrappers of one engine. Two
    /// different spaces declare that their physical assets cannot alias.
    pub fn locations(
        mut self,
        space: &'static str,
        identify: fn(&Settings) -> Option<String>,
        separate: fn(&str, &str) -> bool,
    ) -> Self {
        self.location = Some((space, identify, separate));
        self
    }
}

type Handle = dyn Any + Send + Sync;
type Configure = dyn Fn(&Settings) -> Result<Box<Handle>, Error> + Send + Sync;

struct Provider {
    id: &'static str,
    priority: i32,
    configure: Box<Configure>,
    #[cfg(feature = "store")]
    location: Option<DescribeLocation>,
    #[cfg(feature = "store")]
    read_ahead: bool,
}

impl<D: DatabaseProvider> From<Adapter<D>> for Module {
    fn from(adapter: Adapter<D>) -> Self {
        let configure = adapter.configure;
        Module::new().with(Database(Input::Provider(Arc::new(Provider {
            id: adapter.id,
            priority: adapter.priority,
            configure: Box::new(move |settings| Ok(Box::new(configure(settings)?))),
            #[cfg(feature = "store")]
            location: adapter.location,
            #[cfg(feature = "store")]
            read_ahead: adapter.read_ahead,
        }))))
    }
}

struct Location {
    provider: String,
    name: Store,
    settings: Settings,
    create: bool,
    owner: Option<(&'static str, String)>,
}

enum Input {
    Provider(Arc<Provider>),
    Location(Location),
    Default(Store),
    Source(Allocation),
    Model {
        preference: Option<Store>,
        repeated: bool,
        adapters: Vec<&'static str>,
    },
}

/// A database declaration. Name each instance when configuring several of a kind.
#[must_use]
pub struct Database(Input);

pub(super) type Allocation = Arc<dyn Fn() -> Result<Store, Error> + Send + Sync>;

/// Require a scoped destination for configured databases and named [`crate::Stores`].
/// Explicit requests, mandatory placement and administration must agree with it.
/// Fixed bindings such as [`Manage::store`] operate independently.
pub fn source<T: Send + Sync + 'static>(read: fn(&T) -> &Store) -> Database {
    Database(Input::Source(Arc::new(move || {
        Ok(read(Scope::get::<T>().map_err(Error::Scope)?.as_ref()).clone())
    })))
}

pub(super) fn allocation(
    parts: &[Contribution<'_, Database>],
) -> Result<Option<Allocation>, Error> {
    let mut readers = parts.iter().filter_map(|part| match &part.value.0 {
        Input::Source(read) => Some((read, part.origin)),
        _ => None,
    });
    let Some((read, first)) = readers.next() else {
        return Ok(None);
    };
    if let Some((_, second)) = readers.next() {
        return Err(Error::ResourceConflict(first, second));
    }
    Ok(Some(read.clone()))
}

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
            owner: None,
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

    /// Require the selected database to have independent proof of ownership.
    pub fn dedicated_to(mut self, axis: &'static str, value: impl Into<String>) -> Self {
        if let Input::Location(location) = &mut self.0 {
            location.owner = Some((axis, value.into()));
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

// Only this private type reaches record operations. Supplying a public
// Databases handle in a nested scope must never switch the host inventory.
struct Configured(Databases);

/// The conventional Data contributor. All models share this installation.
pub fn module() -> Module {
    Module::new()
        .package(kor::package!())
        .with(assemble(|parts: &[Contribution<'_, Database>]| {
            let mut providers = BTreeMap::new();
            for part in parts {
                if let Input::Provider(p) = &part.value.0
                    && (p.id.trim().is_empty() || providers.insert(p.id, p.clone()).is_some())
                {
                    return Err(Error::AmbiguousStore);
                }
            }
            let db = Databases {
                providers: Arc::new(providers),
                allocation: allocation(parts)?,
                inventory: Arc::default(),
            };
            for part in parts {
                if let Input::Location(location) = &part.value.0 {
                    db.configure(location)?;
                }
            }
            for part in parts {
                if let Input::Model {
                    preference,
                    repeated,
                    adapters,
                } = &part.value.0
                {
                    if *repeated {
                        return Err(Error::AmbiguousStore);
                    }
                    if adapters.is_empty() || !db.providers.keys().eq(adapters.iter()) {
                        return Err(Error::NoSource);
                    }
                    if let Some(name) = preference {
                        db.inventory.read().unwrap().get(name)?;
                    }
                }
            }
            if !db.providers.is_empty()
                && let Some(name) = host_default(parts)?
            {
                db.set_default(name)?;
            }
            Ok(Configured(db))
        }))
        .with(kor::provide(|db: &Configured| db.0.clone()))
}

/// Effective mapping of a configured source. The partition contains layout
/// coordinates only. No credentials, row grants or live provider handles.
pub struct Resource {
    pub store: Arc<Store>,
    pub provider: &'static str,
    pub name: Option<Arc<str>>,
    pub partition: Partition,
}

type CatalogView<T> = dyn Fn() -> Result<Arc<dyn Catalog<T>>, Error> + Send + Sync;

pub(super) struct Destination<T: HasKey> {
    pub store: Arc<Store>,
    provider: &'static str,
    name: Option<Arc<str>>,
    catalog: Box<CatalogView<T>>,
    #[cfg(feature = "store")]
    physical: Option<Arc<Physical>>,
}

#[cfg(feature = "store")]
impl<T: HasKey> Destination<T> {
    pub(super) fn read_ahead(&self) -> bool {
        self.physical.as_ref().is_some_and(|p| p.read_ahead)
    }

    pub(super) fn overlaps(&self, other: &Self) -> bool {
        let (Some(a), Some(b)) = (&self.physical, &other.physical) else {
            return true;
        };
        a.space == b.space
            && (!(a.separate)(&a.coordinate, &b.coordinate)
                || !(b.separate)(&a.coordinate, &b.coordinate))
    }
}

/// Inspect the same binding as a record operation without provisioning it.
/// Only the destination can be reused. Different contributors can supply the
/// same physical name, so report evidence from this operation.
pub fn resource<T: HasKey>() -> Result<Resource, Error> {
    let selected = crate::record::current::<T>()?;
    let destination = selected.source.database.as_ref().ok_or(Error::NoSource)?;
    Ok(Resource {
        store: destination.store.clone(),
        provider: destination.provider,
        name: destination.name.clone(),
        partition: selected.partition.shape(),
    })
}

type BindingSlot = Arc<Mutex<Option<Arc<Handle>>>>;
type Bound<T, D> = (Arc<<D as DatabaseProvider>::Binding<T>>, Destination<T>);

struct Instance {
    identity: Arc<Store>,
    #[cfg(feature = "store")]
    physical: Option<Arc<Physical>>,
    provider: &'static str,
    priority: i32,
    handle: Box<Handle>,
    create: bool,
    owner: Option<(&'static str, String)>,
    // Keep one live binding per resource and model for reads and edits.
    sources: Mutex<HashMap<(TypeId, String), BindingSlot>>,
    // A short identifier can lose a namespace. Two model layouts must never
    // silently acquire the same name on one configured instance.
    names: Mutex<HashMap<Arc<str>, (TypeId, String)>>,
}

impl Instance {
    fn binding<T: Entity, D: DatabaseProvider>(
        &self,
        partition: &Partition,
    ) -> Result<Bound<T, D>, Error> {
        let driver = self.handle.downcast_ref::<D>().ok_or(Error::Incompatible)?;
        let binding = Arc::new(driver.bind::<T>(partition)?);
        let name = D::identifier::<T>(&binding, partition)?.map(Arc::<str>::from);
        if let Some(name) = &name {
            let key = (TypeId::of::<T>(), partition.suffix().to_owned());
            let identifier = driver.identifier_key(name.clone());
            let mut names = self.names.lock().unwrap();
            if names.entry(identifier).or_insert_with(|| key.clone()) != &key {
                return Err(Error::NameCollision);
            }
        }
        let shared = binding.clone();
        Ok((
            binding,
            Destination {
                store: self.identity.clone(),
                provider: self.provider,
                name,
                catalog: Box::new(move || D::catalog::<T>(shared.clone())),
                #[cfg(feature = "store")]
                physical: self.physical.clone(),
            },
        ))
    }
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

    fn fallback(&self, preferred: Option<&Store>, partition: &Partition) -> Result<Store, Error> {
        if let Some(model) = preferred {
            return Ok(model.clone());
        }
        if let Some(host) = &self.default {
            return Ok(host.clone());
        }
        let eligible = self.active.iter().filter(|(_, db)| {
            db.owner
                .as_ref()
                .is_none_or(|(axis, value)| partition.get(axis) == Some(value.as_str()))
        });
        let (name, winner) = eligible
            .clone()
            .min_by_key(|(_, p)| (std::cmp::Reverse(p.priority), p.provider))
            .ok_or(Error::NoSource)?;
        if eligible
            .into_iter()
            .any(|(other, db)| other != name && db.provider == winner.provider)
        {
            return Err(Error::AmbiguousStore);
        }
        Ok(name.clone())
    }
}

/// Owner operations. Ask for `&Databases` through `app.run`.
#[derive(Clone)]
pub struct Databases {
    providers: Arc<BTreeMap<&'static str, Arc<Provider>>>,
    allocation: Option<Allocation>,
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
        if let Some((axis, value)) = &location.owner {
            crate::provider::ownership(axis, value)?;
        }
        let instance = Instance {
            identity: Arc::new(location.name.clone()),
            #[cfg(feature = "store")]
            physical: provider.location.and_then(|(space, identify, separate)| {
                Some(Arc::new(Physical {
                    read_ahead: provider.read_ahead,
                    space,
                    coordinate: identify(&location.settings)?,
                    separate,
                }))
            }),
            names: Mutex::default(),
            provider: provider.id,
            priority: provider.priority,
            handle: (provider.configure)(&location.settings)?,
            create: location.create,
            owner: location.owner.clone(),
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
        model.bind.insert(self.id, Factory { open: bind::<T, D> });
    }
}

type Build<B> = fn(&Instance, &Partition) -> Result<B, Error>;

struct Factory<T: HasKey> {
    open: Build<Arc<Source<T>>>,
}
fn bind<T: Entity, D: DatabaseProvider>(
    db: &Instance,
    partition: &Partition,
) -> Result<Arc<Source<T>>, Error> {
    let (binding, destination) = db.binding::<T, D>(partition)?;
    let mut source = Source {
        database: Some(destination),
        read: binding.clone(),
        write: Some(binding.clone()),
        create: None,
    };
    if db.create {
        let shape = partition.clone();
        let provision = move || {
            let binding = binding.clone();
            let shape = shape.clone();
            async move { D::provision::<T>(&binding, &shape).await }
        };
        source.create = Some(Provision {
            ready: OnceLock::new(),
            first: kor::Shared::new(provision.clone()),
            local: Box::new(move || Box::pin(provision())),
        });
    }
    Ok(Arc::new(source))
}

// Share concurrent first uses and hold success for this binding only.
// A failed or cancelled first attempt leaves the next request free to retry.
pub(crate) struct Provision {
    first: kor::Shared<(), Error>,
    local: Box<dyn Fn() -> linqr::BoxFuture<'static, Result<(), Error>> + Send + Sync>,
    ready: OnceLock<kor::Lease<(), Error>>,
}

impl Provision {
    pub(crate) async fn ensure(&self) -> Result<(), Error> {
        if self.ready.get().is_none() {
            // A transaction may roll its DDL back. Never publish that
            // provisional success to callers on other sessions.
            if crate::provider::in_transaction() {
                return (self.local)().await;
            }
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
    bind: BTreeMap<&'static str, Factory<T>>,
    preferred: Option<Store>,
    place: Option<Box<Choose>>,
    repeated: bool,
}

pub fn manage<T: Entity>() -> Model<T> {
    Model {
        bind: BTreeMap::new(),
        preferred: None,
        place: None,
        repeated: false,
    }
}

impl<T: Entity> Model<T> {
    pub fn prefer(mut self, name: Store) -> Self {
        self.repeated |= self.preferred.replace(name).is_some();
        self
    }
    pub fn place(
        mut self,
        choose: impl Fn(&Partition) -> Placement + Send + Sync + 'static,
    ) -> Self {
        self.repeated |= self.place.replace(Box::new(choose)).is_some();
        self
    }
    pub fn accept(&mut self, contributor: &impl Offer<T>) {
        contributor.offer(self)
    }
    pub fn install(self, app: AppBuilder) -> AppBuilder {
        app.manage::<T>()
            .with(Database(Input::Model {
                preference: self.preferred.clone(),
                repeated: self.repeated,
                adapters: self.bind.keys().copied().collect(),
            }))
            .context_from::<Configured>()
            .context(Sources::Configured(self))
    }
}

impl<T: HasKey> Model<T> {
    pub(super) fn select(
        &self,
        partition: &mut Partition,
        request: Option<Store>,
    ) -> Result<Arc<Source<T>>, Error> {
        let configured = Scope::get::<Configured>().map_err(Error::Scope)?;
        let db = &configured.0;
        let request = requested(db.allocation.as_ref(), request)?;
        let chosen = decide(self.place.as_deref(), partition, request)?;
        let instance = {
            let inventory = db.inventory.read().unwrap();
            let name = chosen.map_or_else(
                || inventory.fallback(self.preferred.as_ref(), partition),
                Ok,
            )?;
            inventory.get(&name)?
        };
        if partition.has_tenant() {
            return Err(Error::Incompatible);
        }
        if let Some((axis, value)) = &instance.owner {
            partition.dedicate(axis, value)?;
        }
        self.source(&instance, partition)
    }

    fn source(&self, instance: &Instance, partition: &Partition) -> Result<Arc<Source<T>>, Error> {
        let key = (TypeId::of::<T>(), partition.suffix().to_owned());
        // Serialize first binding per physical key only. A failed bind leaves
        // the slot empty. Never call the family under the inventory lock.
        let slot = instance
            .sources
            .lock()
            .unwrap()
            .entry(key)
            .or_default()
            .clone();
        let mut cached = slot.lock().unwrap();
        let erased = match &*cached {
            Some(source) => source.clone(),
            None => {
                let bind = self
                    .bind
                    .get(instance.provider)
                    .ok_or(Error::Incompatible)?;
                // A family sees only the layout. It must not retain the first
                // caller's residual field values.
                let source: Arc<Handle> = (bind.open)(instance, &partition.shape())?;
                *cached = Some(source.clone());
                source
            }
        };
        erased
            .downcast::<Source<T>>()
            .map_err(|_| Error::Incompatible)
    }
}
