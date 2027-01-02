#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use std::any::Any;

/// The LinqR API used by KoR's domain attributes and their generated code.
pub use linqr;

/// Query an installation snapshot using LinqR's collection operations.
pub use linqr::prelude::LinqSource;

/// A result that can be decoded without carrying an entity observation.
/// Scalar columns and named views opt in. An entity does not become a
/// detached value just because a query operator dropped its identity.
pub trait Projection: linqr::FromRow {}

impl<T: linqr::ColumnType> Projection for T {}

/// The fields the author declared, including any excluded from queries.
/// A store must account for those fields before it offers a complete edit.
pub trait Entity: linqr::HasKey {
    const DECLARED_FIELDS: &'static [&'static str];

    /// Build just the invariants declared by this model, before an app
    /// combines them with rules from independent contributors.
    #[cfg(feature = "policy")]
    fn model_policy() -> Result<linqr::policy::Policy<Self>, linqr::policy::RuleError> {
        Ok(linqr::policy::Policy::new())
    }

    /// Whether a field or one of its parents carries `#[protected]`. Use
    /// Rust field names, including those of embedded values. Empty and
    /// unknown paths return false. This hint grants or denies no access.
    fn is_protected(_path: &[&str]) -> bool {
        false
    }

    /// Declared leaf paths in author order. A persistence mapping can check
    /// completeness even when a value contains a non-queryable field.
    fn declared_paths() -> Vec<Vec<&'static str>> {
        Self::DECLARED_FIELDS
            .iter()
            .map(|name| vec![*name])
            .collect()
    }
}

mod compose;
#[cfg(feature = "entity")]
mod identity;
#[cfg(feature = "entity")]
pub use identity::{__fresh_id, GeneratedIdentity, Id, RetryIds};
#[cfg(feature = "entity")]
pub use macros::{entity, value, view};
#[cfg(feature = "entity")]
#[doc(hidden)]
pub mod declared;

/// Common imports for a domain declaration and its collection queries.
#[cfg(feature = "entity")]
pub mod prelude {
    pub use crate::{Entity, Id, LinqSource, entity, new, value, view};
    pub use linqr::{HasKey, Queryable};
}
mod error;
mod inventory;
#[cfg(feature = "launcher")]
mod launcher;
mod lifecycle;
mod module;
#[cfg(feature = "report")]
pub mod report;
#[doc(hidden)]
pub mod roles;
mod scope;
mod settings;
mod shared;
#[cfg(feature = "watch")]
pub mod watch;

/// Answers to [`App::explain`], [`App::of`], [`App::if_removed`] and inventory queries.
pub mod explain {
    pub use crate::compose::{
        Dependency, Explained, Explanation, Impact, Removal, RequirementInfo, Selection,
        SettingOrigin, Subject, Support,
    };
    pub use crate::inventory::{InstallationInfo, ModuleInfo, Participation};
}

pub use compose::{
    App, Binding, Call, Capability, Contribution, Declarations, Demand, Function, Provider,
    Readiness, RunError, acquire, assemble, managed_by, provide,
};
pub use error::CompositionError;
pub use inventory::ModuleDescriptor;
#[cfg(feature = "discovery")]
#[doc(hidden)]
pub use macros::app as __app;
#[cfg(feature = "watch")]
pub use watch::{Access, Events, Source, WatchClock, WatchError};

#[cfg(feature = "watch")]
use compose::{RequirementInfo, Subject};
use inventory::{InstallationInfo, ModuleInfo};
#[cfg(feature = "watch")]
use watch::Listener;

/// A direct library may re-export this as `module` to opt out of installation.
pub fn library() -> Library {
    Library
}

pub struct Library;
#[doc(hidden)]
pub trait Discovery {
    fn discover(self) -> Option<Module>;
}
impl<T: Into<Module>> Discovery for T {
    fn discover(self) -> Option<Module> {
        Some(self.into())
    }
}
impl Discovery for Library {
    fn discover(self) -> Option<Module> {
        None
    }
}

/// Compose the active direct Cargo contributors for this package.
/// Direct keys are installed in sorted order. Returns a `Result<AppBuilder, CompositionError>` so the host can supply
/// additional modules or selections before building. An exclusion such as
/// `app!(without = ["vendor-kor-mail"])` applies only to this invocation.
///
/// A library may re-export [`library`] as `module` when it offers no installation.
/// `app!(using = [setup])` applies `setup.install(app)` after discovery.
#[cfg(feature = "discovery")]
#[macro_export]
macro_rules! app {
    // Forward each expression as a single token tree, including commas in type arguments.
    ($($name:ident = [$($value:expr),* $(,)?]),* $(,)?) => {
        $crate::__app!($crate; $($name = [$($value),*]),*)
            .map(|app| app.describe($crate::package!()))
    };
}
/// F4 name for a validated application. Prefer [`App`].
#[doc(hidden)]
pub use App as Plan;
#[cfg(feature = "launcher")]
#[doc(hidden)]
pub use launcher::__launch;
pub use lifecycle::{
    Lifecycle, Managed, Phase, ResourceChange, ResourceEvidence, ShutdownTimeout, Status, managed,
};
pub use module::{Module, Setup, Visibility};
pub use scope::{Scope, ScopeError, ScopeInput, Scoped};
pub use settings::{
    Deployment, Resolved, Setting, SettingError, SettingOffer, SettingOverride, SettingSource,
};
pub use shared::{Lease, LeaseError, Shared};

/// The composition and root scope of one application before validation.
///
/// Creating a host starts no work. A borrow from one app never consults another.
#[derive(Default)]
#[must_use]
pub struct AppBuilder {
    host: scope::Host,
    built: bool,
    // Drop operational values before the declarations they depend on.
    startup: Option<Box<compose::Startup>>,
    root: Module,
}

impl App {
    /// Compose a new application with an independent root.
    pub fn builder() -> AppBuilder {
        AppBuilder::new()
    }

    /// Original constructor spelling, retained for existing compositions.
    #[doc(hidden)]
    #[allow(clippy::new_ret_no_self)]
    pub fn new() -> AppBuilder {
        Self::builder()
    }

    /// Inspect the original declarations, including local contributions.
    pub fn installations(&self) -> impl Iterator<Item = Installation<'_>> {
        self.app().installations()
    }

    /// Take a detached snapshot of every group and individual value.
    pub fn structure(&self) -> Vec<InstallationInfo> {
        self.app().structure()
    }
}

impl AppBuilder {
    fn admit(&self) -> Result<(), CompositionError> {
        if self.host.closed() {
            Err(CompositionError::Closed)
        } else {
            Ok(())
        }
    }

    /// Create an independent, empty root.
    pub fn new() -> Self {
        Self::default()
    }

    /// Install an owned value, [`Module`] or [provider](provide) under this app's root.
    #[track_caller]
    pub fn with(self, child: impl Any + Send + Sync) -> Self {
        Self {
            root: self.root.with(child),
            ..self
        }
    }

    /// Install several direct children in iteration order.
    #[track_caller]
    pub fn with_all(self, children: impl IntoIterator<Item = impl Any + Send + Sync>) -> Self {
        Self {
            root: self.root.with_all(children),
            ..self
        }
    }

    /// Install a named child. Names are unique within this root.
    #[track_caller]
    pub fn with_named(
        self,
        name: impl Into<String>,
        child: impl Any + Send + Sync,
    ) -> Result<Self, CompositionError> {
        Ok(Self {
            root: self.root.with_named(name, child)?,
            ..self
        })
    }

    /// Borrow the only value of this type visible to the root.
    pub fn get<T: Any + Send + Sync>(&self) -> Result<&T, CompositionError> {
        self.root.get()
    }

    /// Borrow a direct child of this root by its exact name.
    pub fn named<T: Any + Send + Sync>(&self, name: &str) -> Result<&T, CompositionError> {
        self.root.named(name)
    }

    /// Borrow all values of this type visible to the root in declaration order.
    ///
    /// A borrow cannot outlive its host.
    ///
    /// ```compile_fail,E0505
    /// use kor::App;
    /// let app = App::builder().with(String::from("invoice"));
    /// let text = app.values::<String>().next().unwrap();
    /// drop(app);
    /// println!("{text}");
    /// ```
    pub fn values<T: Any + Send + Sync>(&self) -> impl Iterator<Item = &T> {
        self.root.visible()
    }

    /// Visit each installed group and value, parents before their children.
    /// Includes local contributions and their descendants. The host itself is excluded.
    pub fn installations(&self) -> impl Iterator<Item = Installation<'_>> {
        self.root.walk(true, |declaration, path| {
            Some(Installation {
                scope: self,
                declaration,
                path: path.to_vec(),
            })
        })
    }

    /// Describe this app's installations without copying their values.
    ///
    /// The snapshot is independent of the app. Bind it to a variable before
    /// keeping a query that borrows it.
    pub fn structure(&self) -> Vec<InstallationInfo> {
        self.installations()
            .map(|item| InstallationInfo {
                name: item.name().map(str::to_owned),
                visibility: item.visibility(),
                rust_type: item.declaration.rust_type.to_owned(),
                depth: item.path.len(),
                path: item.path,
            })
            .collect()
    }
}

/// A contribution borrowed from a specific place in an app.
///
/// Only the host can associate a contribution with a path and scope.
#[derive(Clone)]
pub struct Installation<'app> {
    scope: &'app AppBuilder,
    declaration: &'app module::Declaration,
    path: Vec<usize>,
}

impl<'app> Installation<'app> {
    /// The enclosing app. Grouping modules never establishes a new scope.
    pub fn scope(&self) -> &'app AppBuilder {
        self.scope
    }

    /// Zero-based child positions from the root, local to this composition.
    pub fn path(&self) -> &[usize] {
        &self.path
    }

    /// The explicit name given by the parent, if any.
    pub fn name(&self) -> Option<&'app str> {
        self.declaration.name.as_deref()
    }

    /// Visibility declared by the parent. A local ancestor can also limit discovery.
    pub fn visibility(&self) -> Visibility {
        self.declaration.visibility
    }

    /// The call site that placed this contribution in its parent.
    pub fn origin(&self) -> &'static std::panic::Location<'static> {
        self.declaration.origin
    }

    /// Borrow this contribution if it has the requested type.
    pub fn value<T: Any + Send + Sync>(&self) -> Option<&'app T> {
        self.declaration.value.downcast_ref()
    }
}
