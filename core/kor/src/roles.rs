//! Several typed projections of one installation, each offered through the
//! usual function binder. The shared owner belongs to the installation.
use std::any::TypeId;
use std::sync::{Arc, OnceLock};

use crate::lifecycle::{Inspect, Owner, inspect};
use crate::{
    App, Lifecycle, Module, Phase, ResourceChange, ResourceEvidence, RunError, Scope, Status,
    managed, provide,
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
/// Write `managed Counter::new();` for an owner implementing [`Lifecycle`].
/// The host then forwards observations and shutdown to the initialized owner.
/// A cloned role can outlive the application. The contributor decides how
/// operations on that handle behave after shutdown.
#[macro_export]
macro_rules! module {
    (descriptor = $description:expr; $($rest:tt)+) => {
        $crate::module!(@owner [$description] $($rest)+);
    };
    (@owner $descriptor:tt managed $make:expr; $($roles:tt)+) => {
        $crate::module!(@emit $descriptor managed $make; $($roles)+);
    };
    (@owner $descriptor:tt $make:expr; $($roles:tt)+) => {
        $crate::module!(@emit $descriptor plain $make; $($roles)+);
    };
    (@emit [$($descriptor:expr)?] $kind:ident $make:expr;
        $(impl $($role:ident)::+ for $target:ty { $($body:tt)* })+
    ) => {
        $(impl $($role)::+ for $target { $($body)* })+

        /// Declare the contributor's roles without constructing the owner.
        pub fn module() -> $crate::Module {
            $crate::roles::Roles::$kind(|| $make)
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
}

struct Instance<T> {
    make: fn() -> T,
    inspect: Option<Inspect>,
    scope: OnceLock<Scope>,
    value: OnceLock<Arc<T>>,
}

impl<T: Send + Sync + 'static> Roles<T> {
    fn new(make: fn() -> T, inspect: Option<Inspect>) -> Self {
        Self {
            module: Module::new(),
            owner: Arc::new(Instance {
                make,
                inspect,
                scope: OnceLock::new(),
                value: OnceLock::new(),
            }),
        }
    }

    pub fn plain(make: fn() -> T) -> Self {
        Self::new(make, None)
    }

    pub fn managed(make: fn() -> T) -> Self
    where
        T: Lifecycle,
    {
        Self::new(make, Some(inspect::<T>))
    }

    pub fn offer<R: ?Sized + Send + Sync + 'static>(
        mut self,
        project: fn(Arc<T>) -> Arc<R>,
    ) -> Self {
        let owner = self.owner.clone();
        let mut provider = provide(move || project(owner.get()));
        provider.role_owner = Some(TypeId::of::<Arc<Instance<T>>>());
        self.module = self.module.with(provider);
        self
    }

    pub fn finish(self) -> Module {
        self.module.local(managed(self.owner))
    }
}

impl<T: Send + Sync + 'static> Instance<T> {
    fn get(&self) -> Arc<T> {
        let scope = self.scope.get().expect("role binding requires a host");
        self.value
            .get_or_init(|| {
                scope.enter(|| {
                    let value = Arc::new((self.make)());
                    if let Some(inspect) = self.inspect {
                        inspect(value.as_ref()).attach(scope.clone());
                    }
                    value
                })
            })
            .clone()
    }

    fn active(&self) -> Option<&dyn Owner> {
        Some((self.inspect?)(self.value.get()?.as_ref()))
    }
}

impl<T: Send + Sync + 'static> Lifecycle for Arc<Instance<T>> {
    fn installed(&self, scope: Scope) {
        assert!(self.scope.set(scope).is_ok(), "role owner installed twice");
    }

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
