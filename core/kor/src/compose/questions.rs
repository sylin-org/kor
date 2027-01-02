//! Questions about a frozen composition. These views own no installed values.
use std::any::{Any, TypeId};
use std::collections::HashMap;

use super::catalog::Catalog;
use super::{App, Capability, Graph, Input, Provider, Readiness, Resolution, Selection, Support};
use crate::{AppBuilder, CompositionError, Installation, SettingSource, Visibility};

/// Provenance only. The setting value stays with the consumer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, linqr::Queryable)]
pub enum SettingOrigin {
    Convention,
    Deployment,
    Application,
    Contributor,
}

/// One declared input, even when no offer matches or a collection needs many.
/// IDs refer to `Capability::id` in this plan only.
#[derive(Clone, Debug, PartialEq, Eq, linqr::Queryable)]
pub struct RequirementInfo {
    /// Installation produced by this input's consumer. A host or module
    /// commitment has no output, even when declared inside a named module.
    pub output: Option<usize>,
    pub consumer: String,
    pub consumer_path: Vec<usize>,
    pub position: usize,
    pub origin: String,
    pub input: String,
    /// The caller supplies this fact at execution. There are no static candidates.
    pub scoped: bool,
    pub optional: bool,
    pub all: bool,
    /// Visible offers, including ones whose own inputs have not been checked.
    pub candidates: Vec<usize>,
    /// False for a dormant input. An absent optional is resolved with no providers.
    pub resolved: bool,
    pub selection: Selection,
    pub providers: Vec<usize>,
}

impl Catalog {
    pub(super) fn fact(
        &self,
        app: &AppBuilder,
        id: usize,
        status: Option<crate::Status>,
    ) -> Capability {
        let slot = &self.slots[id];
        let item = self.item(app, id);
        let setting = slot.setting.as_ref();
        let (setting_source, setting_line) = match setting.map(|s| s.source) {
            Some(SettingSource::Convention) => (Some(SettingOrigin::Convention), None),
            Some(SettingSource::Application) => (Some(SettingOrigin::Application), None),
            Some(SettingSource::Deployment { line }) => (Some(SettingOrigin::Deployment), line),
            Some(SettingSource::Contributor { .. }) => (Some(SettingOrigin::Contributor), None),
            None => (None, None),
        };
        Capability {
            id: Some(id),
            rust_type: slot.output.name.to_owned(),
            name: item.name().map(str::to_owned),
            branch: self.branch(app, id).map(str::to_owned),
            address: self.address(app, id),
            visibility: item.visibility(),
            visible_within: self.path(slot.boundary).to_vec(),
            setting_key: setting.map(|s| s.key.to_owned()).or_else(|| {
                item.value::<crate::SettingOverride>()
                    .map(|v| v.key.to_owned())
            }),
            setting_supplier: setting.and_then(|s| s.supplier.as_ref().map(|(id, _)| *id)),
            setting_source,
            setting_line,
            pinned_at: setting
                .and_then(|s| s.pinned_at)
                .map(|site| site.to_string()),
            origin: item.origin().to_string(),
            support: if slot.selection != Selection::Unselected {
                Support::Validated
            } else {
                Support::Offered
            },
            selection: slot.selection,
            selected_at: slot.selected_at.map(|site| site.to_string()),
            required: slot.required,
            context: slot.context,
            startup: slot.startup,
            retained: app
                .startup
                .as_ref()
                .is_some_and(|owner| owner.get(id).is_some()),
            all: slot.all,
            phase: status.map(|s| s.phase),
            leases: status.map_or(0, |s| s.leases),
            readiness: status.map_or(Readiness::Unknown, |s| s.readiness),
            path: Some(item.path),
        }
    }

    pub fn facts(
        &self,
        app: &AppBuilder,
        mut observed: impl FnMut(&Installation<'_>) -> Option<Readiness>,
    ) -> Vec<Capability> {
        let installed = (0..self.slots.len()).map(|id| {
            let mut fact = self.fact(app, id, self.status(app, id));
            if let Some(readiness) = observed(&self.item(app, id)) {
                fact.readiness = readiness;
            }
            fact
        });
        installed.chain(self.deferred_facts()).collect()
    }

    pub(super) fn deferred_facts(&self) -> impl Iterator<Item = Capability> + '_ {
        self.deferred.iter().map(|(input, origin)| Capability {
            id: None,
            rust_type: input.name.to_owned(),
            name: None,
            branch: None,
            address: None,
            origin: origin.to_string(),
            support: Support::Offered,
            path: None,
            selection: Selection::Deferred,
            visibility: Visibility::Exported,
            visible_within: Vec::new(),
            setting_key: None,
            setting_supplier: None,
            setting_source: None,
            setting_line: None,
            pinned_at: None,
            selected_at: None,
            required: false,
            context: false,
            startup: false,
            retained: false,
            all: false,
            phase: None,
            leases: 0,
            readiness: Readiness::Unknown,
        })
    }
}

#[cfg(feature = "watch")]
impl App {
    // Scope can cross a thread or outlive a borrow of App. Freeze placement
    // and selection now, then sample each live owner only on actual demand.
    pub(crate) fn prepare_observation(&self) {
        let mut rows = Vec::with_capacity(self.catalog.slots.len());
        let mut readers = Vec::new();
        for id in 0..self.catalog.slots.len() {
            rows.push(self.catalog.fact(&self.app, id, None));
            if let Some((value, inspect)) = self.catalog.managed_value(&self.app, id) {
                let scope = self.app.installation_scope(self.catalog.path(Some(id)));
                readers.push((id, scope, value.downgrade(), inspect));
            }
        }
        self.app.host.capabilities.prepare(move || {
            let mut current = rows.clone();
            for (id, scope, value, inspect) in &readers {
                let status = scope
                    .callback(|| value.upgrade().map(|v| inspect(v.as_ref()).observe()))
                    .flatten()
                    .ok_or(crate::WatchError::Closed)?;
                let row = &mut current[*id];
                row.phase = Some(status.phase);
                row.leases = status.leases;
                row.readiness = status.readiness;
            }
            Ok(current)
        });
    }
}

/// A question about one Rust contract, across all installations of this plan.
pub struct Subject<'a> {
    pub(crate) plan: &'a App,
    contract: TypeId,
}

impl Subject<'_> {
    /// Every installation offering this type, including local and dormant ones.
    pub fn providers(&self) -> Vec<Capability> {
        let catalog = &self.plan.catalog;
        catalog
            .candidates(self.contract)
            .iter()
            .map(|&id| catalog.fact(&self.plan.app, id, catalog.status(&self.plan.app, id)))
            .collect()
    }

    /// Which declarations and host commitments ask for this type?
    pub fn consumers(&self) -> Vec<RequirementInfo> {
        self.plan.inputs(None, Some(self.contract))
    }

    /// What does each provider of this type need?
    pub fn requirements(&self) -> Vec<RequirementInfo> {
        self.plan.inputs(Some(self.contract), None)
    }
}

impl App {
    /// Ask about one contract by Rust type. Inspection runs no providers.
    pub fn of<T: Any>(&self) -> Subject<'_> {
        Subject {
            plan: self,
            contract: TypeId::of::<T>(),
        }
    }

    /// Inspect all provider inputs and explicit requirements as detached LinqR rows.
    /// A selection alone is a choice, not an additional consumer.
    pub fn edges(&self) -> Vec<RequirementInfo> {
        self.inputs(None, None)
    }

    fn inputs(&self, output: Option<TypeId>, requested: Option<TypeId>) -> Vec<RequirementInfo> {
        let mut rows = Vec::new();
        let catalog = &self.catalog;
        let mut record = |owner: Option<usize>,
                          scope,
                          position,
                          origin: String,
                          input: Input,
                          answer: Option<&Resolution>,
                          scoped: bool| {
            if requested.is_some_and(|ty| ty != input.id) {
                return;
            }
            let consumer = match owner {
                Some(id) => catalog.slots[id].output.name,
                None => "App",
            };
            rows.push(RequirementInfo {
                output: owner.filter(|&id| {
                    catalog
                        .item(&self.app, id)
                        .value::<crate::Module>()
                        .is_none()
                }),
                consumer: consumer.to_owned(),
                consumer_path: catalog.path(owner).to_vec(),
                position,
                origin,
                input: input.name.to_owned(),
                scoped,
                optional: input.need.optional(),
                all: input.need.all(),
                candidates: if scoped {
                    Vec::new()
                } else {
                    catalog.visible_inputs(&self.app, scope, input).collect()
                },
                resolved: answer.is_some(),
                selection: answer.map_or(Selection::Unselected, |r| r.selection),
                providers: answer.map(|r| r.providers.clone()).unwrap_or_default(),
            });
        };
        for (id, slot) in catalog.slots.iter().enumerate() {
            if output.is_some_and(|ty| ty != slot.output.id) {
                continue;
            }
            let item = catalog.item(&self.app, id);
            if let Some(provider) = item
                .value::<Provider>()
                .or_else(|| item.value::<crate::Managed>()?.constructor.as_deref())
            {
                for (position, &input) in provider.inputs.iter().enumerate() {
                    record(
                        Some(id),
                        slot.parent,
                        position,
                        item.origin().to_string(),
                        input,
                        slot.inputs.get(position),
                        false,
                    );
                }
            }
            for (position, &input) in slot.scoped.iter().enumerate() {
                record(
                    Some(id),
                    slot.parent,
                    position,
                    item.origin().to_string(),
                    input,
                    None,
                    true,
                );
            }
        }
        if output.is_none() {
            for (position, req) in catalog.commitments.iter().enumerate() {
                record(
                    req.owner,
                    req.owner,
                    position,
                    req.origin.to_string(),
                    req.input,
                    Some(&req.answer),
                    false,
                );
            }
        }
        rows
    }

    /// Recheck the surviving fixed requirements without a visible named branch.
    /// Takes no lease, opens no resource and changes no choice in the real plan.
    pub fn if_removed(&self, path: &str) -> Result<Removal, CompositionError> {
        let catalog = &self.catalog;
        let removed = catalog
            .locate(&self.app, None, path)
            .ok_or_else(|| CompositionError::MissingName(path.to_owned()))?;
        let mut missing = Vec::new();
        let late = HashMap::new();
        for (scope, req) in catalog.requests(&self.app) {
            if scope.is_some_and(|id| catalog.within(id, Some(removed))) {
                continue;
            }
            let mut graph = Graph::new(&self.app, catalog, &late);
            graph.removed = Some(removed);
            if let Err(error) = catalog.check_request(&mut graph, scope, req) {
                missing.push(error)
            }
        }
        for (id, input, starts) in catalog.fixed_roots(&self.app) {
            if !catalog.within(id, Some(removed)) {
                let mut graph = Graph::new(&self.app, catalog, &late);
                graph.removed = Some(removed);
                if let Err(error) = graph.check_root(id, input, starts) {
                    missing.push(error);
                }
            }
        }
        // Follow actual fixed bindings, including optional inputs and collections.
        // Dormant alternatives and individual deferred calls have no fixed use.
        let removed_slots = (0..catalog.slots.len())
            .map(|id| catalog.within(id, Some(removed)))
            .collect();
        let bindings = catalog.slots.iter().enumerate().flat_map(|(id, slot)| {
            slot.inputs
                .iter()
                .map(move |input| (id, input.providers.as_slice()))
        });
        let impacted = downstream(removed_slots, bindings, |inputs, hit| {
            inputs.iter().any(|&p| hit[p])
        });
        let affected = impacted
            .into_iter()
            .enumerate()
            .filter(|&(id, hit)| hit && !catalog.within(id, Some(removed)))
            .map(|(id, _)| catalog.fact(&self.app, id, None))
            .collect();
        Ok(Removal { affected, missing })
    }
}

/// Static consequences of removing one named contribution and its descendants.
pub struct Removal {
    affected: Vec<Capability>,
    missing: Vec<CompositionError>,
}

impl Removal {
    /// Surviving providers with a direct or transitive fixed dependency on the branch.
    pub fn affected(&self) -> &[Capability] {
        &self.affected
    }
    /// Failures of surviving commitments, including invalid explicit choices.
    pub fn missing(&self) -> &[CompositionError] {
        &self.missing
    }
    /// Can the surviving requirements still bind? Only a fresh build can
    /// check the target's interpretation of a changed set of declarations.
    pub fn viable(&self) -> bool {
        self.missing.is_empty()
    }
}

// Both composition preview and frozen explanations follow the same selected
// links. The caller chooses whether a partial loss counts for its question.
pub(super) fn downstream<'a>(
    mut hit: Vec<bool>,
    bindings: impl Iterator<Item = (usize, &'a [usize])> + Clone,
    affected: impl Fn(&[usize], &[bool]) -> bool,
) -> Vec<bool> {
    loop {
        let mut changed = false;
        for (id, inputs) in bindings.clone() {
            if !hit[id] && affected(inputs, &hit) {
                hit[id] = true;
                changed = true;
            }
        }
        if !changed {
            return hit;
        }
    }
}
