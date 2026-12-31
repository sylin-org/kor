//! Independent consumers can share the identity of a subject's scope.
//! The contributor supplies meaning. Each consumer decides how to use the key.
use crate::{AppBuilder, Contribution, Scope, ScopeError, assemble};
use std::{fmt, marker::PhantomData, sync::Arc};

/// Require one named fact for work on T. Use a stable name and a stable
/// identity for the value. Consumers may persist both across restarts.
pub struct ScopeKey<T> {
    name: &'static str,
    resolve: Arc<dyn Fn() -> Result<String, ScopeError> + Send + Sync>,
    subject: PhantomData<fn() -> T>,
}

impl<T> ScopeKey<T> {
    /// Read the fact from the operation that actually asks for a key.
    pub fn new<F: Send + Sync + 'static>(
        name: &'static str,
        identify: impl Fn(&F) -> String + Send + Sync + 'static,
    ) -> Self {
        Self {
            name,
            resolve: Arc::new(move || Scope::get::<F>().map(|fact| identify(&fact))),
            subject: PhantomData,
        }
    }
}

/// The requirements visible at one consumer's installation.
pub struct ScopeKeys<T>(Vec<ScopeKey<T>>);

impl<T> ScopeKeys<T> {
    /// Combine literal declarations without looking up any current value.
    /// The same keys have the same order in every installation.
    pub fn collect(parts: &[Contribution<'_, ScopeKey<T>>]) -> Result<Self, InvalidScopeKey> {
        let mut keys = Vec::with_capacity(parts.len());
        for part in parts {
            let key = part.value;
            if key.name.is_empty() {
                return Err(InvalidScopeKey(key.name));
            }
            keys.push(ScopeKey {
                name: key.name,
                resolve: key.resolve.clone(),
                subject: PhantomData,
            });
        }
        keys.sort_unstable_by_key(|k| k.name);
        if let Some(pair) = keys.windows(2).find(|p| p[0].name == p[1].name) {
            return Err(InvalidScopeKey(pair[0].name));
        }
        Ok(Self(keys))
    }

    /// Available before work begins, for example when checking a mapping.
    pub fn names(&self) -> impl ExactSizeIterator<Item = &'static str> + '_ {
        self.0.iter().map(|k| k.name)
    }

    /// Resolve the complete identity or report the missing fact.
    pub fn current(&self) -> Result<Vec<(&'static str, String)>, ScopeError> {
        if Scope::current()?.is_closed() {
            return Err(ScopeError::Closed);
        }
        self.0
            .iter()
            .map(|key| Ok((key.name, (key.resolve)()?)))
            .collect()
    }
}

/// A subject needs a distinct name for each of its scope keys.
#[derive(Debug)]
pub struct InvalidScopeKey(pub &'static str);

impl fmt::Display for InvalidScopeKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return f.write_str("Give the scope key a stable name.");
        }
        write!(
            f,
            "More than one contributor declared the scope key {:?}.",
            self.0
        )
    }
}

impl std::error::Error for InvalidScopeKey {}

// Consumers at the host root see the same declarations. Keep this slot
// private so an unrelated supplied value cannot change a checked set.
struct Bound<T>(Arc<std::sync::OnceLock<Arc<ScopeKeys<T>>>>);

impl AppBuilder {
    /// Use the host's keys for work on T. Independent consumers of the same
    /// subject share one assembly. Only literal ScopeKey declarations count.
    pub fn use_scope_keys<T: 'static>(self) -> Self {
        if self.root.facts.iter().any(|fact| fact.is::<Bound<T>>()) {
            return self;
        }
        let binding = Arc::new(std::sync::OnceLock::new());
        self.context(Bound::<T>(binding.clone())).with(assemble(
            move |parts: &[Contribution<'_, ScopeKey<T>>]| {
                let keys = Arc::new(ScopeKeys::collect(parts)?);
                assert!(binding.set(keys.clone()).is_ok(), "assembled twice");
                Ok::<_, InvalidScopeKey>(keys)
            },
        ))
    }
}

/// Read the declarations assembled for this subject by the running host.
/// An explicitly participating consumer may have zero declarations.
/// Missing participation never means an empty set.
pub fn scope_keys<T: 'static>() -> Result<Arc<ScopeKeys<T>>, ScopeError> {
    if Scope::current()?.is_closed() {
        return Err(ScopeError::Closed);
    }
    let keys = Scope::get::<Bound<T>>()?;
    keys.0.get().cloned().ok_or(ScopeError::Missing {
        input: std::any::type_name::<ScopeKeys<T>>(),
    })
}
