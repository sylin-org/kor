use std::any::{Any, TypeId, type_name};
use std::collections::HashMap;

use crate::lifecycle::{HeldValue, Value};
use crate::{AppBuilder, CompositionError, Installation};

mod assembly;
pub use assembly::{Contribution, Declarations, assemble};
mod catalog;
mod demand;
mod explain;
pub use explain::{Explained, Explanation, Impact};
mod lifecycle;
mod questions;
pub use questions::{Removal, RequirementInfo, SettingOrigin, Subject};
mod plan;
mod signature;
use catalog::{Catalog, Choice, Scope};
pub(crate) use demand::Startup;
pub use demand::{Demand, RunError, acquire};
use demand::{Factory, Values};
pub(crate) use plan::Requirement;
pub use plan::{App, Call, Capability, Readiness, Selection, Support};
pub use signature::Function;
use signature::{Input, Need};

/// A function offered as a source of one owned result. Install it with
/// [`AppBuilder::with`] or [`Module::with`](crate::Module::with).
#[must_use]
pub struct Provider {
    lifecycle: Option<crate::lifecycle::Inspect>,
    // The private instance captured by a projection belongs to this module.
    role_owner: Option<TypeId>,
    output: Input,
    inputs: Vec<Input>,
    make: Factory,
}

/// Offer a function without invoking it. Its borrowed arguments describe the
/// inputs. An `Option<&T>` allows the absence of `T`. A `Vec<&T>` needs
/// every matching installation and at least one match.
///
/// Providers must accept short borrows. They cannot keep a reference to a
/// temporary input or require the host to live forever.
///
/// ```compile_fail
/// use kor::provide;
/// fn keep(text: &'static String) -> &'static str { text.as_str() }
/// let _ = provide(keep);
/// ```
pub fn provide<Args, F>(function: F) -> Provider
where
    F: Function<Args> + Send + Sync + 'static,
    F::Output: Any + Send + Sync,
{
    Provider {
        lifecycle: None,
        role_owner: None,
        output: Input::of::<F::Output>(Need::One),
        inputs: F::inputs(),
        make: Factory::Provide(Box::new(move |args| HeldValue::new(function.invoke(args)))),
    }
}

impl Provider {
    // Startup reporting can use an already assembled section, never a factory.
    #[cfg(feature = "report")]
    pub(crate) fn assembled<T: Any>(&self) -> Option<&T> {
        match &self.make {
            Factory::Assemble(a) => a.value.get()?.downcast_ref(),
            _ => None,
        }
    }

    pub(crate) fn project_from(&mut self, owner: TypeId) {
        // The argument comes from the paired private owner. It is never a
        // request for an independently registered Arc<T>.
        self.inputs.clear();
        self.role_owner = Some(owner);
    }
}

impl Catalog {
    // Each role block installs exactly one private owner beside its projections.
    // A nested copy of the same block has the same type but a different parent.
    fn role_owner(&self, app: &AppBuilder, id: usize) -> Option<usize> {
        let owner = self.item(app, id).value::<Provider>()?.role_owner?;
        self.candidates(owner)
            .iter()
            .copied()
            .find(|&candidate| self.slots[candidate].parent == self.slots[id].parent)
    }
}

/// Build a managed owner from its ordinary inputs at explicit host startup.
/// The host shuts it down before releasing those inputs.
pub fn managed_by<Args, F>(make: F) -> Provider
where
    F: Function<Args> + Send + Sync + 'static,
    F::Output: crate::Lifecycle,
{
    let mut provider = provide(make);
    provider.lifecycle = Some(crate::lifecycle::inspect::<F::Output>);
    provider
}

/// One input in a checked composition. A missing optional has no installation.
pub struct Dependency<'app> {
    /// The requested function or the output type of the enclosing provider.
    pub consumer: &'static str,
    /// The requested type. Like `consumer`, this is a diagnostic label.
    pub input: &'static str,
    /// Whether the consumer accepts an absent input.
    pub optional: bool,
    /// Why this input was chosen.
    pub selection: Selection,
    slot: Option<usize>,
    // Constructor inputs are active only while the owner is being created.
    constructing: Option<usize>,
    /// The installed value or provider, including its name, path and call site.
    pub installation: Option<Installation<'app>>,
}

// Count only dispatched inputs, including deferred choices. A reusable
// binding, a validation pass and a saved explanation hold no active demand.
struct ActiveInputs<'a, 'app>(&'a [Dependency<'app>], Option<usize>);

impl<'a, 'app> ActiveInputs<'a, 'app> {
    fn installations(&self) -> impl Iterator<Item = &Installation<'app>> {
        self.0
            .iter()
            .filter(|d| d.constructing == self.1)
            .filter_map(|d| d.installation.as_ref())
    }

    fn enter(inputs: &'a [Dependency<'app>], constructing: Option<usize>) -> Self {
        let active = Self(inputs, constructing);
        for item in active.installations() {
            item.declaration
                .active_inputs
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        active
    }
}

impl Drop for ActiveInputs<'_, '_> {
    fn drop(&mut self) {
        for item in self.installations() {
            item.declaration
                .active_inputs
                .fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// A checked call that borrows the installed inputs from one app.
#[must_use]
pub struct Binding<'app, R> {
    dependencies: Vec<Dependency<'app>>,
    run: Box<Dispatch<'app, R>>,
}

type Dispatch<'app, R> = dyn Fn(&[Dependency<'app>]) -> R + Send + Sync + 'app;

impl<'app, R> Binding<'app, R> {
    /// Inspect the input choices in parameter order, descending into each
    /// provider on first use. No functions run during inspection.
    pub fn dependencies(&self) -> &[Dependency<'app>] {
        &self.dependencies
    }

    /// Invoke the consumer. Shared providers run once per call. A subsequent
    /// call constructs fresh results.
    pub fn run(&self) -> R {
        let _using = ActiveInputs::enter(&self.dependencies, None);
        (self.run)(&self.dependencies)
    }
}

impl AppBuilder {
    /// Check a consumer and its transitive inputs without running them.
    ///
    /// The whole app participates, including nested modules. Each input must
    /// have one source for `&T`, zero or one for `Option<&T>` and at least
    /// one for `Vec<&T>`. A vector receives every source in declaration order.
    /// Binding checks fixed commitments and this request. [`Binding::run`] invokes it.
    ///
    /// ```compile_fail,E0505
    /// use kor::App;
    /// let app = App::builder().with(8_u32);
    /// let call = app.bind(|n: &u32| n + 1).unwrap();
    /// drop(app);
    /// let answer = call.run();
    /// ```
    pub fn bind<'app, Args, F>(
        &'app self,
        consumer: F,
    ) -> Result<Binding<'app, F::Output>, CompositionError>
    where
        F: Function<Args> + Send + Sync + 'app,
    {
        let catalog = Catalog::check(self)?;
        Graph::new(self, &catalog, &HashMap::new()).call(consumer)
    }
}

enum Source<'app> {
    Installed(&'app Value),
    Configured(std::sync::Arc<Value>),
    Produced(usize),
}

// Keep the common case inline. Only a collection asks for a list of sources.
enum Sources<'app> {
    Single(Option<Source<'app>>),
    All(Vec<Source<'app>>),
}

impl<'app> Sources<'app> {
    fn items(&self) -> &[Source<'app>] {
        match self {
            Self::Single(source) => source.as_slice(),
            Self::All(sources) => sources,
        }
    }
}

struct Step<'app> {
    // The dependency already carries its installation and declaration site.
    site: usize,
    provider: &'app Provider,
    inputs: Vec<Sources<'app>>,
}

pub struct Arguments<'a> {
    inputs: &'a [Sources<'a>],
    made: &'a [Option<HeldValue>],
}

impl<'a> Arguments<'a> {
    fn get(&self, index: usize) -> impl Iterator<Item = &'a Value> {
        let sources = self.inputs[index].items();
        let made = self.made;
        sources.iter().map(move |source| match source {
            Source::Installed(value) => *value,
            Source::Configured(value) => value.as_ref(),
            Source::Produced(position) => made[*position]
                .as_ref()
                .expect("resolved provider input")
                .as_ref(),
        })
    }
}

// A single argument and a vector can share the same installation. Two
// providers of the same type can require different work.
struct Graph<'app, 'index> {
    app: &'app AppBuilder,
    catalog: &'index Catalog,
    late: &'index HashMap<TypeId, usize>,
    request: &'static str,
    active: Vec<usize>,
    constructing: Option<usize>,
    dispatch: bool,
    completed: HashMap<usize, usize>,
    steps: Vec<Step<'app>>,
    dependencies: Vec<Dependency<'app>>,
    // Build records the fixed answers. Per-call choices belong only to that call.
    recording: Option<HashMap<usize, Vec<Resolution>>>,
    removed: Scope,
    waiting_for: Option<Input>,
}

struct Resolution {
    providers: Vec<usize>,
    selection: Selection,
}

impl<'app, 'index> Graph<'app, 'index> {
    fn new(
        app: &'app AppBuilder,
        catalog: &'index Catalog,
        late: &'index HashMap<TypeId, usize>,
    ) -> Self {
        Self {
            app,
            catalog,
            late,
            request: "",
            active: Vec::new(),
            constructing: None,
            dispatch: false,
            completed: HashMap::new(),
            steps: Vec::new(),
            dependencies: Vec::new(),
            recording: None,
            removed: None,
            waiting_for: None,
        }
    }

    fn call<Args, F>(mut self, consumer: F) -> Result<Binding<'app, F::Output>, CompositionError>
    where
        F: Function<Args> + Send + Sync + 'app,
    {
        self.request = type_name::<F>();
        self.dispatch = true;
        self.app.admit()?;
        let inputs = self.bind(self.request, &F::inputs())?;
        let app = self.app;
        if !app.built
            && let Some(dep) = self.dependencies.iter().find(|d| {
                d.installation.as_ref().is_some_and(|i| {
                    i.value::<crate::Managed>().is_some()
                        || i.value::<Provider>()
                            .is_some_and(|p| p.role_owner.is_some())
                })
            })
        {
            return Err(CompositionError::NeedsHost { input: dep.input });
        }
        // A Binding promises an infallible dispatch. Keep only functions
        // whose *acquisition* cannot fail. Their own return type is unchanged.
        let steps = self.steps;
        for step in &steps {
            if step.provider.lifecycle.is_some() {
                return Err(CompositionError::NeedsStartup {
                    input: step.provider.output.name,
                });
            }
            if matches!(step.provider.make, Factory::Acquire(_)) {
                return Err(CompositionError::RequiresAcquisition {
                    input: step.provider.output.name,
                    provider: self
                        .catalog
                        .describe(self.app, self.dependencies[step.site].slot.unwrap()),
                });
            }
        }
        Ok(Binding {
            dependencies: self.dependencies,
            run: Box::new(move |dependencies| {
                let parent = app.operation();
                parent.invoke(
                    || {
                        let made = Values::activate(&steps, dependencies, &inputs, Demand::Call)
                            .expect("binding checked for fallible providers");
                        consumer.invoke(made.args(&inputs))
                    },
                    |result, _scope| {
                        #[cfg(feature = "watch")]
                        if let Some(failure) = _scope.first_failure() {
                            parent.record_failure(failure);
                        }
                        result
                    },
                )
            }),
        })
    }

    fn bind(
        &mut self,
        consumer: &'static str,
        inputs: &[Input],
    ) -> Result<Vec<Sources<'app>>, CompositionError> {
        inputs
            .iter()
            .map(|&input| self.select(consumer, input))
            .collect()
    }

    fn select(
        &mut self,
        consumer: &'static str,
        input: Input,
    ) -> Result<Sources<'app>, CompositionError> {
        let owner = self.active.last().copied();
        let scope = owner.and_then(|id| self.catalog.slots[id].parent);
        let answer = self.resolve(scope, input)?;
        let selection = answer.selection;
        let sources = if selection == Selection::All {
            Sources::All(
                answer
                    .providers
                    .iter()
                    .map(|&id| self.use_slot(consumer, input, id, selection))
                    .collect::<Result<_, _>>()?,
            )
        } else if let Some(&id) = answer.providers.first() {
            Sources::Single(Some(self.use_slot(consumer, input, id, selection)?))
        } else {
            self.dependencies.push(Dependency {
                consumer,
                input: input.name,
                optional: true,
                slot: None,
                constructing: self.constructing,
                installation: None,
                selection,
            });
            Sources::Single(None)
        };
        if let (Some(record), Some(id)) = (&mut self.recording, owner) {
            record.entry(id).or_default().push(answer);
        }
        Ok(sources)
    }

    // Resolution chooses installations. Building steps and recording how
    // they were chosen are separate consumers of this same decision.
    fn resolve(&mut self, scope: Scope, input: Input) -> Result<Resolution, CompositionError> {
        let path = || {
            std::iter::once(self.request)
                .chain(
                    self.active
                        .iter()
                        .map(|&id| self.catalog.slots[id].output.name),
                )
                .chain([input.name])
                .collect()
        };
        let missing = || CompositionError::MissingDependency { path: path() };
        if !input.need.all()
            && let Some(choice) = self.catalog.choice(scope, input.id)
        {
            let id = match choice {
                Choice::Fixed(id) => id,
                Choice::Deferred => match self.late.get(&input.id) {
                    Some(&id) => id,
                    None => {
                        self.waiting_for = Some(input);
                        return Err(CompositionError::Unresolved { path: path() });
                    }
                },
            };
            if self.catalog.within(id, self.removed) {
                return Err(missing());
            }
            return Ok(Resolution {
                providers: vec![id],
                selection: Selection::Explicit,
            });
        }
        let providers = self
            .catalog
            .visible_inputs(self.app, scope, input)
            .filter(|&id| !self.catalog.within(id, self.removed))
            .collect::<Vec<_>>();
        let selection = match providers.as_slice() {
            [] if input.need == Need::Declarations => Selection::All,
            [] if input.need == Need::Optional => Selection::Unselected,
            [] => return Err(missing()),
            _ if input.need.all() => Selection::All,
            [_] => Selection::Unique,
            many => {
                return Err(CompositionError::AmbiguousDependency {
                    path: path(),
                    candidates: many
                        .iter()
                        .map(|&id| self.catalog.describe(self.app, id))
                        .collect(),
                });
            }
        };
        Ok(Resolution {
            providers,
            selection,
        })
    }

    fn use_slot(
        &mut self,
        consumer: &'static str,
        input: Input,
        id: usize,
        selection: Selection,
    ) -> Result<Source<'app>, CompositionError> {
        let item = self.catalog.item(self.app, id);
        let value = item.declaration.value.as_ref();
        let site = self.dependencies.len();
        self.dependencies.push(Dependency {
            consumer,
            input: input.name,
            optional: input.need.optional(),
            installation: Some(item),
            selection,
            slot: Some(id),
            constructing: self.constructing,
        });
        if let Some(setting) = &self.catalog.slots[id].setting {
            let value = if self.dispatch && self.app.built && setting.supplier.is_some() {
                setting.in_scope(&self.app.operation()).0
            } else {
                setting.value.clone()
            };
            return Ok(Source::Configured(value));
        }
        let provider = if let Some(managed) = value.downcast_ref::<crate::Managed>() {
            let Some(constructor) = managed.constructor.as_deref() else {
                return Ok(Source::Installed(managed.value.as_ref()));
            };
            constructor
        } else if let Some(provider) = value.downcast_ref::<Provider>() {
            provider
        } else {
            return Ok(Source::Installed(value));
        };
        if let Factory::Assemble(target) = &provider.make {
            if let Some(value) = target.value.get() {
                return Ok(Source::Installed(value.as_ref()));
            }
            if self.dispatch {
                return Err(CompositionError::NeedsHost { input: input.name });
            }
        }
        if self.removed.is_none()
            && let Some(held) = self.app.startup.as_ref().and_then(|owner| owner.get(id))
        {
            return Ok(Source::Installed(held));
        }
        if let Some(&position) = self.completed.get(&id) {
            return Ok(Source::Produced(position));
        }
        if let Some(start) = self.active.iter().position(|&active| active == id) {
            return Err(CompositionError::DependencyCycle {
                path: self.active[start..]
                    .iter()
                    .map(|&slot| self.catalog.slots[slot].output.name)
                    .chain([input.name])
                    .collect(),
            });
        }
        self.active.push(id);
        let inputs = if let Some(owner) = self.catalog.role_owner(self.app, id) {
            // The private owner belongs to this exact placement. It is never
            // selected by a public type lookup or a caller's deferred choice.
            let owner_input = self.catalog.slots[owner].output;
            let instance = self.use_slot(input.name, owner_input, owner, Selection::Unique)?;
            if let Some(record) = &mut self.recording {
                record.insert(
                    id,
                    vec![Resolution {
                        providers: vec![owner],
                        selection: Selection::Unique,
                    }],
                );
            }
            vec![Sources::Single(Some(instance))]
        } else if self.dispatch && matches!(provider.make, Factory::Initialize { .. }) {
            // A request and a constructor can use the same transient factory
            // in different scopes. Keep their results separate in either order.
            let caller = std::mem::take(&mut self.completed);
            let outer = self.constructing.replace(id);
            let inputs = self.bind(input.name, &provider.inputs)?;
            self.constructing = outer;
            self.completed = caller;
            inputs
        } else {
            self.bind(input.name, &provider.inputs)?
        };
        self.active.pop();
        let position = self.steps.len();
        self.steps.push(Step {
            site,
            provider,
            inputs,
        });
        self.completed.insert(id, position);
        Ok(Source::Produced(position))
    }
}
