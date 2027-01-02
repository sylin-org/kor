use std::any::{Any, TypeId, type_name};
use std::collections::HashMap;
use std::panic::Location;

use super::catalog::{Catalog, Choice};
use super::{Binding, Explanation, Function, Graph, Input, Need, RunError};
use crate::{AppBuilder, CompositionError, Installation, Module};

pub(crate) struct Requirement {
    pub(super) input: Input,
    pub(super) mode: Mode,
    pub(super) origin: &'static Location<'static>,
}

pub(super) enum Mode {
    Required,
    Startup,
    Named(String),
    Deferred,
}

impl Module {
    /// Choose a visible offer relative to this module. An enclosing choice
    /// takes precedence for its subtree.
    #[track_caller]
    pub fn select<T: Any + Send + Sync>(self, path: impl Into<String>) -> Self {
        self.request::<T>(Need::One, Mode::Named(path.into()))
    }

    #[track_caller]
    fn request<T: Any + Send + Sync>(mut self, need: Need, mode: Mode) -> Self {
        self.requirements.push(Requirement {
            input: Input::of::<T>(need),
            mode,
            origin: Location::caller(),
        });
        self
    }

    /// Require one source of `T` when the enclosing app builds.
    #[track_caller]
    pub fn require<T: Any + Send + Sync>(self) -> Self {
        self.request::<T>(Need::One, Mode::Required)
    }

    /// Require at least one source of `T` and check every source.
    #[track_caller]
    pub fn require_all<T: Any + Send + Sync>(self) -> Self {
        self.request::<T>(Need::All, Mode::Required)
    }

    /// Ask the enclosing host to acquire and retain `T` at [`App::start`].
    #[track_caller]
    pub fn on_start<T: Any + Send + Sync>(self) -> Self {
        self.request::<T>(Need::One, Mode::Startup)
    }
}

impl AppBuilder {
    /// Share the selected [assembly](crate::assemble) of `T` as a root fact.
    /// Build requires one fixed, visible assembly and no explicit root
    /// [context](Self::context) of this type. Repeated requests share it.
    ///
    /// [`Scope::get`](crate::Scope::get) sees the result from installation
    /// onward. Scopes captured before build keep their original facts.
    /// Nested facts can shadow it without changing a bound `&T`.
    #[track_caller]
    pub fn context_from<T: Any + Send + Sync>(self) -> Self {
        Self {
            root: self.root.request::<T>(Need::Context, Mode::Required),
            ..self
        }
    }

    /// Check one source of `T` and all its inputs at build time.
    #[track_caller]
    pub fn require<T: Any + Send + Sync>(self) -> Self {
        Self {
            root: self.root.require::<T>(),
            ..self
        }
    }

    /// Check every source of `T`, even when a single source is selected.
    #[track_caller]
    pub fn require_all<T: Any + Send + Sync>(self) -> Self {
        Self {
            root: self.root.require_all::<T>(),
            ..self
        }
    }

    /// Require `T` at build time and retain its chain when [`App::start`] runs.
    #[track_caller]
    pub fn on_start<T: Any + Send + Sync>(self) -> Self {
        Self {
            root: self.root.on_start::<T>(),
            ..self
        }
    }

    /// Require one visible `T` under this named path for all single inputs.
    /// A missing, ambiguous or broken choice fails without trying another branch.
    #[track_caller]
    pub fn select<T: Any + Send + Sync>(self, name: impl Into<String>) -> Self {
        Self {
            root: self.root.request::<T>(Need::One, Mode::Named(name.into())),
            ..self
        }
    }

    /// Require at least one usable named candidate and leave the final
    /// choice to [`App::select`]. A fixed consumer cannot depend on it.
    #[track_caller]
    pub fn defer<T: Any + Send + Sync>(self) -> Self {
        Self {
            root: self.root.request::<T>(Need::One, Mode::Deferred),
            ..self
        }
    }

    /// Consume this composition and publish it only after every fixed
    /// requirement passes. Assemble declarations before installing owners.
    /// Runtime providers remain idle.
    pub fn build(self) -> Result<App, CompositionError> {
        Ok(self.checked()?.install())
    }

    /// Review the resolved choices before any installation callbacks run.
    /// The check runs once outside any active scope, with no runtime observations.
    /// Its error cancels installation. Success installs the same composition.
    pub fn build_if<E: From<CompositionError>>(
        self,
        check: impl FnOnce(&Explanation) -> Result<(), E>,
    ) -> Result<App, E> {
        let app = self.checked()?;
        crate::Scope::within(None, || check(&app.static_explanation()))?;
        Ok(app.install())
    }

    fn checked(mut self) -> Result<App, CompositionError> {
        let setups: Vec<_> = self.values::<crate::Setup>().map(|s| s.0.clone()).collect();
        for setup in setups {
            self = setup(self);
        }
        let mut catalog = Catalog::check(&self)?;
        catalog.assemble(&mut self)?;
        self.built = true;
        Ok(App {
            #[cfg(feature = "watch")]
            listening: false,
            app: self,
            catalog,
            cleanup: Vec::new(),
        })
    }
}

/// A validated application. Use [`App::builder`] for explicit composition.
#[must_use]
pub struct App {
    #[cfg(feature = "watch")]
    listening: bool,
    pub(super) cleanup: Vec<usize>,
    pub(super) app: AppBuilder,
    pub(super) catalog: Catalog,
}

impl App {
    fn install(mut self) -> Self {
        #[cfg(feature = "watch")]
        self.prepare_observation();
        self.install_owners();
        self
    }

    /// Acquire explicit startup requirements together. Success retains their
    /// dependencies until the host drops. Failure releases this attempt and
    /// permits a retry. Starting an already started host does nothing.
    pub fn start(&mut self) -> Result<(), RunError> {
        self.app.admit()?;
        #[cfg(feature = "watch")]
        let listeners = if !self.listening {
            Some(self.listen()?)
        } else {
            None
        };
        if self.app.startup.is_none() && !self.catalog.startup.is_empty() {
            let owner = self
                .app
                .installation_scope(&[])
                .enter(|| Graph::new(&self.app, &self.catalog, &HashMap::new()).start())?;
            self.app.startup = Some(Box::new(owner));
            #[cfg(feature = "watch")]
            self.prepare_observation();
            self.install_startup();
            #[cfg(feature = "watch")]
            self.refresh_capabilities();
        }
        #[cfg(feature = "watch")]
        if let Some(listeners) = listeners {
            self.app
                .installation_scope(&[])
                .retain_reactions(listeners)
                .map_err(|source| self.app.observation_error(&[], None, source))?;
            self.listening = true;
        }
        Ok(())
    }

    /// Check and run a finite call. Temporary values drop before this returns.
    /// The consumer's own result is preserved, including any application error.
    pub fn run<Args, F: Function<Args>>(&self, consumer: F) -> Result<F::Output, RunError> {
        Graph::new(&self.app, &self.catalog, &HashMap::new()).run(consumer)
    }

    /// Original builder holding the declarations. Prefer [`App::installations`]
    /// or [`App::structure`] when inspecting the built app.
    #[doc(hidden)]
    pub fn app(&self) -> &AppBuilder {
        &self.app
    }

    /// Bind a consumer using the fixed choices, without starting it.
    pub fn bind<'a, Args, F>(
        &'a self,
        consumer: F,
    ) -> Result<Binding<'a, F::Output>, CompositionError>
    where
        F: Function<Args> + Send + Sync + 'a,
    {
        Graph::new(&self.app, &self.catalog, &HashMap::new()).call(consumer)
    }

    /// Supply a deferred choice for one binding. The published plan stays unchanged.
    #[track_caller]
    pub fn select<T: Any + Send + Sync>(&self, name: &str) -> Result<Call<'_>, CompositionError> {
        Call {
            plan: self,
            choices: HashMap::new(),
        }
        .select::<T>(name)
    }

    /// Capture validated choices and read current status from managed owners.
    /// For a static inventory that skips status callbacks, use [`App::modules`].
    pub fn capabilities(&self) -> Vec<Capability> {
        self.catalog.facts(&self.app, |_| None)
    }

    /// Join an owner's existing observations to the exact installations.
    /// The callback is explicit. Its results belong to this snapshot only.
    pub fn capabilities_with(
        &self,
        mut observed: impl FnMut(&Installation<'_>) -> Readiness,
    ) -> Vec<Capability> {
        self.catalog.facts(&self.app, |item| Some(observed(item)))
    }
}

/// Call-specific choices for a plan with [deferred inputs](AppBuilder::defer).
#[must_use]
pub struct Call<'a> {
    plan: &'a App,
    choices: HashMap<TypeId, usize>,
}

impl<'a> Call<'a> {
    /// Run one consumer with these choices and release its temporary inputs.
    pub fn run<Args, F: Function<Args>>(self, consumer: F) -> Result<F::Output, RunError> {
        Graph::new(&self.plan.app, &self.plan.catalog, &self.choices).run(consumer)
    }

    /// Choose another deferred input. A call cannot replace a fixed choice.
    #[track_caller]
    pub fn select<T: Any + Send + Sync>(mut self, name: &str) -> Result<Self, CompositionError> {
        self.plan.app.admit()?;
        let catalog = &self.plan.catalog;
        let id = TypeId::of::<T>();
        if !matches!(catalog.choice(None, id), Some(Choice::Deferred)) {
            return Err(CompositionError::NotDeferred(type_name::<T>()));
        }
        if self.choices.contains_key(&id) {
            return Err(CompositionError::AlreadySelected(type_name::<T>()));
        }
        let slot = catalog.named(
            &self.plan.app,
            None,
            Input::of::<T>(Need::One),
            name,
            Location::caller(),
        )?;
        self.choices.insert(id, slot);
        Ok(self)
    }

    /// Check every reachable choice before returning a runnable binding.
    pub fn bind<Args, F>(self, consumer: F) -> Result<Binding<'a, F::Output>, CompositionError>
    where
        F: Function<Args> + Send + Sync + 'a,
    {
        Graph::new(&self.plan.app, &self.plan.catalog, &self.choices).call(consumer)
    }
}

/// Evidence for the declared type, independent of operational readiness.
#[derive(Clone, Copy, Debug, PartialEq, Eq, linqr::Queryable)]
pub enum Support {
    /// There is no source for this deferred input.
    Missing,
    /// A source offers this type. Its dependencies may still be unchecked.
    Offered,
    /// Validation reached this source and checked its dependencies.
    Validated,
}

/// Why an installation participates in the fixed plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, linqr::Queryable)]
pub enum Selection {
    Unselected,
    Unique,
    Explicit,
    All,
    Deferred,
}

/// Observations belong to the resource owner. A successful build implies none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, linqr::Queryable)]
pub enum Readiness {
    Unknown,
    Ready,
    Unavailable,
}

/// One installation or an unresolved requirement. A plan has no caller and
/// supplies no authorization evidence. Type names are diagnostic labels.
#[derive(Clone, Debug, PartialEq, Eq, linqr::Queryable)]
pub struct Capability {
    /// Opaque installation number within this plan. A deferred request has none.
    pub id: Option<usize>,
    pub rust_type: String,
    pub path: Option<Vec<usize>>,
    pub name: Option<String>,
    /// Name of the root child containing this offer, if any.
    pub branch: Option<String>,
    /// Exact structural address when every segment is named. Locality still applies.
    pub address: Option<String>,
    /// Visibility at the declaration and the effective enclosing boundary.
    pub visibility: crate::Visibility,
    pub visible_within: Vec<usize>,
    pub setting_key: Option<String>,
    /// Contributor that can supply this key when its input is present.
    pub setting_supplier: Option<usize>,
    pub setting_source: Option<super::SettingOrigin>,
    pub setting_line: Option<usize>,
    pub pinned_at: Option<String>,
    pub origin: String,
    pub support: Support,
    pub selection: Selection,
    /// Declaration site of an explicit choice, if any.
    pub selected_at: Option<String>,
    /// At least one fixed consumer requires this input without allowing absence.
    pub required: bool,
    /// This selected assembly is shared as a root fact via `context_from`.
    /// A nested operation may still supply its own value of that type.
    pub context: bool,
    /// An explicit startup obligation. This says nothing about readiness.
    pub startup: bool,
    /// A provider result currently held by the host, including prerequisites.
    pub retained: bool,
    /// True even when this source was also selected for a single input.
    pub all: bool,
    /// Latest lifetime observation, when a lifecycle owner participates.
    pub phase: Option<crate::Phase>,
    pub leases: usize,
    pub readiness: Readiness,
}

#[cfg(feature = "watch")]
#[linqr::rules]
impl Capability {
    /// Positive evidence of service. Unknown readiness satisfies neither rule.
    pub fn available(&self) -> bool {
        self.readiness == Readiness::Ready
    }

    pub fn unavailable(&self) -> bool {
        self.readiness == Readiness::Unavailable
    }
}
