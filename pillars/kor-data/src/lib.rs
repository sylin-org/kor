#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

#[cfg(feature = "blob")]
pub mod blob;
mod container;
mod databases;
mod limit;
pub mod provider;
mod query;
mod reaction;
mod record;
mod retention;
mod route;
#[cfg(feature = "watch")]
mod watch;

#[cfg(feature = "blob")]
pub use blob::{Blob, Destination};
pub use container::{Container, PartitionScope, partition, unpartitioned, uses_containers};
pub use databases::{Database, DatabaseLocation, Databases, Model, manage, module};
pub use kor::{Entity, scope_keys};
pub use limit::{CountLimit, LimitError};
pub use query::Records;
pub use reaction::{Pending, Reaction, Transition, on_enter, on_exit, while_matching};
#[cfg(feature = "guard")]
pub use record::Conflict;
pub use record::{Edit, save_together};
pub use record::{Error, FindMany, Record, Refused, Tenant, Tracked};
use record::{Row, fetch};
pub use retention::{Retention, RetentionAction, retains};
pub use route::{Placement, Route, Store, Stores, uses_named_stores};
#[cfg(feature = "watch")]
pub use watch::WatchQuery;

use std::any::type_name;
use std::fmt;
use std::sync::{Arc, OnceLock};

use kor::{AppBuilder, Contribution, Module, Provider, Scope, ScopeError, assemble, provide};
use linqr::HasKey;
use linqr::policy::{Policy, RuleError};

/// Declare that an operation saves `T`. The host checks that all eligible
/// bindings support writes without running the operation or opening a connection.
/// Pass the function item itself so errors can name the operation.
#[track_caller]
pub fn writes<T: HasKey>(operation: impl Copy + Send + Sync + 'static) -> Module {
    #[track_caller]
    fn declare<T: HasKey, F: Copy + Send + Sync + 'static>(operation: F) -> Module {
        #[derive(Clone, Copy)]
        struct Operation<F>(F);
        Module::new()
            .local(requires_writer::<T>(Operation(operation)))
            .require::<Operation<F>>()
    }
    declare::<T, _>(operation)
}

/// Offer a choice that needs a writable store when selected. For example,
/// use `requires_writer::<Photo>(Edition::Original)` for one named alternative.
/// [`writes`] makes the requirement unconditional when its module participates.
pub fn requires_writer<T: HasKey>(choice: impl Copy + Send + Sync + 'static) -> Provider {
    provide(move |_: &Writer<T>| choice)
}

// Only Data registrations that can write through every choice may promise this.
struct Writer<T: HasKey>(std::marker::PhantomData<fn() -> T>);

impl<T: HasKey> Writer<T> {
    fn new() -> Self {
        Self(std::marker::PhantomData)
    }
}

/// Choose the models managed by this application.
pub trait Manage {
    /// Supply a fallback for named stores across models.
    fn default_store(self, name: Store) -> Self;

    /// Approve named sources and the application's placement for a model.
    fn stores<T: Entity>(self, stores: Stores<T>) -> Self;

    /// Combine the model's rules with visible `Policy<T>` contributions once, before any work runs.
    fn manage<T: Entity>(self) -> Self;

    /// Read this model through the selected source, under its own rules.
    fn read_from<T: Entity>(self, source: impl provider::Read<T>) -> Self;

    /// Read and write through one binding. The host owns the rules for T.
    fn store<T: Entity>(self, store: impl provider::Read<T> + provider::Write<T>) -> Self;

    /// Keep the same binding available to the host, for example to check its
    /// schema against the rules assembled during build.
    fn store_shared<T: Entity>(
        self,
        store: Arc<impl provider::Read<T> + provider::Write<T>>,
    ) -> Self;
}

// A build creates a fresh slot for each registration. The assembly supplies
// the same immutable policy to both constructor inputs and running scopes.
struct Binding<T: HasKey>(Arc<OnceLock<Arc<Policy<T>>>>);

/// Borrow the policy assembled for this model as an application input.
/// An independently supplied `Arc<Policy<T>>` remains a different input.
pub struct Rules<T: HasKey>(Arc<Policy<T>>);

impl<T: HasKey> std::ops::Deref for Rules<T> {
    type Target = Policy<T>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Manage for AppBuilder {
    #[track_caller]
    fn default_store(self, name: Store) -> Self {
        self.with(Database::host(name))
    }

    #[track_caller]
    fn stores<T: Entity>(self, stores: Stores<T>) -> Self {
        stores.install(self)
    }

    #[track_caller]
    fn read_from<T: Entity>(self, source: impl provider::Read<T>) -> Self {
        self.manage::<T>()
            .context(route::Sources::Fixed(Arc::new(record::Source::<T> {
                create: None,
                read: Arc::new(source),
                write: None,
            })))
    }

    #[track_caller]
    fn store<T: Entity>(self, store: impl provider::Read<T> + provider::Write<T>) -> Self {
        self.store_shared(Arc::new(store))
    }

    #[track_caller]
    fn store_shared<T: Entity>(
        self,
        store: Arc<impl provider::Read<T> + provider::Write<T>>,
    ) -> Self {
        self.manage::<T>()
            .context(route::Sources::Fixed(Arc::new(record::Source::<T> {
                create: None,
                read: store.clone(),
                write: Some(store),
            })))
            .with(Writer::<T>::new())
    }

    #[track_caller]
    fn manage<T: Entity>(self) -> Self {
        let binding = Arc::new(OnceLock::new());
        retention::install::<T>(container::install::<T>(self.use_scope_keys::<T>()))
            .context(Binding::<T>(binding.clone()))
            .with(assemble(move |parts: &[Contribution<'_, Policy<T>>]| {
                let combined = parts
                    .iter()
                    .try_fold(T::model_policy()?, |rules, part| rules.and(part.value))?;
                let rules = Arc::new(combined);
                assert!(binding.set(rules.clone()).is_ok(), "assembled twice");
                Ok::<_, RuleError>(Rules(rules))
            }))
            .require::<Rules<T>>()
    }
}

/// Return the actual combined rules, including the empty policy of an
/// explicitly managed model. An absent registration never disables validation.
pub fn rules<T: HasKey>() -> Result<Arc<Policy<T>>, AccessError> {
    let scope = Scope::current().map_err(AccessError::Scope)?;
    if scope.is_closed() {
        return Err(AccessError::Scope(ScopeError::Closed));
    }
    let binding =
        Scope::get::<Binding<T>>().map_err(|_| AccessError::Unmanaged(type_name::<T>()))?;
    binding.0.get().cloned().ok_or(AccessError::Unbuilt)
}

/// The caller needs a live application that has registered the model.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AccessError {
    Scope(ScopeError),
    Unmanaged(&'static str),
    Unbuilt,
}

impl fmt::Display for AccessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Scope(error) => error.fmt(f),
            Self::Unmanaged(model) => write!(
                f,
                "Register {model} with .manage::<{model}>() before building the app."
            ),
            Self::Unbuilt => f.write_str("Build the application before asking for its data rules."),
        }
    }
}

impl std::error::Error for AccessError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Scope(error) => Some(error),
            _ => None,
        }
    }
}
