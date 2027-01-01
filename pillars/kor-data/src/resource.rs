//! Independent contributions to the name of a managed resource.
use crate::Error;
use kor::{AppBuilder, Contribution, Scope, ScopeError, assemble};
use std::cmp::Reverse;
use std::sync::Arc;

/// Offer with `Module::with`. The declaration applies to all managed models of this host.
#[derive(Clone)]
pub struct ResourcePart {
    position: Position,
    priority: u16,
    read: Arc<dyn Fn() -> Result<Option<String>, ScopeError> + Send + Sync>,
}

/// A position in the name of a physical resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Position {
    Prefix,
    Suffix,
}

/// One resolved contribution. Join its ID with the host's capability inventory.
/// Values can contain customer identifiers. Decide what to disclose before logging.
#[derive(Clone, PartialEq, Eq)]
pub struct NamePart {
    pub id: usize,
    pub position: Position,
    pub priority: u16,
    pub value: String,
}

fn part<T: Send + Sync + 'static>(
    position: Position,
    priority: u16,
    read: fn(&T) -> Option<&str>,
) -> ResourcePart {
    ResourcePart {
        position,
        priority,
        read: Arc::new(move || Ok(read(Scope::get::<T>()?.as_ref()).map(str::to_owned))),
    }
}

/// A required scoped fact may deliberately omit a prefix. Higher priorities come first.
pub fn prefix<T: Send + Sync + 'static>(
    priority: u16,
    read: fn(&T) -> Option<&str>,
) -> ResourcePart {
    part(Position::Prefix, priority, read)
}

/// Add a suffix after the partition path. Priorities order contributions on this side only.
pub fn suffix<T: Send + Sync + 'static>(
    priority: u16,
    read: fn(&T) -> Option<&str>,
) -> ResourcePart {
    part(Position::Suffix, priority, read)
}

struct Installed;
struct Plan(Vec<(usize, ResourcePart)>);

pub(super) fn install(app: AppBuilder) -> AppBuilder {
    if app.values::<Installed>().next().is_some() {
        return app;
    }
    app.with(Installed)
        .with(assemble(plan))
        .context_from::<Plan>()
}

fn plan(inputs: &[Contribution<'_, ResourcePart>]) -> Result<Plan, Error> {
    let mut parts: Vec<_> = inputs.iter().collect();
    let key = |r: &ResourcePart| (r.position, Reverse(r.priority));
    parts.sort_by_key(|c| key(c.value));
    for pair in parts.windows(2) {
        if key(pair[0].value) == key(pair[1].value) {
            return Err(Error::ResourceConflict(pair[0].origin, pair[1].origin));
        }
    }
    Ok(Plan(
        parts.into_iter().map(|c| (c.id, c.value.clone())).collect(),
    ))
}

/// Portable model name, before native overrides or scoped name parts.
/// A family can take the final segment or retain the complete namespace.
pub fn resource_name<T: crate::Entity>() -> Result<Option<&'static str>, Error> {
    let name = T::schema().note("kor.data", "name");
    if name.is_some_and(|value| !value.split('.').all(slug)) {
        return Err(Error::InvalidValue);
    }
    Ok(name)
}

#[derive(Default, PartialEq, Eq)]
pub(super) struct ResolvedName {
    pub names: Vec<NamePart>,
    pub name: Option<&'static str>,
    pub legacy: bool,
}

fn slug(value: &str) -> bool {
    value.split('_').all(|word| {
        !word.is_empty()
            && word
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    })
}

impl ResolvedName {
    // The first word of the model delimits prefixes. A single separator
    // introduces the path, doubled separators introduce additional suffixes.
    // Fall back to the tagged identity for anything outside this grammar.
    pub fn render(&self, base: &str, separator: char, path: &[String]) -> Option<String> {
        if self.legacy
            || !base.split('.').all(slug)
            || !separator.is_ascii_punctuation()
            || separator == '.'
            || path.len() > 1
            || path.first().is_some_and(|p| !slug(p))
        {
            return None;
        }
        let mut result = String::new();
        let first = base.split(separator).next()?;
        for part in self.names.iter().filter(|n| n.position == Position::Prefix) {
            if !slug(&part.value) || part.value.contains(separator) || part.value == first {
                return None;
            }
            result.push_str(&part.value);
            result.push(separator);
        }
        result.push_str(base);
        if let Some(path) = path.first() {
            result.push(separator);
            result.push_str(path);
        }
        for part in self.names.iter().filter(|n| n.position == Position::Suffix) {
            if !slug(&part.value) {
                return None;
            }
            result.push(separator);
            result.push(separator);
            result.push_str(&part.value);
        }
        (!result.contains("__k_")).then_some(result)
    }
}

pub(super) fn resolve() -> Result<ResolvedName, Error> {
    let plan = Scope::get::<Plan>().map_err(Error::Scope)?;
    let mut resource = ResolvedName::default();
    for (id, part) in &plan.0 {
        if let Some(value) = (part.read)().map_err(Error::Scope)? {
            resource.names.push(NamePart {
                id: *id,
                position: part.position,
                priority: part.priority,
                value,
            });
        }
    }
    Ok(resource)
}

pub(super) fn varies() -> Result<bool, Error> {
    Ok(!Scope::get::<Plan>().map_err(Error::Scope)?.0.is_empty())
}
