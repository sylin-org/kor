//! Adapters describe kinds of databases. An owner supplies their locations.
mod catalog;
pub use catalog::DatabaseLocation;

use crate::provider::{Catalog, Descriptor, Partition, Read, Write};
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
    type Binding: Read + Write;
    fn bind(&self, model: Descriptor, partition: &Partition) -> Result<Self::Binding, Error>;
    fn with_reaction(
        _binding: Self::Binding,
        _reaction: crate::provider::Obligation,
    ) -> Result<Self::Binding, Error> {
        Err(Error::Incompatible)
    }
    fn identifier(_binding: &Self::Binding) -> Option<String> {
        None
    }
    /// Compare names according to the provider's identifier rules. The reported
    /// name retains the original spelling.
    fn identifier_key(&self, name: Arc<str>) -> Arc<str> {
        name
    }
    /// Supply an administrative view without acquiring a writer or provisioning.
    fn catalog(_binding: Arc<Self::Binding>) -> Result<Arc<dyn Catalog>, Error> {
        Err(Error::IncompleteCoverage)
    }
    fn provision(
        binding: &Self::Binding,
        partition: &Partition,
        policy: &dyn crate::provider::Requirements,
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
type Bind = dyn Fn(Descriptor, &Partition, Vec<crate::provider::Obligation>) -> Result<Binding, Error>
    + Send
    + Sync;
type Configure = dyn Fn(&Settings) -> Result<Box<Bind>, Error> + Send + Sync;
type Prepare = dyn Fn(Arc<dyn crate::provider::Requirements>) -> linqr::BoxFuture<'static, Result<(), Error>>
    + Send
    + Sync;

struct Binding {
    name: Option<(Arc<str>, Arc<str>)>,
    read: Arc<dyn Read>,
    write: Arc<dyn Write>,
    prepare: Arc<Prepare>,
    catalog: Box<CatalogView>,
}
fn binder<D: DatabaseProvider>(driver: D) -> Box<Bind> {
    Box::new(move |model, partition, reactions| {
        let binding = reactions
            .into_iter()
            .try_fold(driver.bind(model, partition)?, D::with_reaction)?;
        let name = D::identifier(&binding).map(|name| {
            let name = Arc::<str>::from(name);
            (driver.identifier_key(name.clone()), name)
        });
        let binding = Arc::new(binding);
        let admin = binding.clone();
        let prepare = binding.clone();
        let shape = partition.clone();
        Ok(Binding {
            name,
            read: binding.clone(),
            write: binding,
            catalog: Box::new(move || D::catalog(admin.clone())),
            prepare: Arc::new(move |policy| {
                let binding = prepare.clone();
                let shape = shape.clone();
                Box::pin(async move { D::provision(&binding, &shape, policy.as_ref()).await })
            }),
        })
    })
}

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
            configure: Box::new(move |settings| Ok(binder(configure(settings)?))),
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
struct Configured {
    databases: Databases,
    declarations: kor::Declarations,
    defaults: RwLock<HashMap<TypeId, Arc<Handle>>>,
}

pub(super) struct Conventional<T: HasKey> {
    policy: OnceLock<Result<Arc<linqr::policy::Policy<T>>, crate::AccessError>>,
    sources: Arc<Sources<T>>,
    pub(super) mapping: Arc<crate::container::Mapping<T>>,
}

impl Configured {
    fn cached<T: HasKey>(&self) -> Option<Arc<Conventional<T>>> {
        self.defaults
            .read()
            .unwrap()
            .get(&TypeId::of::<T>())?
            .clone()
            .downcast()
            .ok()
    }
}

fn ordinary<T: HasKey>() -> Result<Arc<Conventional<T>>, crate::AccessError> {
    use crate::AccessError;
    let unmanaged = || AccessError::Unmanaged(std::any::type_name::<T>());
    let host = Scope::get::<Configured>().map_err(|_| unmanaged())?;
    if host.databases.providers.is_empty() {
        return Err(unmanaged());
    }
    let key = TypeId::of::<T>();
    if let Some(value) = host.cached::<T>() {
        return Ok(value);
    }
    let declarations = &host.declarations;
    if declarations.contains::<linqr::policy::Policy<T>>()
        || declarations.contains::<crate::Container<T>>()
        || declarations.contains::<crate::Retention<T>>()
        || declarations.contains::<Reaction<T>>()
    {
        return Err(AccessError::NeedsManagement(std::any::type_name::<T>()));
    }
    let value = Arc::new(Conventional {
        mapping: Arc::new(
            crate::container::empty::<T>()
                .map_err(|_| AccessError::InvalidMapping(std::any::type_name::<T>()))?,
        ),
        policy: OnceLock::new(),
        sources: Arc::new(Sources::Configured(Managed {
            model: Arc::new(Model::<T>::ordinary()),
            reactions: vec![],
        })),
    });
    host.defaults
        .write()
        .unwrap()
        .entry(key)
        .or_insert(value)
        .clone()
        .downcast()
        .map_err(|_| unmanaged())
}
pub(super) fn default_policy<T: Entity>()
-> Result<Arc<linqr::policy::Policy<T>>, crate::AccessError> {
    ordinary::<T>()?
        .policy
        .get_or_init(|| {
            T::model_policy()
                .map(Arc::new)
                .map_err(|_| crate::AccessError::InvalidRules(std::any::type_name::<T>()))
        })
        .clone()
}
pub(super) fn sources<T: Entity>() -> Result<Arc<Sources<T>>, Error> {
    match Scope::get::<Sources<T>>() {
        Ok(sources) => Ok(sources),
        Err(kor::ScopeError::Missing { .. }) if Scope::get::<crate::Registration<T>>().is_err() => {
            match ordinary::<T>() {
                Ok(model) => Ok(model.sources.clone()),
                Err(crate::AccessError::Unmanaged(_)) => Err(Error::NoSource),
                Err(error) => Err(Error::Access(error)),
            }
        }
        _ => Err(Error::NoSource),
    }
}
pub(super) fn conventional<T: HasKey>() -> Option<Arc<Conventional<T>>> {
    // Administrative queries can precede the first read or save.
    if !matches!(
        Scope::get::<crate::Registration<T>>(),
        Err(kor::ScopeError::Missing { .. })
    ) {
        return None;
    }
    ordinary::<T>().ok()
}

/// The conventional Data contributor. All models share this installation.
pub fn module() -> Module {
    Module::new()
        .package(kor::package!())
        .with(kor::Setup::new(|app| {
            crate::route::install(crate::resource::install(app)).context_from::<Configured>()
        }))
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
                } = &part.value.0
                {
                    if *repeated {
                        return Err(Error::AmbiguousStore);
                    }
                    if db.providers.is_empty() {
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
            Ok(Configured {
                databases: db,
                declarations: parts
                    .first()
                    .map(|p| p.declarations.clone())
                    .unwrap_or_default(),
                defaults: RwLock::default(),
            })
        }))
        .with(kor::provide(|db: &Configured| db.databases.clone()))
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

type CatalogView = dyn Fn() -> Result<Arc<dyn Catalog>, Error> + Send + Sync;

pub(super) struct Destination<T: HasKey> {
    pub store: Arc<Store>,
    provider: &'static str,
    name: Option<Arc<str>>,
    catalog: Box<CatalogView>,
    model: std::marker::PhantomData<fn() -> T>,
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
pub fn resource<T: Entity>() -> Result<Resource, Error> {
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
struct Instance {
    identity: Arc<Store>,
    #[cfg(feature = "store")]
    physical: Option<Arc<Physical>>,
    provider: &'static str,
    handle: Box<Bind>,
    create: bool,
    // Keep one live binding per resource and model for reads and edits.
    sources: Mutex<HashMap<(TypeId, String), BindingSlot>>,
    // A short identifier can lose a namespace. Two model layouts must never
    // silently acquire the same name on one configured instance.
    names: Mutex<HashMap<Arc<str>, (TypeId, String)>>,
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

fn bind<T: Entity>(
    db: &Instance,
    partition: &Partition,
    reactions: &[Reaction<T>],
) -> Result<Arc<Source<T>>, Error> {
    let binding = (db.handle)(
        Descriptor::of::<T>()?,
        partition,
        reactions
            .iter()
            .map(crate::provider::Obligation::new)
            .collect(),
    )?;
    let name = if let Some((identifier, name)) = binding.name {
        let key = (TypeId::of::<T>(), partition.suffix().to_owned());
        let mut names = db.names.lock().unwrap();
        if names.entry(identifier).or_insert_with(|| key.clone()) != &key {
            return Err(Error::NameCollision);
        }
        Some(name)
    } else {
        None
    };
    let create = if db.create {
        let prepare = binding.prepare;
        let policy = crate::rules::<T>().map_err(Error::Access)?;
        let provision = move || prepare(policy.clone());
        Some(Provision {
            ready: OnceLock::new(),
            first: kor::Shared::new(provision.clone()),
            local: Box::new(provision),
        })
    } else {
        None
    };
    Ok(Arc::new(Source {
        database: Some(Destination {
            store: db.identity.clone(),
            provider: db.provider,
            name,
            catalog: binding.catalog,
            model: std::marker::PhantomData,
            #[cfg(feature = "store")]
            physical: db.physical.clone(),
        }),
        read: binding.read,
        write: Some(binding.write),
        create,
    }))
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
    marker: std::marker::PhantomData<fn() -> T>,
    preferred: Option<Store>,
    repeated: bool,
}

pub fn manage<T: Entity>() -> Model<T> {
    Model::ordinary()
}

impl<T: HasKey> Model<T> {
    fn ordinary() -> Self {
        Self {
            marker: std::marker::PhantomData,
            preferred: None,
            repeated: false,
        }
    }
}

impl<T: Entity> Model<T> {
    pub fn prefer(mut self, name: Store) -> Self {
        self.repeated |= self.preferred.replace(name).is_some();
        self
    }
    pub fn install(self, app: AppBuilder) -> AppBuilder {
        Arc::new(self).register(app)
    }

    fn register(self: Arc<Self>, app: AppBuilder) -> AppBuilder {
        crate::route::install(app)
            .manage::<T>()
            .with(Database(Input::Model {
                preference: self.preferred.clone(),
                repeated: self.repeated,
            }))
            .context_from::<Configured>()
            .with(assemble(
                move |parts: &[Contribution<'_, Reaction<T>>]| {
                    Ok::<_, Error>(Sources::Configured(Managed {
                        model: self.clone(),
                        reactions: crate::reaction::collect(parts)?,
                    }))
                },
            ))
            .context_from::<Sources<T>>()
    }
}

/// Declare a model inside its owning contributor without importing host adapters.
impl<T: Entity> From<Model<T>> for Module {
    fn from(model: Model<T>) -> Self {
        let model = Arc::new(model);
        Module::new().with(kor::Setup::new(move |app| model.clone().register(app)))
    }
}

pub(super) struct Managed<T: HasKey> {
    model: Arc<Model<T>>,
    pub(super) reactions: Vec<Reaction<T>>,
}

impl<T: Entity> Managed<T> {
    pub(super) fn select(
        &self,
        partition: &Partition,
        request: Option<Store>,
    ) -> Result<Arc<Source<T>>, Error> {
        let configured = Scope::get::<Configured>().map_err(Error::Scope)?;
        let db = &configured.databases;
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
                // A family sees only the layout. It must not retain the first
                // caller's residual field values.
                let source: Arc<Handle> = bind::<T>(instance, &partition.shape(), &self.reactions)?;
                *cached = Some(source.clone());
                source
            }
        };
        erased
            .downcast::<Source<T>>()
            .map_err(|_| Error::Incompatible)
    }
}
