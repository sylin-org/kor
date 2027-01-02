//! What Data can establish before provisioning or dispatching a request.
use crate::{
    Error, Record, Records, Resource, databases,
    provider::{Intent, Partition, Rows},
    record::{self, Source},
    route::Sources,
};

use linqr::{Fetch, inspect::ExplainSource, ir::LogicalPlan, question::PreparationError};

/// The requested operation. A scoped read has an additional source predicate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Read {
        fetch: Fetch,
        rows: Option<Rows>,
        scoped: bool,
    },
    Write {
        intent: Intent,
        retained: bool,
    },
}

/// A description of this binding, never permission or a reservation.
/// Native availability, stored values and the outcome remain unknown.
/// Inspect physical names explicitly. They can contain identifying values.
pub struct Explanation {
    pub action: Action,
    /// Only a configured database advertises its physical resource.
    pub resource: Option<Resource>,
    /// Number of rules on this model, including advisory rules.
    pub rules: usize,
    /// Work declared on this configured binding. An opaque provider may
    /// manage its own work and does not supply this evidence.
    pub reactions: Option<Vec<String>>,
}

impl std::fmt::Debug for Explanation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Explanation")
            .field("action", &self.action)
            .field("provider", &self.resource.as_ref().map(|r| r.provider))
            .field("rules", &self.rules)
            .field("reactions", &self.reactions.as_ref().map(Vec::len))
            .finish_non_exhaustive()
    }
}

pub(crate) fn describe<T: Record>(
    source: &Source<T>,
    partition: &Partition,
    supplier: Option<usize>,
    action: Action,
) -> Result<Explanation, Error> {
    let reactions = match &*crate::databases::sources::<T>()? {
        Sources::Configured(model) => {
            Some(model.reactions.iter().map(|r| r.name.clone()).collect())
        }
        _ => None,
    };
    Ok(Explanation {
        action,
        resource: databases::describe(source, partition, supplier),
        rules: crate::rules::<T>().map_err(Error::Access)?.len(),
        reactions,
    })
}

impl<T: Record> ExplainSource for Records<T> {
    type Explanation = Result<Explanation, Error>;

    fn explain_error(_: PreparationError) -> Self::Explanation {
        Err(Error::InvalidValue)
    }

    fn explain_plan(self, plan: LogicalPlan<T>, fetch: Fetch, _: String) -> Self::Explanation {
        plan.prepare().map_err(|_| Error::InvalidValue)?;
        self.choices.enter(|| {
            let (selected, rows) = record::selection(&self)?;
            describe(
                &selected.source,
                &selected.partition,
                selected.supplier,
                Action::Read {
                    fetch,
                    rows,
                    scoped: self.visible.is_some(),
                },
            )
        })
    }
}
