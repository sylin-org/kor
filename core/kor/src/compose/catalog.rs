use std::any::TypeId;
use std::collections::HashMap;
use std::panic::Location;
use std::sync::Arc;

use super::plan::{Mode, Requirement};
use super::{Graph, Input, Need, Provider, Resolution, Selection};
use crate::settings::InstalledSetting;
use crate::{AppBuilder, CompositionError, Installation, Module, SettingOffer, Visibility};

// A placement is local to this immutable catalog. None denotes the app root.
pub(super) type Scope = Option<usize>;
type Site = &'static Location<'static>;

#[derive(Default)]
pub(super) struct Catalog {
    pub slots: Vec<Slot>,
    pub startup: Vec<usize>,
    pub(super) by_type: Arc<HashMap<TypeId, Vec<usize>>>,
    choices: HashMap<(Scope, TypeId), Choice>,
    pub deferred: Vec<(Input, Site)>,
    pub commitments: Vec<Commitment>,
}

pub(super) struct Commitment {
    pub owner: Scope,
    pub input: Input,
    pub origin: Site,
    pub answer: Resolution,
}

pub(super) struct Slot {
    pub output: Input,
    pub path: Vec<usize>,
    pub parent: Scope,
    pub boundary: Scope,
    end: usize,
    pub setting: Option<Arc<InstalledSetting>>,
    pub selection: Selection,
    pub selected_at: Option<Site>,
    pub required: bool,
    pub context: bool,
    pub startup: bool,
    pub stopped: bool,
    pub all: bool,
    pub inputs: Vec<Resolution>,
    pub scoped: Vec<Input>,
    pub order: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Choice {
    Fixed(usize),
    Deferred,
}

impl Catalog {
    pub fn check(app: &AppBuilder) -> Result<Self, CompositionError> {
        let mut catalog = Self::default();
        // Preorder makes each subtree one contiguous range. Its innermost
        // local declaration limits every descendant, including exported ones.
        let mut parents: Vec<usize> = Vec::new();
        for item in app.installations() {
            let id = catalog.slots.len();
            while parents.len() >= item.path.len() {
                catalog.slots[parents.pop().unwrap()].end = id;
            }
            let parent = parents.last().copied();
            let boundary = match item.visibility() {
                Visibility::Local => parent,
                Visibility::Exported => parent.and_then(|p| catalog.slots[p].boundary),
            };
            if item.value::<Module>().is_some() {
                parents.push(id);
            }
            let mut setting = None;
            let output = if let Some(owner) = item.value::<crate::Managed>() {
                Input {
                    id: owner.value.as_ref().type_id(),
                    name: owner
                        .constructor
                        .as_ref()
                        .map_or(owner.name, |p| p.output.name),
                    need: Need::One,
                }
            } else if let Some(offer) = item.value::<SettingOffer>() {
                let scopes = app.root.ancestors(catalog.path(parent)).map(|m| &m.config);
                setting = Some(
                    crate::Scope::within(None, || offer.resolve(scopes)).map_err(|source| {
                        CompositionError::Setting {
                            path: item.path.clone(),
                            address: app.diagnostic_label(item.path()),
                            origin: item.origin(),
                            source,
                        }
                    })?,
                );
                Input {
                    id: offer.id,
                    name: offer.name,
                    need: Need::One,
                }
            } else if let Some(provider) = item.value::<Provider>() {
                provider.output
            } else {
                Input {
                    id: item.declaration.value.as_ref().type_id(),
                    name: item.declaration.rust_type,
                    need: Need::One,
                }
            };
            Arc::make_mut(&mut catalog.by_type)
                .entry(output.id)
                .or_default()
                .push(id);
            catalog.slots.push(Slot {
                output,
                path: item.path,
                parent,
                boundary,
                end: id + 1,
                setting: setting.map(Arc::new),
                selection: Selection::Unselected,
                selected_at: None,
                required: false,
                context: false,
                startup: false,
                stopped: false,
                order: 0,
                all: false,
                inputs: Vec::new(),
                scoped: Vec::new(),
            });
        }
        for parent in parents {
            catalog.slots[parent].end = catalog.slots.len();
        }
        catalog.settings(app)?;
        let requests = catalog.requests(app).collect::<Vec<_>>();
        catalog.resolve_choices(app, &requests)?;
        catalog.validate(app, &requests)?;
        Ok(catalog)
    }

    fn settings(&mut self, app: &AppBuilder) -> Result<(), CompositionError> {
        for id in 0..self.slots.len() {
            let Some(setting) = self.slots[id].setting.as_ref() else {
                continue;
            };
            if setting.pinned_at.is_some() {
                continue;
            }
            let key = setting.key;
            let mut choices = self
                .visible(
                    self.slots[id].parent,
                    TypeId::of::<crate::SettingOverride>(),
                )
                .filter_map(|index| {
                    let choice = self.item(app, index).value::<crate::SettingOverride>()?;
                    (choice.key == key && choice.target == self.slots[id].output.id)
                        .then_some((index, choice))
                });
            let Some((index, choice)) = choices.next() else {
                continue;
            };
            if choices.next().is_some() {
                let item = self.item(app, id);
                return Err(CompositionError::Setting {
                    path: item.path.clone(),
                    address: app.diagnostic_label(item.path()),
                    origin: item.origin(),
                    source: crate::SettingError::Conflict { key },
                });
            }
            drop(choices);
            let input = Input {
                id: choice.read.input,
                name: choice.read.name,
                need: Need::Optional,
            };
            self.slots[index].scoped = vec![input];
            let setting = self.slots[id].setting.as_mut().unwrap();
            Arc::get_mut(setting).unwrap().supplier = Some((index, choice.read.clone()));
        }
        Ok(())
    }

    pub fn requests<'a, 'b>(
        &'b self,
        app: &'a AppBuilder,
    ) -> impl Iterator<Item = (Scope, &'a Requirement)> + 'b
    where
        'a: 'b,
    {
        std::iter::once((None, &app.root))
            .chain(self.slots.iter().enumerate().filter_map(move |(id, slot)| {
                app.root
                    .at(&slot.path)
                    .value
                    .downcast_ref::<Module>()
                    .map(|group| (Some(id), group))
            }))
            .flat_map(|(scope, group)| group.requirements.iter().map(move |req| (scope, req)))
    }

    fn resolve_choices(
        &mut self,
        app: &AppBuilder,
        requests: &[(Scope, &Requirement)],
    ) -> Result<(), CompositionError> {
        // Detect contradictory declarations even when an outer default
        // supersedes both. Only the governing choice must have a viable route.
        let mut declared: HashMap<_, (Option<&str>, Site)> = HashMap::new();
        for &(scope, req) in requests {
            let name = match &req.mode {
                Mode::Named(path) => Some(path.as_str()),
                Mode::Deferred => None,
                _ => continue,
            };
            let key = (scope, req.input.id);
            if let Some(&(first, origin)) = declared.get(&key) {
                if first != name {
                    // A named group and its only matching child can identify
                    // the same installation. Keep the first declaration site.
                    if let (Some(left), Some(right)) = (first, name)
                        && self.named(app, scope, req.input, left, origin)?
                            == self.named(app, scope, req.input, right, req.origin)?
                    {
                        continue;
                    }
                    return Err(CompositionError::ConflictingSelection {
                        input: req.input.name,
                        first: origin,
                        second: req.origin,
                    });
                }
                continue;
            }
            declared.insert(key, (name, req.origin));
            // Parents precede children, even when the host chose last.
            if let Some(id) = scope
                && self.choice(self.slots[id].parent, req.input.id).is_some()
            {
                continue;
            }
            let choice = if let Some(path) = name {
                let id = self.named(app, scope, req.input, path, req.origin)?;
                self.slots[id].selected_at = Some(req.origin);
                Choice::Fixed(id)
            } else {
                self.deferred.push((req.input, req.origin));
                Choice::Deferred
            };
            self.choices.insert(key, choice);
        }
        Ok(())
    }

    // A fixed root must be checked even when no call asks for its output.
    pub(super) fn fixed_roots<'a>(
        &'a self,
        app: &'a AppBuilder,
    ) -> impl Iterator<Item = (usize, Input, bool)> + 'a {
        self.slots.iter().enumerate().filter_map(move |(id, slot)| {
            let item = self.item(app, id);
            let startup = match item.value::<Provider>() {
                Some(provider) if provider.lifecycle.is_some() => true,
                Some(provider) if matches!(provider.make, super::Factory::Assemble(_)) => false,
                Some(_) => return None,
                None => {
                    item.value::<crate::Managed>()?.constructor.as_ref()?;
                    false
                }
            };
            Some((id, slot.output, startup))
        })
    }

    fn validate(
        &mut self,
        app: &AppBuilder,
        requests: &[(Scope, &Requirement)],
    ) -> Result<(), CompositionError> {
        let late = HashMap::new();
        let mut graph = Graph::new(app, self, &late);
        graph.recording = Some(HashMap::new());
        let mut startup = Vec::new();
        let mut commitments = Vec::new();
        let mut direct_failure = None;
        for &(scope, req) in requests {
            let answer = match self.check_request(&mut graph, scope, req) {
                Ok(Some(answer)) => answer,
                Ok(None) => continue,
                // A bare requirement can fail before entering any provider.
                // Keep the first error, but prefer a path naming the consumer.
                Err(error) if graph.active.is_empty() && matches!(req.mode, Mode::Required) => {
                    direct_failure.get_or_insert(error);
                    continue;
                }
                Err(error) => return Err(error),
            };
            if matches!(req.mode, Mode::Startup) {
                startup.extend_from_slice(&answer.providers);
            }
            if matches!(req.mode, Mode::Startup | Mode::Required) {
                commitments.push(Commitment {
                    owner: scope,
                    input: req.input,
                    origin: req.origin,
                    answer,
                });
            }
        }
        if let Some(error) = direct_failure {
            return Err(error);
        }
        for (id, input, starts) in self.fixed_roots(app) {
            graph.check_root(id, input, starts)?;
            if starts {
                startup.push(id);
            }
        }
        // Keep decisions, never execution steps or references into this app.
        let recorded = graph.recording.take().unwrap();
        // Plain installed values precede all factories. The validated graph
        // already ordered factories after their own prerequisites.
        let dependencies = graph.dependencies;
        for (id, position) in graph.completed {
            self.slots[id].order = position + 1;
        }
        for dependency in dependencies {
            if let Some(id) = dependency.slot
                && dependency.selection != Selection::Unselected
            {
                let slot = &mut self.slots[id];
                slot.required |= !dependency.optional;
                slot.all |= dependency.selection == Selection::All;
                if slot.selected_at.is_some() {
                    slot.selection = Selection::Explicit;
                } else if dependency.selection != Selection::All
                    || slot.selection == Selection::Unselected
                {
                    slot.selection = dependency.selection;
                }
            }
        }
        for (id, inputs) in recorded {
            self.slots[id].inputs = inputs;
        }
        for &id in &startup {
            self.slots[id].startup = true;
        }
        for req in &commitments {
            if req.input.need == Need::Context {
                self.slots[req.answer.providers[0]].context = true;
            }
        }
        self.startup = startup;
        self.commitments = commitments;
        Ok(())
    }

    pub fn check_request(
        &self,
        graph: &mut Graph<'_, '_>,
        scope: Scope,
        req: &Requirement,
    ) -> Result<Option<Resolution>, CompositionError> {
        if matches!(req.mode, Mode::Named(_)) && !self.choices.contains_key(&(scope, req.input.id))
        {
            return Ok(None); // overridden module default
        }
        graph.request = "build";
        let result = if matches!(req.mode, Mode::Deferred) {
            self.check_deferred(graph.app, req.input, &mut HashMap::new(), graph.removed)
                .map(|()| None)
        } else {
            graph.resolve(scope, req.input).and_then(|answer| {
                for &id in &answer.providers {
                    if req.input.need == Need::Context {
                        self.check_context(graph.app, id, req.input)?;
                    }
                    graph.use_slot(graph.request, req.input, id, answer.selection)?;
                }
                Ok(Some(answer))
            })
        };
        result.map_err(|cause| CompositionError::Requirement {
            input: req.input.name,
            origin: req.origin,
            via: graph
                .active
                .iter()
                .map(|&id| self.describe(graph.app, id))
                .collect(),
            cause: Box::new(cause),
        })
    }

    // Prove one callable route without committing to it or executing providers.
    // Only explore other deferred choices if this particular route needs them.
    fn check_deferred(
        &self,
        app: &AppBuilder,
        first: Input,
        late: &mut HashMap<TypeId, usize>,
        removed: Scope,
    ) -> Result<(), CompositionError> {
        let needed = if late.contains_key(&first.id) {
            let mut graph = Graph::new(app, self, late);
            graph.removed = removed;
            graph.request = "defer";
            match graph.use_slot(graph.request, first, late[&first.id], Selection::Explicit) {
                Ok(_) => return Ok(()),
                Err(error) => match graph.waiting_for {
                    Some(input) => input,
                    None => return Err(error),
                },
            }
        } else {
            first
        };
        let mut reasons = Vec::new();
        for id in self.visible(None, needed.id) {
            if self.within(id, removed) {
                continue;
            }
            let branch = app
                .segments(&self.slots[id].path)
                .map_while(|name| name)
                .collect::<Vec<_>>()
                .join("/");
            if branch.is_empty() {
                continue;
            }
            let root = self.locate(app, None, &branch);
            let mut matches = self
                .in_branch(None, needed.id, root)
                .filter(|&candidate| !self.within(candidate, removed));
            if matches.next() != Some(id) || matches.next().is_some() {
                continue;
            }
            late.insert(needed.id, id);
            let result = self.check_deferred(app, first, late, removed);
            late.remove(&needed.id);
            match result {
                Ok(()) => return Ok(()),
                Err(error) => reasons.push(format!("{branch}. {error}")),
            }
        }
        Err(CompositionError::NoViableChoice {
            input: needed.name,
            reasons,
        })
    }

    pub fn path(&self, scope: Scope) -> &[usize] {
        scope.map_or(&[], |id| self.slots[id].path.as_slice())
    }

    pub fn within(&self, id: usize, branch: Scope) -> bool {
        branch.is_some_and(|start| (start..self.slots[start].end).contains(&id))
    }

    fn visible_to(&self, id: usize, scope: Scope) -> bool {
        self.slots[id]
            .boundary
            .is_none_or(|start| scope.is_some_and(|owner| self.within(owner, Some(start))))
    }

    pub fn visible(&self, scope: Scope, ty: TypeId) -> impl Iterator<Item = usize> + '_ {
        self.candidates(ty)
            .iter()
            .copied()
            .filter(move |&id| self.visible_to(id, scope))
    }

    pub fn visible_inputs<'a>(
        &'a self,
        app: &'a AppBuilder,
        scope: Scope,
        input: Input,
    ) -> impl Iterator<Item = usize> + 'a {
        self.visible(scope, input.id).filter(move |&id| {
            if input.need != Need::Declarations {
                return true;
            }
            let item = self.item(app, id);
            self.slots[id].setting.is_none()
                && item.value::<Provider>().is_none()
                && item.value::<crate::Managed>().is_none()
        })
    }

    pub fn candidates(&self, id: TypeId) -> &[usize] {
        self.by_type.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn choice(&self, mut scope: Scope, ty: TypeId) -> Option<Choice> {
        loop {
            if let Some(choice) = self.choices.get(&(scope, ty)) {
                return Some(*choice);
            }
            scope = self.slots[scope?].parent;
        }
    }

    // Exact segments only. A branch can also name its one unnamed offer.
    pub fn locate(&self, app: &AppBuilder, scope: Scope, name: &str) -> Scope {
        let mut parent = scope;
        for segment in name.split('/') {
            if segment.is_empty() {
                return None;
            }
            let mut id = parent.map_or(0, |p| p + 1);
            let end = parent.map_or(self.slots.len(), |p| self.slots[p].end);
            while id < end && app.root.at(&self.slots[id].path).name.as_deref() != Some(segment) {
                id = self.slots[id].end;
            }
            if id == end || !self.visible_to(id, scope) {
                return None;
            }
            parent = Some(id);
        }
        parent
    }

    fn in_branch(&self, scope: Scope, ty: TypeId, root: Scope) -> impl Iterator<Item = usize> + '_ {
        self.visible(scope, ty)
            .filter(move |&id| self.within(id, root))
    }

    pub fn named(
        &self,
        app: &AppBuilder,
        scope: Scope,
        input: Input,
        name: &str,
        origin: Site,
    ) -> Result<usize, CompositionError> {
        let root = self.locate(app, scope, name);
        let matches = self.in_branch(scope, input.id, root).collect::<Vec<_>>();
        if let [id] = matches.as_slice() {
            return Ok(*id);
        }
        Err(CompositionError::InvalidSelection {
            input: input.name,
            name: name.to_owned(),
            origin,
            candidates: matches
                .into_iter()
                .map(|id| self.describe(app, id))
                .collect(),
        })
    }

    pub fn branch<'a>(&self, app: &'a AppBuilder, id: usize) -> Option<&'a str> {
        app.root.at(&self.slots[id].path[..1]).name.as_deref()
    }

    pub fn address(&self, app: &AppBuilder, id: usize) -> Option<String> {
        app.segments(&self.slots[id].path)
            .collect::<Option<Vec<_>>>()
            .map(|segments| segments.join("/"))
    }

    pub fn item<'a>(&self, app: &'a AppBuilder, id: usize) -> Installation<'a> {
        let path = &self.slots[id].path;
        Installation {
            scope: app,
            declaration: app.root.at(path),
            path: path.clone(),
        }
    }

    pub fn describe(&self, app: &AppBuilder, id: usize) -> String {
        let item = self.item(app, id);
        format!(
            "{} {:?} at {}",
            app.diagnostic_label(item.path()),
            item.path(),
            item.origin()
        )
    }
}

impl Graph<'_, '_> {
    pub(super) fn check_root(
        &mut self,
        id: usize,
        input: Input,
        starts: bool,
    ) -> Result<(), CompositionError> {
        self.request = "installation";
        // Checking the inputs of an assembly or lazy owner doesn't pick
        // that output for a consumer. Only startup actually requests it.
        let selection = if starts {
            Selection::Unique
        } else {
            Selection::Unselected
        };
        self.use_slot(self.request, input, id, selection)
            .map(|_| ())
    }
}
