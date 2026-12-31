//! Several typed projections of one installation, each offered through the
//! usual function binder. The shared owner belongs to the installation.
use std::any::TypeId;
use std::sync::{Arc, OnceLock};

use crate::lifecycle::{HeldValue, Inspect, Owner, inspect};
use crate::{
    App, Lifecycle, Module, Phase, ResourceChange, ResourceEvidence, RunError, Status, managed,
    provide,
};

impl App {
    /// Ask for a shared role, for example `app.role::<dyn Health>()?.healthy()`.
    /// Uses the same choices and admission checks as [`App::run`].
    pub fn role<R: ?Sized + Send + Sync + 'static>(&self) -> Result<Arc<R>, RunError> {
        self.run(Arc::<R>::clone)
    }
}

/// Publish several roles of one contributor as a `pub fn module() -> Module`.
///
/// Each role must be usable as a `Send + Sync` trait object. Use [`App::role`]
/// or take `&Arc<dyn Role>` in a function. First use constructs the owner in
/// its installation scope. Other roles and later calls share that instance.
/// A second installation has its own instance.
///
/// ```
/// use kor::App;
/// use std::sync::atomic::{AtomicUsize, Ordering};
///
/// trait Record: Send + Sync { fn record(&self); }
/// trait Total: Send + Sync { fn total(&self) -> usize; }
/// struct Counter(AtomicUsize);
///
/// kor::module! {
///     Counter(AtomicUsize::new(0));
///     impl Record for Counter {
///         fn record(&self) { self.0.fetch_add(1, Ordering::Relaxed); }
///     }
///     impl Total for Counter {
///         fn total(&self) -> usize { self.0.load(Ordering::Relaxed) }
///     }
/// }
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let app = App::builder().with(module()).build()?;
/// app.role::<dyn Record>()?.record();
/// assert_eq!(app.role::<dyn Total>()?.total(), 1);
/// # Ok(())
/// # }
/// ```
///
/// Optionally put `descriptor = DESCRIPTION;` before the constructor.
/// Write `from Counter::new;` to let the host supply the constructor's borrowed
/// inputs. Build checks those inputs even when no role has been requested.
/// Use `managed Counter::new();` or `managed from Counter::new;` for [`Lifecycle`].
/// The host then forwards observations and shutdown to the initialized owner.
/// A cloned role can outlive the application. The contributor decides how
/// operations on that handle behave after shutdown.
#[macro_export]
macro_rules! module {
    (descriptor = $description:expr; $($rest:tt)+) => {
        $crate::module!(@owner [$description] $($rest)+);
    };
    (@owner $descriptor:tt managed from $make:expr; $($roles:tt)+) => {
        $crate::module!(@emit $descriptor managed $make; $($roles)+);
    };
    (@owner $descriptor:tt from $make:expr; $($roles:tt)+) => {
        $crate::module!(@emit $descriptor plain $make; $($roles)+);
    };
    (@owner $descriptor:tt managed $make:expr; $($roles:tt)+) => {
        $crate::module!(@emit $descriptor managed || $make; $($roles)+);
    };
    (@owner $descriptor:tt $make:expr; $($roles:tt)+) => {
        $crate::module!(@emit $descriptor plain || $make; $($roles)+);
    };
    (@emit [$($descriptor:expr)?] $kind:ident $make:expr;
        $(impl $($role:ident)::+ for $target:ty { $($body:tt)* })+
    ) => {
        $(impl $($role)::+ for $target { $($body)* })+

        /// Declare the contributor's roles without constructing the owner.
        pub fn module() -> $crate::Module {
            $crate::roles::Roles::$kind($make)
                $(.offer(|value: ::std::sync::Arc<$target>|
                    -> ::std::sync::Arc<dyn $($role)::+> { value }))+
                .finish()
                .package($crate::package!())
                $(.describe($descriptor))?
        }
    };
    ($first:ident $($rest:tt)+) => {
        $crate::module!(@owner [] $first $($rest)+);
    };
    ($make:expr; $($roles:tt)+) => {
        $crate::module!(@owner [] $make; $($roles)+);
    };
}

// A role must always project its *own* owner, even when a copy of this
// contributor is nested inside itself. Resolving T by type would allow
// another installation to compete for this private connection.
pub struct Roles<T> {
    module: Module,
    owner: Arc<Instance<T>>,
    constructor: crate::Provider,
}

// A startup attempt may project roles before all its other roots succeed.
// Only a completed attempt may publish that shared instance to the host.
pub(crate) trait Cache: Send + Sync {
    fn current(&self) -> Option<HeldValue>;
    fn publish(&self, value: &HeldValue);
}

struct Instance<T> {
    inspect: Option<Inspect>,
    value: OnceLock<Arc<T>>,
}

impl<T: Send + Sync + 'static> Cache for Instance<T> {
    fn current(&self) -> Option<HeldValue> {
        self.value.get().cloned().map(HeldValue::new)
    }

    fn publish(&self, value: &HeldValue) {
        self.value.get_or_init(|| {
            value
                .as_ref()
                .downcast_ref::<Arc<T>>()
                .expect("constructor paired with its own instance")
                .clone()
        });
    }
}

impl<T: Send + Sync + 'static> Roles<T> {
    fn new<Args, F>(make: F, inspect: Option<Inspect>) -> Self
    where
        F: crate::Function<Args, Output = T> + Send + Sync + 'static,
    {
        let owner = Arc::new(Instance {
            inspect,
            value: OnceLock::new(),
        });
        let constructor = crate::Provider::constructor(make, owner.clone(), inspect);
        Self {
            module: Module::new(),
            owner,
            constructor,
        }
    }

    pub fn plain<Args, F>(make: F) -> Self
    where
        F: crate::Function<Args, Output = T> + Send + Sync + 'static,
    {
        Self::new(make, None)
    }

    pub fn managed<Args, F>(make: F) -> Self
    where
        T: Lifecycle,
        F: crate::Function<Args, Output = T> + Send + Sync + 'static,
    {
        Self::new(make, Some(inspect::<T>))
    }

    pub fn offer<R: ?Sized + Send + Sync + 'static>(
        mut self,
        project: fn(Arc<T>) -> Arc<R>,
    ) -> Self {
        let mut provider = provide(move |value: &Arc<T>| project(value.clone()));
        provider.project_from(TypeId::of::<Arc<Instance<T>>>());
        self.module = self.module.with(provider);
        self
    }

    #[track_caller]
    pub fn finish(self) -> Module {
        let mut owner = managed(self.owner);
        owner.constructor = Some(Box::new(self.constructor));
        self.module.local(owner)
    }
}

impl<T: Send + Sync + 'static> Instance<T> {
    fn active(&self) -> Option<&dyn Owner> {
        Some((self.inspect?)(self.value.get()?.as_ref()))
    }
}

impl<T: Send + Sync + 'static> Lifecycle for Arc<Instance<T>> {
    fn status(&self) -> Status {
        self.active().map_or_else(Status::default, Owner::observe)
    }

    fn evidence(&self) -> Option<ResourceEvidence> {
        // A role can outlive the host. The fallback describes the host's
        // instance lifetime, never service readiness or external Arc counts.
        if self.value.get().is_none() {
            return Some(ResourceEvidence::default());
        }
        self.active()
            .and_then(Owner::evidence)
            .or(Some(ResourceEvidence {
                phase: Phase::Open,
                last_change: Some(ResourceChange::Initialized),
                ..ResourceEvidence::default()
            }))
    }

    async fn shutdown(&self) {
        if let Some(owner) = self.active() {
            owner.close().await;
        }
    }
}
