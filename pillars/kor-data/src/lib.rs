#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

#[cfg(feature = "blob")]
pub mod blob;
mod limit;
pub mod provider;
mod query;
mod reaction;
mod record;
#[cfg(feature = "watch")]
mod watch;

#[cfg(feature = "blob")]
pub use blob::{Blob, Destination};
pub use kor::Entity;
pub use limit::{CountLimit, LimitError};
pub use query::Records;
pub use reaction::{Pending, Reaction, Transition, on_enter, on_exit, while_matching};
pub use record::{Error, FindMany, Record, Refused, Tenant, Tracked};
use record::{Row, fetch};
#[cfg(feature = "watch")]
pub use watch::WatchQuery;

use std::any::type_name;
use std::fmt;
use std::sync::{Arc, OnceLock};

use kor::{AppBuilder, Contribution, Module, Provider, Scope, ScopeError, assemble, provide};
use linqr::HasKey;
use linqr::policy::Policy;

/// Declare that an operation saves `T`. The host checks for one writable
/// store when it builds, without running the operation or opening a connection.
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

// Keep the input private. Only store() can offer the writer used by Record::save.
// A factory that promises a future writer must not satisfy a fixed requirement.
struct Writer<T: HasKey>(Arc<dyn provider::Write<T>>);

/// Choose the models managed by this application.
pub trait Manage {
    /// Combine the visible `Policy<T>` declarations once, before any work runs.
    fn manage<T: HasKey>(self) -> Self;

    /// Read this model through the selected source, under its own rules.
    fn read_from<T: HasKey>(self, source: impl provider::Read<T>) -> Self;

    /// Read and write through one binding. The host owns the rules for T.
    fn store<T: HasKey>(self, store: impl provider::Read<T> + provider::Write<T>) -> Self;

    /// Keep the same binding available to the host, for example to check its
    /// schema against the rules assembled during build.
    fn store_shared<T: HasKey>(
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
    fn read_from<T: HasKey>(self, source: impl provider::Read<T>) -> Self {
        self.manage::<T>().context(record::Source::<T> {
            read: Arc::new(source),
            write: None,
        })
    }

    #[track_caller]
    fn store<T: HasKey>(self, store: impl provider::Read<T> + provider::Write<T>) -> Self {
        self.store_shared(Arc::new(store))
    }

    #[track_caller]
    fn store_shared<T: HasKey>(
        self,
        store: Arc<impl provider::Read<T> + provider::Write<T>>,
    ) -> Self {
        let writer = Writer::<T>(store.clone());
        self.manage::<T>()
            .context(record::Source::<T> {
                read: store,
                write: Some(writer.0.clone()),
            })
            .with(writer)
    }

    #[track_caller]
    fn manage<T: HasKey>(self) -> Self {
        // Fixed consumers get to report ambiguous inputs first. Assembly
        // still rejects duplicate registrations without any consumers.
        let duplicate = self.values::<Binding<T>>().next().is_some();
        let binding = Arc::new(OnceLock::new());
        self.context(Binding::<T>(binding.clone()))
            .with(Binding::<T>(binding.clone()))
            .with(assemble(move |parts: &[Contribution<'_, Policy<T>>]| {
                if duplicate {
                    return Err(format!("Register {} only once per host.", type_name::<T>()).into());
                }
                let combined = parts
                    .iter()
                    .try_fold(Policy::new(), |rules, part| rules.and(part.value))?;
                let rules = Arc::new(combined);
                assert!(binding.set(rules.clone()).is_ok(), "assembled twice");
                Ok::<_, Box<dyn std::error::Error + Send + Sync>>(Rules(rules))
            }))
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
