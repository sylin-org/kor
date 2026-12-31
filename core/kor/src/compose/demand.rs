use std::any::{Any, type_name};
use std::collections::HashMap;
use std::error::Error;
use std::fmt;
use std::panic::Location;
use std::sync::{Arc, Mutex};

use super::{Arguments, Function, Graph, HeldValue, Input, Need, Provider, Sources, Value};
use super::{Dependency, Source, Step};
use crate::lifecycle::Inspect;
use crate::roles::Cache;
use crate::{CompositionError, Scope};

type Cause = Box<dyn Error + Send + Sync>;
type Make<T> = Box<dyn Fn(Arguments<'_>) -> T + Send + Sync>;

type Initialize = Box<dyn Fn(Arguments<'_>, Scope) -> HeldValue + Send + Sync>;

pub(super) enum Factory {
    Provide(Make<HeldValue>),
    Assemble(super::assembly::Assembly),
    Acquire(Make<Result<HeldValue, Cause>>),
    // Serialize the entire first use, including preparation of borrowed inputs.
    // A failed acquisition leaves the constructor available for another try.
    Initialize {
        owner: Mutex<Arc<dyn Cache>>,
        make: Initialize,
    },
}

impl Provider {
    pub(crate) fn constructor<T, Args, F>(
        make: F,
        owner: Arc<dyn Cache>,
        inspect: Option<Inspect>,
    ) -> Self
    where
        F: Function<Args, Output = T> + Send + Sync + 'static,
        T: Any + Send + Sync,
    {
        Self {
            lifecycle: None,
            role_owner: None,
            output: Input::of::<T>(Need::One),
            inputs: F::inputs(),
            make: Factory::Initialize {
                owner: Mutex::new(owner),
                make: Box::new(move |args, scope| {
                    let value = make.invoke(args);
                    if let Some(inspect) = inspect {
                        inspect(&value).attach(scope);
                    }
                    HeldValue::new(Arc::new(value))
                }),
            },
        }
    }
}

/// Offer `T` through a function returning `Result<T, E>`. A failed acquisition
/// stops the work before its consumer runs. Use [`provide`](crate::provide)
/// instead if the consumer wants to receive the `Result` itself.
pub fn acquire<Args, F, T, E>(function: F) -> Provider
where
    F: Function<Args, Output = Result<T, E>> + Send + Sync + 'static,
    T: Any + Send + Sync,
    E: Into<Cause>,
{
    Provider {
        lifecycle: None,
        role_owner: None,
        output: Input::of::<T>(Need::One),
        inputs: F::inputs(),
        make: Factory::Acquire(Box::new(move |args| {
            Ok(HeldValue::new(function.invoke(args).map_err(Into::into)?))
        })),
    }
}

/// The owner that requested work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Demand {
    Call,
    Startup,
}

/// Binding is checked before the first effect. If acquisition then fails,
/// the original contributor error remains available through [`Error::source`].
#[derive(Debug)]
#[non_exhaustive]
pub enum RunError {
    #[cfg(feature = "watch")]
    Observation {
        path: Vec<usize>,
        /// Display label for the enclosing installation or the application root.
        address: String,
        /// Declaration site when known, including a failing startup reaction.
        origin: Option<&'static Location<'static>>,
        source: crate::WatchError,
    },
    Composition(CompositionError),
    Acquisition {
        demand: Demand,
        input: &'static str,
        name: Option<String>,
        branch: Option<String>,
        path: Vec<usize>,
        origin: &'static Location<'static>,
        source: Cause,
    },
}

impl From<CompositionError> for RunError {
    fn from(error: CompositionError) -> Self {
        Self::Composition(error)
    }
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Composition(error) => error.fmt(f),
            #[cfg(feature = "watch")]
            Self::Observation {
                address,
                origin,
                source,
                ..
            } => {
                write!(f, "Could not observe changes at {address}")?;
                if let Some(site) = origin {
                    write!(f, " ({site})")?;
                }
                write!(f, ". {source}")
            }
            Self::Acquisition {
                demand,
                input,
                name,
                branch,
                path,
                origin,
                ..
            } => {
                write!(
                    f,
                    "{demand:?} could not acquire {input} from {} {path:?} at {origin}.",
                    branch.as_deref().or(name.as_deref()).unwrap_or("unnamed")
                )
            }
        }
    }
}

impl Error for RunError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Composition(error) => Some(error),
            #[cfg(feature = "watch")]
            Self::Observation { source, .. } => Some(source),
            Self::Acquisition { source, .. } => Some(source.as_ref()),
        }
    }
}

// Steps run after their dependencies. Popping keeps prerequisites alive
// through the drop of each dependent, including on early return or unwind.
pub(super) struct Values(Vec<Option<HeldValue>>);

impl Values {
    pub(super) fn activate(
        steps: &[Step<'_>],
        dependencies: &[Dependency<'_>],
        inputs: &[Sources<'_>],
        demand: Demand,
    ) -> Result<Self, RunError> {
        let mut made = Self((0..steps.len()).map(|_| None).collect());
        let call = Activation {
            steps,
            dependencies,
            demand,
        };
        call.prepare(&mut made, inputs)?;
        Ok(made)
    }

    pub fn args<'a>(&'a self, inputs: &'a [Sources<'a>]) -> Arguments<'a> {
        Arguments {
            inputs,
            made: &self.0,
        }
    }
}

impl Drop for Values {
    fn drop(&mut self) {
        while self.0.pop().is_some() {}
    }
}

// Only a completed startup publishes its slot positions to the owning app.
pub(crate) struct Startup {
    values: Values,
    positions: HashMap<usize, usize>,
}

impl Startup {
    pub(super) fn retained(&self) -> impl Iterator<Item = usize> + '_ {
        self.positions.keys().copied()
    }

    pub(super) fn release(&mut self, id: usize) {
        let index = self.positions.remove(&id).expect("retained startup value");
        self.values.0[index] = None;
    }

    pub(super) fn get(&self, slot: usize) -> Option<&Value> {
        self.stored(slot).map(AsRef::as_ref)
    }

    pub(super) fn stored(&self, slot: usize) -> Option<&HeldValue> {
        self.values.0[*self.positions.get(&slot)?].as_ref()
    }
}

impl Graph<'_, '_> {
    pub(super) fn run<Args, F: Function<Args>>(
        mut self,
        consumer: F,
    ) -> Result<F::Output, RunError> {
        self.request = type_name::<F>();
        self.dispatch = true;
        self.app.admit()?;
        let inputs = self.bind(self.request, &F::inputs())?;
        if let Some(step) = self.steps.iter().find(|s| s.provider.lifecycle.is_some()) {
            return Err(CompositionError::NeedsStartup {
                input: step.provider.output.name,
            }
            .into());
        }
        self.app.call(|| {
            let _using = super::ActiveInputs::enter(&self.dependencies, None);
            let made = Values::activate(&self.steps, &self.dependencies, &inputs, Demand::Call)?;
            Ok(consumer.invoke(made.args(&inputs)))
        })
    }

    pub(super) fn start(mut self) -> Result<Startup, RunError> {
        self.request = "start";
        let mut roots = Vec::new();
        for &id in &self.catalog.startup {
            let slot = &self.catalog.slots[id];
            let root = self.use_slot(self.request, slot.output, id, slot.selection)?;
            roots.push(Sources::Single(Some(root)));
        }
        let mut values =
            Values::activate(&self.steps, &self.dependencies, &roots, Demand::Startup)?;
        // Only publish owners after every startup root has succeeded. A retry
        // must never see a role backed by a discarded prerequisite.
        for (step, staged) in self.steps.iter().zip(&mut values.0) {
            if let Factory::Initialize { owner, .. } = &step.provider.make
                && let Some(value) = staged.take()
            {
                owner
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .publish(&value);
            }
        }
        self.completed.retain(|_, pos| values.0[*pos].is_some());
        Ok(Startup {
            values,
            positions: self.completed,
        })
    }
}

// Follow demanded inputs in the checked graph. Two projections can reach
// the same owner. Preparing a cached owner must skip its entire input tree.
struct Activation<'a> {
    steps: &'a [Step<'a>],
    dependencies: &'a [Dependency<'a>],
    demand: Demand,
}

impl Activation<'_> {
    fn prepare(&self, made: &mut Values, inputs: &[Sources<'_>]) -> Result<(), RunError> {
        for input in inputs.iter().flat_map(Sources::items) {
            let Source::Produced(index) = *input else {
                continue;
            };
            if made.0[index].is_some() {
                continue;
            }
            let step = &self.steps[index];
            let item = self.dependencies[step.site].installation.as_ref().unwrap();
            let scope = || item.scope().installation_scope(item.path());
            if let Factory::Initialize { owner, make } = &step.provider.make {
                let owner = owner.lock().unwrap_or_else(|e| e.into_inner());
                let value = if let Some(current) = owner.current() {
                    current
                } else {
                    let _using = super::ActiveInputs::enter(
                        self.dependencies,
                        self.dependencies[step.site].slot,
                    );
                    let scope = scope();
                    let construct = |made: &Values| {
                        scope.enter(|| make(made.args(&step.inputs), scope.clone()))
                    };
                    match self.demand {
                        Demand::Call => {
                            scope.enter(|| self.prepare(made, &step.inputs))?;
                            let value = construct(made);
                            owner.publish(&value);
                            value
                        }
                        Demand::Startup => {
                            // Startup owns one retained value per slot. The
                            // first root reaching it cannot supply its scope.
                            self.prepare(made, &step.inputs)?;
                            construct(made)
                        }
                    }
                };
                made.0[index] = Some(value);
                continue;
            }
            self.prepare(made, &step.inputs)?;
            let args = made.args(&step.inputs);
            let value = match &step.provider.make {
                Factory::Provide(make) => match step.provider.lifecycle {
                    Some(inspect) => {
                        let scope = scope();
                        scope.enter(|| {
                            let value = make(args);
                            inspect(value.as_ref()).attach(scope.clone());
                            value
                        })
                    }
                    None => make(args),
                },
                Factory::Acquire(open) => open(args).map_err(|source| RunError::Acquisition {
                    demand: self.demand,
                    input: step.provider.output.name,
                    name: item.name().map(str::to_owned),
                    branch: item.scope().root.at(&item.path[..1]).name.clone(),
                    origin: item.origin(),
                    path: item.path.clone(),
                    source,
                })?,
                Factory::Initialize { .. } | Factory::Assemble(_) => unreachable!(),
            };
            made.0[index] = Some(value);
        }
        Ok(())
    }
}
