use kor::{Scope, ScopeError};
use std::marker::PhantomData;

/// A name the host can bind to a destination for new content on model `T`.
pub struct Destination<T> {
    name: &'static str,
    model: PhantomData<fn() -> T>,
}

// Choosing a destination never copies the model.
impl<T> Copy for Destination<T> {}

impl<T> Clone for Destination<T> {
    fn clone(&self) -> Self {
        *self
    }
}

struct Override<T>(Destination<T>);

impl<T: 'static> Destination<T> {
    pub const fn named(name: &'static str) -> Self {
        Self {
            name,
            model: PhantomData,
        }
    }

    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Give related saves a shared preference in the running application.
    /// Each save remains independent.
    pub async fn scope<F: IntoFuture>(&self, work: F) -> Result<F::Output, ScopeError> {
        Scope::current()?.carry(work).with(Override(*self)).await
    }

    /// The nearest temporary choice for this model, if any.
    pub fn scoped() -> Option<&'static str> {
        Scope::get::<Override<T>>().ok().map(|choice| choice.0.name)
    }

    /// A temporary choice takes precedence over the host's default.
    pub fn preferred() -> Option<&'static str> {
        Self::resolve(None)
    }

    pub(super) fn resolve(preference: Option<Self>) -> Option<&'static str> {
        Self::scoped()
            .or_else(|| preference.map(|choice| choice.name))
            .or_else(|| Scope::get::<Self>().ok().map(|choice| choice.name))
    }
}
