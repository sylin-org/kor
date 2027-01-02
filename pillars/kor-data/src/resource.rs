//! Independent contributions to the name of a managed resource.
use crate::Error;
use kor::{AppBuilder, Contribution, Scope, ScopeInput, assemble};

/// Offer with `Module::with`. The declaration applies to all managed models of this host.
#[derive(Clone)]
pub struct ResourcePart {
    position: Position,
    input: ScopeInput<Option<String>>,
}

/// A position in the name of a physical resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Position {
    OuterPrefix,
    Prefix,
    Suffix,
    OuterSuffix,
}

impl ResourcePart {
    /// Read changing state on every use instead of taking a scoped snapshot.
    #[must_use]
    pub fn live(mut self) -> Self {
        self.input = self.input.live();
        self
    }

    /// Put this contribution outside the ordinary prefix or suffix.
    #[must_use]
    pub fn outer(mut self) -> Self {
        self.position = match self.position {
            Position::OuterPrefix | Position::Prefix => Position::OuterPrefix,
            Position::OuterSuffix | Position::Suffix => Position::OuterSuffix,
        };
        self
    }
}

/// One resolved contribution. Join its ID with the host's capability inventory.
/// Values can contain customer identifiers. Decide what to disclose before logging.
#[derive(Clone, PartialEq, Eq)]
pub struct NamePart {
    pub id: usize,
    pub position: Position,
    pub value: String,
}

fn part<T: Send + Sync + 'static>(
    position: Position,
    read: fn(&T) -> Option<&str>,
) -> ResourcePart {
    ResourcePart {
        position,
        input: ScopeInput::new(move |input: &T| read(input).map(str::to_owned)),
    }
}

/// Contribute a prefix while the input is present.
pub fn prefix<T: Send + Sync + 'static>(read: fn(&T) -> Option<&str>) -> ResourcePart {
    part(Position::Prefix, read)
}

/// Add a suffix after the partition path.
pub fn suffix<T: Send + Sync + 'static>(read: fn(&T) -> Option<&str>) -> ResourcePart {
    part(Position::Suffix, read)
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
    parts.sort_by_key(|c| c.value.position);
    for pair in parts.windows(2) {
        if pair[0].value.position == pair[1].value.position {
            return Err(Error::ResourceConflict(pair[0].origin, pair[1].origin));
        }
    }
    Ok(Plan(
        parts
            .into_iter()
            .map(|c| {
                (
                    c.id,
                    ResourcePart {
                        position: c.value.position,
                        input: c.bind_optional(&c.value.input),
                    },
                )
            })
            .collect(),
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
    pub requires_tagged_name: bool,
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
        if self.requires_tagged_name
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
        for part in self
            .names
            .iter()
            .filter(|n| matches!(n.position, Position::Prefix | Position::OuterPrefix))
        {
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
        for part in self
            .names
            .iter()
            .filter(|n| matches!(n.position, Position::Suffix | Position::OuterSuffix))
        {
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
        let choice = match part.input.read() {
            Ok(choice) => choice,
            Err(kor::ScopeError::Missing { .. }) => continue,
            Err(error) => return Err(Error::Scope(error)),
        };
        if let Some(value) = choice.as_ref() {
            resource.names.push(NamePart {
                id: *id,
                position: part.position,
                value: value.clone(),
            });
        }
    }
    Ok(resource)
}

pub(super) fn varies() -> Result<bool, Error> {
    Ok(!Scope::get::<Plan>().map_err(Error::Scope)?.0.is_empty())
}
