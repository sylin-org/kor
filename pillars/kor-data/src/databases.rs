//! Adapters describe kinds of databases. An owner supplies their locations.
mod catalog;
pub use catalog::DatabaseLocation;

use crate::provider::{Catalog, Partition, Read, Write};
use crate::record::Source;
use crate::route::Sources;
use crate::{Error, Manage, Reaction, Store};
use kor::{AppBuilder, Contribution, Entity, Module, Scope, assemble};
use linqr::HasKey;
use std::any::{Any, TypeId};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

/// The family's conventional binding. Construction and binding are passive.
pub trait DatabaseProvider: Send + Sync + 'static {
    type Binding<T: Entity>: Read<T> + Write<T>;
    fn bind<T: Entity>(&self, partition: &Partition) -> Result<Self::Binding<T>, Error>;
    /// Attach required work before identifying or provisioning a binding.
    /// A provider that cannot commit the work with the write must refuse it.
    fn with_reaction<T: Entity>(
        _binding: Self::Binding<T>,
        _reaction: Reaction<T>,
    ) -> Result<Self::Binding<T>, Error> {
        Err(Error::Incompatible)
    }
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
    convention: Option<fn() -> Option<String>>,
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
            convention: None,
            configure,
            #[cfg(feature = "store")]
            location: None,
            #[cfg(feature = "store")]
            read_ahead: false,
        }
    }

    /// Supply a local address for an application with no configured locations.
    /// Computing it must not create or open a resource.
    pub fn default_address(mut self, address: fn() -> Option<String>) -> Self {
        self.convention = Some(address);
        self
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
    convention: Option<fn() -> Option<String>>,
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
            convention: adapter.convention,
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
}

enum Input {
    Provider(Arc<Provider>),
    Location(Location),
    Default(Store),
    Model {
        preference: Option<Store>,
        repeated: bool,
        adapters: Vec<&'static str>,
    },
}

/// A database declaration. Name each instance when configuring several of a kind.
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
                inventory: Arc::default(),
            };
            for part in parts {
                if let Input::Location(location) = &part.value.0 {
                    db.configure(location)?;
                }
            }
            if db.inventory.read().unwrap().active.is_empty()
                && let Some((provider, address)) = db
                    .providers
                    .values()
                    .filter_map(|p| Some((p, p.convention?)))
                    .min_by_key(|(p, _)| (std::cmp::Reverse(p.priority), p.id))
            {
                db.add(
                    Database::new(provider.id, address().ok_or(Error::InvalidValue)?)
                        .create_if_missing(),
                )?;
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
            if !db.providers.is_empty() {
                if let Some(name) = host_default(parts)? {
                    db.set_default(name)?;
                } else {
                    // Elect once from the complete startup inventory. Adding another
                    // resource later is independent of changing the default.
                    let mut inventory = db.inventory.write().unwrap();
                    inventory.default = inventory.elect(&db.providers);
                }
            }
            Ok(Configured(db))
        }))
        .with(kor::provide(|db: &Configured| db.0.clone()))
}

/// Effective mapping of a configured source. The partition contains layout
/// coordinates only. No credentials, row grants or live provider handles.
pub struct Resource {
    /// Catalog ID of the contributor that supplied the effective choice, if any.
    pub store_contributor: Option<usize>,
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
    describe(&selected.source, &selected.partition, selected.supplier).ok_or(Error::NoSource)
}

pub(super) fn describe<T: HasKey>(
    source: &Source<T>,
    partition: &Partition,
    store_contributor: Option<usize>,
) -> Option<Resource> {
    let destination = source.database.as_ref()?;
    Some(Resource {
        store_contributor,
        store: destination.store.clone(),
        provider: destination.provider,
        name: destination.name.clone(),
        partition: partition.shape(),
    })
}

type BindingSlot = Arc<Mutex<Option<Arc<Handle>>>>;
type Bound<T, D> = (Arc<<D as DatabaseProvider>::Binding<T>>, Destination<T>);

struct Instance {
    identity: Arc<Store>,
    #[cfg(feature = "store")]
    physical: Option<Arc<Physical>>,
    provider: &'static str,
    handle: Box<Handle>,
    create: bool,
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
        reactions: &[Reaction<T>],
    ) -> Result<Bound<T, D>, Error> {
        let driver = self.handle.downcast_ref::<D>().ok_or(Error::Incompatible)?;
        let binding = reactions
            .iter()
            .cloned()
            .try_fold(driver.bind::<T>(partition)?, D::with_reaction)?;
        let binding = Arc::new(binding);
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

    fn elect(&self, providers: &BTreeMap<&str, Arc<Provider>>) -> Option<Store> {
        let (name, winner) = self.active.iter().min_by_key(|(_, db)| {
            (
                std::cmp::Reverse(providers[db.provider].priority),
                db.provider,
            )
        })?;
        let tied = self
            .active
            .iter()
            .any(|(other, db)| other != name && db.provider == winner.provider);
        (!tied).then(|| name.clone())
    }

    fn selected(&self, name: Option<&Store>) -> Result<Arc<Instance>, Error> {
        match name.or(self.default.as_ref()) {
            Some(name) => self.get(name),
            None if self.active.is_empty() => Err(Error::NoSource),
            None => Err(Error::AmbiguousStore),
        }
    }
}

/// Owner operations. Ask for `&Databases` through `app.run`.
#[derive(Clone)]
pub struct Databases {
    providers: Arc<BTreeMap<&'static str, Arc<Provider>>>,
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
        // The first runtime location may arrive after an empty startup.
        if locations.default.is_none() && locations.active.is_empty() {
            locations.default = Some(location.name.clone());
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

/// A single typed offer for every model in an explicit host.
/// Convert it to a module once, after the models have accepted it.
#[must_use]
pub struct Adapters<A, B>(A, B);

/// Bundle Data and its direct adapters without erasing the provider types.
pub fn adapters<D: DatabaseProvider>(first: Adapter<D>) -> Adapters<Module, Adapter<D>> {
    Adapters(module(), first)
}

impl<A, B> Adapters<A, B> {
    pub fn and<D: DatabaseProvider>(self, next: Adapter<D>) -> Adapters<Self, Adapter<D>> {
        Adapters(self, next)
    }
}

impl<T: Entity, A: Offer<T>, B: Offer<T>> Offer<T> for Adapters<A, B> {
    fn offer(&self, model: &mut Model<T>) {
        self.0.offer(model);
        self.1.offer(model);
    }
}

impl<A: Into<Module>, B: Into<Module>> From<Adapters<A, B>> for Module {
    fn from(bundle: Adapters<A, B>) -> Self {
        bundle.0.into().with(bundle.1.into())
    }
}

type Factory<T> = fn(&Instance, &Partition, &[Reaction<T>]) -> Result<Arc<Source<T>>, Error>;

fn bind<T: Entity, D: DatabaseProvider>(
    db: &Instance,
    partition: &Partition,
    reactions: &[Reaction<T>],
) -> Result<Arc<Source<T>>, Error> {
    let (binding, destination) = db.binding::<T, D>(partition, reactions)?;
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
            let lease = self.first.lease().await.map_err(|err| match err {
                kor::LeaseError::Open(cause) if matches!(*cause, Error::Unavailable) => {
                    Error::Unavailable
                }
                other => Error::Provider(Box::new(other)),
            })?;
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
    repeated: bool,
}

pub fn manage<T: Entity>() -> Model<T> {
    Model {
        bind: BTreeMap::new(),
        preferred: None,
        repeated: false,
    }
}

impl<T: Entity> Model<T> {
    pub fn prefer(mut self, name: Store) -> Self {
        self.repeated |= self.preferred.replace(name).is_some();
        self
    }
    pub fn accept(&mut self, contributor: &impl Offer<T>) {
        contributor.offer(self)
    }
    pub fn install(self, app: AppBuilder) -> AppBuilder {
        let model = Arc::new(self);
        crate::route::install(app)
            .manage::<T>()
            .with(Database(Input::Model {
                preference: model.preferred.clone(),
                repeated: model.repeated,
                adapters: model.bind.keys().copied().collect(),
            }))
            .context_from::<Configured>()
            .with(assemble(
                move |parts: &[Contribution<'_, Reaction<T>>]| {
                    Ok::<_, Error>(Sources::Configured(Managed {
                        model: model.clone(),
                        reactions: crate::reaction::collect(parts)?,
                    }))
                },
            ))
            .context_from::<Sources<T>>()
    }
}

pub(super) struct Managed<T: HasKey> {
    model: Arc<Model<T>>,
    pub(super) reactions: Vec<Reaction<T>>,
}

impl<T: HasKey> Managed<T> {
    pub(super) fn select(
        &self,
        partition: &Partition,
        request: Option<Store>,
    ) -> Result<Arc<Source<T>>, Error> {
        let configured = Scope::get::<Configured>().map_err(Error::Scope)?;
        let db = &configured.0;
        let instance = {
            let inventory = db.inventory.read().unwrap();
            inventory.selected(request.as_ref().or(self.model.preferred.as_ref()))?
        };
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
                    .model
                    .bind
                    .get(instance.provider)
                    .ok_or(Error::Incompatible)?;
                // A family sees only the layout. It must not retain the first
                // caller's residual field values.
                let source: Arc<Handle> = bind(instance, &partition.shape(), &self.reactions)?;
                *cached = Some(source.clone());
                source
            }
        };
        erased
            .downcast::<Source<T>>()
            .map_err(|_| Error::Incompatible)
    }
}
