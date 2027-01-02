#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

#[cfg(feature = "store")]
mod batch;
#[cfg(feature = "blob")]
pub mod blob;
mod container;
mod databases;
mod explain;
mod limit;
mod operation;
pub use explain::{Action, Explanation};
#[cfg(feature = "watch")]
mod outcomes;
#[cfg(feature = "store")]
pub use batch::{InputRows, Interrupted, WriteMany, WriteQuery, records, stream};
#[cfg(feature = "watch")]
pub use outcomes::{WriteOutcome, WriteStatus, WriteUnit, Writes};
pub mod provider;
mod query;
mod reaction;
mod record;
mod resource;
mod retention;
mod route;
#[cfg(feature = "store")]
mod rows;
mod transaction;
pub use transaction::{Outcome, Transaction, rollback, transaction, transaction as atomic};
#[cfg(feature = "watch")]
mod watch;

#[cfg(feature = "blob")]
pub use blob::{Blob, Destination};
pub use container::{Container, PartitionScope, partition, unpartitioned, uses_containers, with};
pub use databases::{
    Database, DatabaseLocation, Databases, Model, Resource, manage, module, resource,
};
pub use kor::Entity;
pub use limit::{CountLimit, LimitError, Reference};
pub use operation::{Choice, Save, store};
pub use query::{QueryChoice, Records};
pub use reaction::{Pending, Reaction, Transition, on_enter, on_exit, while_matching};
#[cfg(feature = "guard")]
pub use record::Conflict;
pub use record::{Error, Get, GetMany, MappedLookup, Record, Refused, WithinSelection};
use record::{Row, fetch};
pub use resource::{NamePart, Position, ResourcePart, prefix, suffix};
pub use retention::{Retention, RetentionAction, retains};
pub use route::{DATABASE, Store, Stores, uses_named_stores};
#[cfg(feature = "watch")]
pub use watch::WatchQuery;

use std::any::type_name;
use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

use kor::{AppBuilder, Contribution, Scope, ScopeError, assemble};
use linqr::HasKey;
use linqr::policy::{Policy, RuleError};

/// Choose the models managed by this application.
pub trait Manage {
    /// Supply a fallback for named stores across models.
    fn default_store(self, name: Store) -> Self;

    /// Offer named sources and an optional model preference.
    fn stores<T: Entity>(self, stores: Stores<T>) -> Self;

    /// Combine the model's rules with visible `Policy<T>` contributions once, before any work runs.
    fn manage<T: Entity>(self) -> Self;

    /// Read this model through the selected source, under its own rules.
    fn read_from<T: Entity>(self, source: impl provider::Read + provider::Mapped<T>) -> Self;

    /// Read and write through one binding. The host owns the rules for T.
    fn store<T: Entity>(
        self,
        store: impl provider::Read + provider::Mapped<T> + provider::Write,
    ) -> Self;

    /// Keep the same binding available to the host, for example to check its
    /// schema against the rules assembled during build.
    fn store_shared<T: Entity>(
        self,
        store: Arc<impl provider::Read + provider::Mapped<T> + provider::Write>,
    ) -> Self;
}

// Visible even in a scope captured before build. A public Rules value can
// outlive its host, so require the identity of this private registration.
struct Registration<T>(Arc<()>, PhantomData<fn() -> T>);

/// Borrow the policy assembled for this model as an application input.
/// An independently supplied `Arc<Policy<T>>` remains a different input.
pub struct Rules<T: HasKey> {
    policy: Arc<Policy<T>>,
    registration: Arc<()>,
}

impl<T: HasKey> std::ops::Deref for Rules<T> {
    type Target = Policy<T>;

    fn deref(&self) -> &Self::Target {
        &self.policy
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
    fn read_from<T: Entity>(self, source: impl provider::Read + provider::Mapped<T>) -> Self {
        self.manage::<T>()
            .context(route::Sources::Fixed(Arc::new(record::Source::<T> {
                database: None,
                create: None,
                read: Arc::new(source),
                write: None,
            })))
    }

    #[track_caller]
    fn store<T: Entity>(
        self,
        store: impl provider::Read + provider::Mapped<T> + provider::Write,
    ) -> Self {
        self.store_shared(Arc::new(store))
    }

    #[track_caller]
    fn store_shared<T: Entity>(
        self,
        store: Arc<impl provider::Read + provider::Mapped<T> + provider::Write>,
    ) -> Self {
        self.manage::<T>()
            .context(route::Sources::Fixed(Arc::new(record::Source::<T> {
                database: None,
                create: None,
                read: store.clone(),
                write: Some(store),
            })))
    }

    #[track_caller]
    fn manage<T: Entity>(self) -> Self {
        let registration = Arc::new(());
        retention::install::<T>(container::install::<T>(resource::install(self)))
            .context(Registration::<T>(registration.clone(), PhantomData))
            .with(assemble(move |parts: &[Contribution<'_, Policy<T>>]| {
                let combined = parts
                    .iter()
                    .try_fold(T::model_policy()?, |rules, part| rules.and(part.value))?;
                Ok::<_, RuleError>(Rules {
                    policy: Arc::new(combined),
                    registration: registration.clone(),
                })
            }))
            .context_from::<Rules<T>>()
    }
}

/// Return the actual combined rules, including the empty policy of an
/// explicitly managed model. An absent registration never disables validation.
pub fn rules<T: Entity>() -> Result<Arc<Policy<T>>, AccessError> {
    let scope = Scope::current().map_err(AccessError::Scope)?;
    if scope.is_closed() {
        return Err(AccessError::Scope(ScopeError::Closed));
    }
    let Ok(registration) = Scope::get::<Registration<T>>() else {
        return databases::default_policy::<T>();
    };
    let rules = Scope::get::<Rules<T>>().map_err(|_| AccessError::Unbuilt)?;
    if !Arc::ptr_eq(&registration.0, &rules.registration) {
        return Err(AccessError::ForeignRules(type_name::<T>()));
    }
    Ok(rules.policy.clone())
}

// A scope captured before build has the registration but no assembly results.
fn assembled<T: 'static, A: Send + Sync + 'static>(unbuilt: Error) -> Result<Arc<A>, Error> {
    if Scope::current().map_err(Error::Scope)?.is_closed() {
        return Err(Error::Scope(ScopeError::Closed));
    }
    match Scope::get::<A>() {
        Err(ScopeError::Missing { .. }) if Scope::get::<Registration<T>>().is_ok() => Err(unbuilt),
        result => result.map_err(Error::Scope),
    }
}

/// The caller needs a live application that has registered the model.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AccessError {
    Scope(ScopeError),
    Unmanaged(&'static str),
    NeedsManagement(&'static str),
    InvalidRules(&'static str),
    InvalidMapping(&'static str),
    Unbuilt,
    ForeignRules(&'static str),
}

impl fmt::Display for AccessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Scope(error) => error.fmt(f),
            Self::Unmanaged(model) => write!(
                f,
                "Register {model} with .manage::<{model}>() before building the app."
            ),
            Self::NeedsManagement(model) => write!(
                f,
                "Contributions for {model} need manage::<{model}>() before building the app."
            ),
            Self::InvalidMapping(model) => write!(f, "Invalid storage name for {model}."),
            Self::InvalidRules(model) => {
                write!(f, "Could not assemble the declared rules for {model}.")
            }
            Self::Unbuilt => f.write_str("Build the application before asking for its data rules."),
            Self::ForeignRules(model) => {
                write!(f, "The rules for {model} belong to another registration.")
            }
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
