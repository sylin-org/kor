#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use std::any::type_name;
use std::fmt;
use std::sync::{Arc, OnceLock};

use kor::{AppBuilder, Contribution, Scope, ScopeError, assemble};
use linqr::HasKey;
use linqr::policy::{Policy, RuleError};

/// Choose the models managed by this application.
pub trait Manage {
    /// Combine the visible `Policy<T>` declarations once, before any work runs.
    fn manage<T: HasKey>(self) -> Self;
}

// A build creates a fresh slot for each registration. The assembly supplies
// the same immutable policy to both constructor inputs and running scopes.
struct Binding<T: HasKey>(Arc<OnceLock<Arc<Policy<T>>>>);

impl Manage for AppBuilder {
    #[track_caller]
    fn manage<T: HasKey>(self) -> Self {
        let binding = Arc::new(OnceLock::new());
        self.context(Binding::<T>(binding.clone()))
            .with(assemble(move |parts: &[Contribution<'_, Policy<T>>]| {
                let combined = parts
                    .iter()
                    .try_fold(Policy::new(), |rules, part| rules.and(part.value))?;
                let rules = Arc::new(combined);
                assert!(binding.set(rules.clone()).is_ok(), "assembled twice");
                Ok::<_, RuleError>(rules)
            }))
            .require::<Arc<Policy<T>>>()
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
