//! A detached view of choices and ownership. Capturing it never runs a
//! provider, samples health or attaches a listener.
use super::{App, Capability, Provider, RequirementInfo, Selection};
use crate::{CompositionError, Managed, ModuleInfo, Phase, ResourceChange, ResourceEvidence};
use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::Ordering;

/// One installation in an [Explanation]. IDs belong to this capture only.
#[derive(Clone, Debug, linqr::Queryable)]
pub struct Explained {
    /// The same installation coordinates, settings provenance and choices as `App::capabilities`.
    pub provider: Capability,
    /// Immediate enclosing module. A direct child of the app has none.
    pub module: Option<usize>,
    /// The nearest direct Cargo key, including for nested prerequisites.
    pub dependency: Option<String>,
    /// Managed installation responsible for this resource or projected role.
    pub owner: Option<usize>,
    /// Current synchronous input uses, including multiple positions in one call.
    pub active_inputs: usize,
    /// Passive lifetime evidence. Omitted when the owner provides none.
    pub resource: Option<ResourceEvidence>,
    /// The body of the provider or role is ordinary Rust.
    pub opaque: bool,
}

impl fmt::Display for Explained {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let row = &self.provider;
        write!(f, "{}", row.address.as_deref().unwrap_or(&row.rust_type))?;
        if let Some(alias) = &self.dependency {
            write!(f, " via {alias}")?;
        }
        if let Some(facts) = self.resource {
            let phase = match facts.phase {
                Phase::Idle => "is idle",
                Phase::Opening if facts.retrying => "is retrying",
                Phase::Opening => "is opening",
                Phase::Open => "is open",
                Phase::Closing => "is closing",
                Phase::Closed => "is closed",
            };
            write!(f, " {phase}")?;
            match facts.leases {
                0 => (),
                1 => write!(f, " with one lease")?,
                n => write!(f, " with {n} leases")?,
            }
            if facts.waiting > 0 {
                write!(f, " ({} waiting)", facts.waiting)?;
            }
        } else if self.owner.is_some() {
            write!(f, " has unknown owner activity")?;
        } else {
            write!(f, " is declared")?;
        }
        write!(f, ".")?;
        if let Some(site) = &row.selected_at {
            write!(f, " Selected at {site}.")?;
        } else {
            f.write_str(match row.selection {
                Selection::Unique => " It was the only eligible provider.",
                Selection::All => " The consumer requested every provider.",
                Selection::Unselected => " No fixed input selects it.",
                _ => "",
            })?;
        }
        if row.retained {
            write!(f, " The host retained it at startup.")?;
        }
        if self.active_inputs != 0 {
            write!(f, " Active input uses {}.", self.active_inputs)?;
        }
        if let Some(change) = self.resource.and_then(|r| r.last_change) {
            write!(f, " Last change {change:?}.")?;
        }
        if self.opaque {
            write!(f, " The provider is an opaque Rust callable.")?;
        }
        Ok(())
    }
}

/// A selected input affected by the loss of an installation.
#[derive(Clone, Debug, linqr::Queryable)]
pub struct Impact {
    pub input: RequirementInfo,
    /// Affected choices, including those with an affected prerequisite.
    pub affected: Vec<usize>,
    /// Choices still structurally usable. Health can be unknown.
    pub remaining: Vec<usize>,
    /// A required input has no surviving selected provider.
    pub blocked: bool,
}

/// Detached LinqR rows for a single inspection. Does not borrow the app.
#[derive(Clone, Debug)]
pub struct Explanation {
    modules: Vec<ModuleInfo>,
    providers: Vec<Explained>,
    edges: Vec<RequirementInfo>,
    /// Contracts deliberately left to individual calls.
    pub deferred: Vec<Capability>,
    /// True once shutdown has refused further admission.
    pub closed: bool,
}

impl App {
    pub(super) fn static_explanation(&self) -> Explanation {
        let modules = self.modules();
        let slots = &self.catalog.slots;
        let mut providers: Vec<Explained> = Vec::with_capacity(slots.len());
        let mut modules_in_order = modules.iter().peekable();

        for (id, slot) in slots.iter().enumerate() {
            let item = self.catalog.item(&self.app, id);
            let function = item.value::<Provider>();
            let role = self.catalog.role_owner(&self.app, id);
            let managed = item.value::<Managed>().is_some()
                || function.is_some_and(|f| f.lifecycle.is_some());
            let owner = role.or_else(|| managed.then_some(id));
            let dependency = modules_in_order
                .next_if(|m| m.id == id)
                .and_then(|m| m.dependency.clone())
                .or_else(|| {
                    slot.parent
                        .and_then(|parent| providers[parent].dependency.clone())
                });
            providers.push(Explained {
                provider: self.catalog.fact(&self.app, id, None),
                module: slot.parent,
                dependency,
                owner,
                resource: None,
                active_inputs: 0,
                opaque: function.is_some(),
            });
        }
        Explanation {
            modules,
            providers,
            edges: self.edges(),
            deferred: self.catalog.deferred_facts().collect(),
            closed: false,
        }
    }

    /// Explain what this app chose and what is keeping resources alive.
    /// Reads each owner once. Concurrent owners can change independently.
    pub fn explain(&self) -> Explanation {
        let mut facts = self.static_explanation();
        let slots = &self.catalog.slots;
        let mut owners = HashMap::new();
        #[cfg(feature = "watch")]
        let observations = self.app.host.capabilities.observed_readiness();
        for (id, row) in facts.providers.iter_mut().enumerate() {
            let item = self.app.root.at(&slots[id].path);
            row.active_inputs = item.active_inputs.load(Ordering::Relaxed);
            row.resource = row.owner.and_then(|key| {
                *owners.entry(key).or_insert_with(|| {
                    if slots[key].stopped {
                        return Some(ResourceEvidence {
                            phase: Phase::Closed,
                            last_change: Some(ResourceChange::Stopped),
                            ..ResourceEvidence::default()
                        });
                    }
                    let owner = self.catalog.owner(&self.app, key)?;
                    // Inspection grants neither the caller's scope nor the owner's.
                    crate::Scope::within(None, || owner.evidence())
                })
            });
            let provider = &mut row.provider;
            if let Some(state) = row.resource {
                provider.phase = Some(state.phase);
                provider.leases = state.leases;
            }
            #[cfg(feature = "watch")]
            if let Some(&(phase, leases, readiness)) = observations.get(row.owner.unwrap_or(id))
                && row
                    .resource
                    .is_none_or(|state| Some(state.phase) == phase && state.leases == leases)
            {
                provider.phase = phase;
                provider.leases = leases;
                provider.readiness = readiness;
            }
        }
        facts.closed = self.app.host.closed();
        facts
    }
}

impl Explanation {
    /// Installation IDs index this table. Use the original paths for unnamed rows.
    pub fn providers(&self) -> &Vec<Explained> {
        &self.providers
    }
    pub fn modules(&self) -> &Vec<ModuleInfo> {
        &self.modules
    }
    pub fn edges(&self) -> &Vec<RequirementInfo> {
        &self.edges
    }

    /// Read the decision for an exact diagnostic address, including local inputs.
    pub fn why(&self, address: &str) -> Result<&Explained, CompositionError> {
        self.providers
            .iter()
            .find(|p| p.provider.address.as_deref() == Some(address))
            .ok_or_else(|| CompositionError::MissingName(address.to_owned()))
    }

    /// Follow fixed bindings in this capture without selecting a replacement.
    /// For validation of a new composition use [App::if_removed].
    pub fn without(&self, address: &str) -> Result<Vec<Impact>, CompositionError> {
        let row = self.why(address)?;
        Ok(self.impact(row))
    }

    /// Follow the same consequences for an unnamed installation by its local ID.
    pub fn dependents(&self, id: usize) -> Option<Vec<Impact>> {
        self.providers.get(id).map(|row| self.impact(row))
    }

    fn impact(&self, removed: &Explained) -> Vec<Impact> {
        let prefix = removed.provider.path.as_deref().expect("installed row");
        let removed: Vec<_> = self
            .providers
            .iter()
            .map(|row| {
                row.provider
                    .path
                    .as_deref()
                    .is_some_and(|path| path.starts_with(prefix))
            })
            .collect();
        let inputs = self.edges.iter().filter(|edge| {
            edge.resolved && !edge.providers.is_empty() && !edge.consumer_path.starts_with(prefix)
        });
        // A role has an actual private owner even when the projection function
        // accepts no public inputs. A module commitment has no output to lose.
        let roles = self.providers.iter().enumerate().filter_map(|(id, row)| {
            row.owner
                .as_ref()
                .filter(|&&key| key != id)
                .map(|key| (id, std::slice::from_ref(key)))
        });
        let selected = inputs
            .clone()
            .filter_map(|edge| Some((edge.output?, edge.providers.as_slice())));
        let required = inputs
            .clone()
            .filter(|edge| !edge.optional)
            .filter_map(|edge| Some((edge.output?, edge.providers.as_slice())));
        let affected = super::questions::downstream(
            removed.clone(),
            selected.chain(roles.clone()),
            |choices, hit| choices.iter().any(|&p| hit[p]),
        );
        let lost = super::questions::downstream(removed, required.chain(roles), |choices, hit| {
            choices.iter().all(|&p| hit[p])
        });
        inputs
            .filter(|edge| edge.providers.iter().any(|&p| affected[p]))
            .map(|edge| {
                let remaining: Vec<_> = edge
                    .providers
                    .iter()
                    .copied()
                    .filter(|&p| !lost[p])
                    .collect();
                Impact {
                    affected: edge
                        .providers
                        .iter()
                        .copied()
                        .filter(|&p| affected[p])
                        .collect(),
                    blocked: !edge.optional && remaining.is_empty(),
                    remaining,
                    input: edge.clone(),
                }
            })
            .collect()
    }
}
