use std::any::{Any, type_name};
use std::collections::HashMap;
use std::error::Error;
use std::fmt;
use std::panic::Location;

use super::{Arguments, Function, Graph, HeldValue, Input, Need, Provider, Sources, Value};
use crate::CompositionError;

type Cause = Box<dyn Error + Send + Sync>;
type Make<T> = Box<dyn Fn(Arguments<'_>) -> T + Send + Sync>;

pub(super) enum Factory {
    Provide(Make<HeldValue>),
    Acquire(Make<Result<HeldValue, Cause>>),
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
            Self::Observation { path, source } => {
                write!(f, "Could not observe changes at {path:?}. {source}")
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
pub(super) struct Values(Vec<HeldValue>);

impl Values {
    pub fn new(capacity: usize) -> Self {
        Self(Vec::with_capacity(capacity))
    }

    pub fn push(&mut self, value: HeldValue) {
        self.0.push(value);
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
    pub(super) fn order(&self) -> Vec<usize> {
        let mut ids = vec![0; self.positions.len()];
        for (&id, &index) in &self.positions {
            ids[index] = id;
        }
        ids
    }

    pub(super) fn release(&mut self, id: usize) {
        assert_eq!(self.positions.remove(&id), Some(self.values.0.len() - 1));
        self.values.0.pop();
    }

    pub(super) fn get(&self, slot: usize) -> Option<&Value> {
        self.stored(slot).map(AsRef::as_ref)
    }

    pub(super) fn stored(&self, slot: usize) -> Option<&HeldValue> {
        self.positions
            .get(&slot)
            .map(|&index| &self.values.0[index])
    }
}

impl Graph<'_, '_> {
    pub(super) fn run<Args, F: Function<Args>>(
        mut self,
        consumer: F,
    ) -> Result<F::Output, RunError> {
        self.request = type_name::<F>();
        self.app.admit()?;
        let inputs = self.bind(self.request, &F::inputs())?;
        if let Some(step) = self.steps.iter().find(|s| s.provider.lifecycle.is_some()) {
            return Err(CompositionError::NeedsStartup {
                input: step.provider.output.name,
            }
            .into());
        }
        self.app.operation().call(|| {
            let _using = super::ActiveInputs::enter(&self.dependencies);
            let made = self.activate(Demand::Call)?;
            Ok(consumer.invoke(made.args(&inputs)))
        })
    }

    pub(super) fn start(mut self) -> Result<Startup, RunError> {
        self.request = "start";
        for &id in &self.catalog.startup {
            let slot = &self.catalog.slots[id];
            self.use_slot(self.request, slot.output, id, slot.selection)?;
        }
        let values = self.activate(Demand::Startup)?;
        Ok(Startup {
            values,
            positions: self.completed,
        })
    }

    fn activate(&self, demand: Demand) -> Result<Values, RunError> {
        let mut made = Values::new(self.steps.len());
        for step in &self.steps {
            let args = made.args(&step.inputs);
            let value = match &step.provider.make {
                Factory::Provide(make) => match step.provider.lifecycle {
                    Some(inspect) => {
                        let scope = self
                            .app
                            .installation_scope(self.catalog.path(Some(step.slot)));
                        scope.enter(|| {
                            let value = make(args);
                            // The next startup step may immediately request a lease.
                            inspect(value.as_ref()).attach(scope.clone());
                            value
                        })
                    }
                    None => make(args),
                },
                Factory::Acquire(open) => open(args).map_err(|source| {
                    let item = self.catalog.item(self.app, step.slot);
                    RunError::Acquisition {
                        demand,
                        input: step.provider.output.name,
                        name: item.name().map(str::to_owned),
                        branch: self.catalog.branch(self.app, step.slot).map(str::to_owned),
                        origin: item.origin(),
                        path: item.path,
                        source,
                    }
                })?,
            };
            made.push(value);
        }
        Ok(made)
    }
}
