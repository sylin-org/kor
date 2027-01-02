//! One declared input. Pure projections follow the lifetime of the supplying fact.
use super::{Fact, Scope, ScopeError};
use std::any::{Any, TypeId, type_name};
use std::sync::{Arc, Mutex, OnceLock};

type Project = dyn Fn(&Fact) -> Fact + Send + Sync;

/// Read one fact for a contribution. A snapshot is evaluated on first demand
/// and shared by children that still use the same fact. The function may use
/// only its argument and immutable captures. Use [live](Self::live) for a
/// reading that can change during the operation.
#[must_use]
pub struct ScopeInput<T> {
    pub(crate) input: TypeId,
    pub(crate) name: &'static str,
    project: Arc<Project>,
    live: bool,
    output: std::marker::PhantomData<fn() -> T>,
}

impl<T> Clone for ScopeInput<T> {
    fn clone(&self) -> Self {
        Self {
            project: self.project.clone(),
            ..*self
        }
    }
}

impl<T: Any + Send + Sync> ScopeInput<T> {
    pub fn new<I: Any + Send + Sync>(read: impl Fn(&I) -> T + Send + Sync + 'static) -> Self {
        Self {
            input: TypeId::of::<I>(),
            name: type_name::<I>(),
            project: Arc::new(move |fact| {
                Arc::new(read(fact.downcast_ref().expect("matched input type")))
            }),
            live: false,
            output: std::marker::PhantomData,
        }
    }

    /// Re-evaluate on every read, for example to sample a changing gauge.
    pub fn live(mut self) -> Self {
        self.live = true;
        self
    }

    pub fn read(&self) -> Result<Arc<T>, ScopeError> {
        self.in_scope(&Scope::current()?)
    }

    pub(crate) fn in_scope(&self, scope: &Scope) -> Result<Arc<T>, ScopeError> {
        let (frame, fact) = scope
            .frame
            .find(self.input)
            .ok_or(ScopeError::Missing { input: self.name })?;
        let value = if self.live {
            (self.project)(fact)
        } else {
            frame
                .values
                .get_or_init(Default::default)
                .read(&self.project, fact)
        };
        Ok(value.downcast().expect("projection output type"))
    }
}

type Slot = (Arc<Project>, Arc<OnceLock<Fact>>);

#[derive(Default)]
pub(super) struct Values(Mutex<Vec<Slot>>);

impl Values {
    fn read(&self, project: &Arc<Project>, input: &Fact) -> Fact {
        let value = {
            let mut slots = self.0.lock().unwrap();
            if let Some((_, value)) = slots.iter().find(|(key, _)| Arc::ptr_eq(key, project)) {
                value.clone()
            } else {
                let value = Arc::new(OnceLock::new());
                slots.push((project.clone(), value.clone()));
                value
            }
        };
        // No lock or ambient context is held across contributor code.
        value
            .get_or_init(|| Scope::within(None, || project(input)))
            .clone()
    }
}
