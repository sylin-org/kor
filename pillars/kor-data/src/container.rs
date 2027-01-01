//! Resolve the identity of one use before asking a family to choose a layout.
use crate::{Error, NamePart, Position, Tenant, resource};
use kor::{AppBuilder, Contribution, Scope, ScopeError, assemble};
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::sync::Arc;

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Path(Vec<String>);

/// A change to the current partition. Other scope facts are inherited.
#[must_use]
pub struct PartitionScope {
    part: Option<String>,
    replace: bool,
}

/// Enter a child of the current partition.
pub fn partition(part: impl Into<String>) -> PartitionScope {
    PartitionScope {
        part: Some(part.into()),
        replace: false,
    }
}

/// Temporarily use the ordinary partition, keeping other naming contributions.
pub fn unpartitioned() -> PartitionScope {
    PartitionScope {
        part: None,
        replace: true,
    }
}

/// Run a fallible Data operation with a temporary partition selection.
/// A surrounding transaction stays in force. Success, failure and cancellation
/// all leave the outer operation's selection untouched.
pub async fn with<T>(
    selection: PartitionScope,
    work: impl IntoFuture<Output = Result<T, Error>>,
) -> Result<T, Error> {
    selection
        .scope(work.into_future())
        .await
        .map_err(Error::Scope)?
}

impl PartitionScope {
    /// Start at the root instead of under the current partition.
    pub fn replace(mut self) -> Self {
        self.replace = true;
        self
    }

    pub async fn scope<F: Future>(self, work: F) -> Result<F::Output, ScopeError> {
        let scope = Scope::current()?;
        scope.carry(work).with(self.resolve(None)).await
    }

    pub(super) fn resolve(self, prior: Option<Path>) -> Path {
        let mut path = if self.replace {
            Path::default()
        } else {
            prior.unwrap_or_else(|| Scope::get::<Path>().as_deref().cloned().unwrap_or_default())
        };
        if let Some(part) = self.part {
            path.0.push(part);
        }
        path
    }
}

type Resolve = dyn Fn(&Partition) -> Result<Option<String>, Error> + Send + Sync;
type Discriminate = dyn Fn() -> Result<String, ScopeError> + Send + Sync;

enum Component {
    Discriminator(Arc<Discriminate>),
    Name { by_key: bool, resolve: Arc<Resolve> },
}

/// Contribute to a model's physical mapping. An allocation may isolate a
/// discriminator in the database, in the container name or in the records.
pub struct Container<T> {
    name: &'static str,
    component: Component,
    model: PhantomData<fn() -> T>,
}

impl<T> Container<T> {
    /// Separate records by a required value. The stable name is part of the
    /// persisted layout. Resolve the value at use, before choosing a store.
    pub fn discriminator(
        name: &'static str,
        value: impl Fn() -> Result<String, ScopeError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            name,
            component: Component::Discriminator(Arc::new(value)),
            model: PhantomData,
        }
    }

    /// Separate selected allocations by name instead of storing this
    /// discriminator in every record. Its value remains required.
    pub fn by_key(
        name: &'static str,
        when: impl Fn(&Partition) -> bool + Send + Sync + 'static,
    ) -> Self {
        Self {
            name,
            component: Component::Name {
                by_key: true,
                resolve: Arc::new(move |scope| {
                    let value = scope.get(name).ok_or(Error::Incompatible)?;
                    Ok(when(scope).then(|| value.to_owned()))
                }),
            },
            model: PhantomData,
        }
    }

    /// An additional name never discharges an existing discriminator.
    pub fn suffix(
        name: &'static str,
        resolve: impl Fn(&Partition) -> Result<Option<String>, Error> + Send + Sync + 'static,
    ) -> Self {
        Self {
            name,
            component: Component::Name {
                by_key: false,
                resolve: Arc::new(resolve),
            },
            model: PhantomData,
        }
    }
}

struct Mapping<T> {
    name: Option<&'static str>,
    fields: BTreeMap<&'static str, Arc<Discriminate>>,
    names: BTreeMap<&'static str, (bool, Arc<Resolve>)>,
    model: PhantomData<fn() -> T>,
}

pub(super) fn install<T: crate::Entity>(app: AppBuilder) -> AppBuilder {
    app.with(assemble(|parts: &[Contribution<'_, Container<T>>]| {
        let mut mapping = Mapping::<T> {
            name: resource::resource_name::<T>()?,
            fields: BTreeMap::new(),
            names: BTreeMap::new(),
            model: PhantomData,
        };
        for part in parts {
            let Container {
                name, component, ..
            } = part.value;
            let duplicate = match component {
                Component::Discriminator(value) => {
                    mapping.fields.insert(name, value.clone()).is_some()
                }
                Component::Name { by_key, resolve } => mapping
                    .names
                    .insert(name, (*by_key, resolve.clone()))
                    .is_some(),
            };
            if name.is_empty() || duplicate {
                return Err(Error::AmbiguousContainer(std::any::type_name::<T>(), name));
            }
        }
        if mapping
            .names
            .iter()
            .any(|(name, (by_key, _))| *by_key && !mapping.fields.contains_key(name))
        {
            return Err(Error::Incompatible);
        }
        Ok(mapping)
    }))
    .context_from::<Mapping<T>>()
}

type Keys = Arc<[(&'static str, String)]>;

/// Identity and physical requirements of one operation. `get` sees every
/// original coordinate. `keys` contains only the fields still owed by the family.
#[derive(Clone, PartialEq, Eq)]
pub struct Partition {
    pub tenant: Option<Tenant>,
    pub keys: Keys,
    pub(crate) facts: Keys,
    suffix: String,
    resource: Option<Arc<resource::ResolvedName>>,
    path: Option<Arc<Path>>,
    path_start: Option<usize>,
    dedicated: Option<&'static str>,
    owner: Option<String>,
}

impl Partition {
    pub(crate) fn new(tenant: Option<Tenant>, keys: Vec<(&'static str, String)>) -> Self {
        let facts: Keys = keys.into();
        Self {
            tenant,
            keys: facts.clone(),
            facts,
            suffix: String::new(),
            resource: None,
            path: None,
            path_start: None,
            dedicated: None,
            owner: None,
        }
    }

    /// Resolve the declared shape for an explicit table or collection. No
    /// subject, membership lookup, or fabricated key value is needed. A
    /// runtime-dependent name cannot be inferred from a declaration alone.
    /// Only a call outside a host has no declarations at all.
    pub fn declared<T: 'static>() -> Result<Option<Self>, Error> {
        let mapping = match mapping::<T>() {
            Err(Error::Scope(ScopeError::Outside)) => return Ok(None),
            result => result?,
        };
        if !mapping.names.is_empty() {
            if mapping.fields.is_empty() {
                return mapping.resolve(Self::new(None, vec![])).map(Some);
            }
            return Err(Error::IncompleteCoverage);
        }
        let mut shape = Self::new(
            None,
            mapping
                .fields
                .keys()
                .map(|&name| (name, String::new()))
                .collect(),
        );
        shape.facts = Arc::default();
        mapping.resolve(shape).map(Some)
    }

    fn add_path(&mut self) -> Result<(), Error> {
        if let Ok(path) = Scope::get::<Path>() {
            for part in &path.0 {
                self.path_start.get_or_insert(self.suffix.len());
                self.component("p", None, part)?;
            }
            if !path.0.is_empty() {
                self.path = Some(path);
            }
        }
        Ok(())
    }

    /// A destination may change the built-in path alone. Compare the entire
    /// remaining mapping, including facts realized by a database or a name.
    pub(crate) fn different_path_only(&self, other: &Self) -> bool {
        fn without_path(partition: &Partition) -> Partition {
            let mut base = partition.clone();
            base.path = None;
            if let Some(start) = base.path_start.take() {
                base.suffix.truncate(start);
            }
            base
        }
        self.suffix != other.suffix && without_path(self) == without_path(other)
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.facts
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.as_str())
    }
    pub fn has_tenant(&self) -> bool {
        self.tenant.is_some()
    }
    /// Does this operation need the same physical layout? Values of row
    /// predicates and the provenance of a name belong to the current operation.
    pub fn same_layout(&self, other: &Self) -> bool {
        self.suffix == other.suffix
            && self.owner == other.owner
            && self.has_tenant() == other.has_tenant()
            && self
                .keys
                .iter()
                .map(|k| k.0)
                .eq(other.keys.iter().map(|k| k.0))
    }
    pub fn has_name(&self) -> bool {
        !self.suffix.is_empty()
    }
    pub fn owner(&self) -> Option<&str> {
        self.owner.as_deref()
    }
    /// A conditional name can vary within one value of the unique axis,
    /// even if the component itself contains that value. Only an independently
    /// assigned resource can currently prove that all rows stay together.
    pub fn is_split(&self, axis: &str) -> bool {
        self.has_name() || self.dedicated.is_some_and(|key| key != axis)
    }

    /// Return a distinct name even on a provider with case-insensitive identifiers.
    /// The family checks its own length and character limits before dispatch.
    pub fn relation(&self, base: &str, fixed: bool) -> Result<String, Error> {
        self.identifier(base, fixed, '_')
    }

    /// Contributions in effective order, with declaration sites for an explanation.
    pub fn name_parts(&self) -> &[NamePart] {
        self.resource.as_ref().map_or(&[], |r| &r.names)
    }

    /// Join this family's chosen base name with the resolved name parts.
    pub fn identifier(&self, base: &str, fixed: bool, separator: char) -> Result<String, Error> {
        if base.to_ascii_lowercase().contains("__k_") || (fixed && self.has_name()) {
            return Err(Error::Incompatible);
        }
        if !fixed
            && let Some(resource) = &self.resource
            && let Some(name) = resource.render(base, separator, self.path())
        {
            return Ok(name);
        }
        Ok(format!("{base}{}", self.suffix))
    }

    /// The declared portable model name. A native override can take precedence.
    pub fn resource_name(&self) -> Option<&'static str> {
        self.resource.as_ref().and_then(|r| r.name)
    }

    /// Ordered path before family encoding.
    pub fn path(&self) -> &[String] {
        self.path.as_ref().map_or(&[], |p| &p.0)
    }

    fn discharge(&mut self, axis: &'static str) -> Result<(), Error> {
        if !self.keys.iter().any(|(key, _)| *key == axis) {
            return Err(Error::Incompatible);
        }
        self.keys = self
            .keys
            .iter()
            .filter(|(key, _)| *key != axis)
            .cloned()
            .collect();
        Ok(())
    }

    pub(super) fn dedicate(&mut self, axis: &'static str, value: &str) -> Result<(), Error> {
        if self.get(axis) != Some(value) {
            return Err(Error::StoreDenied);
        }
        self.assign(axis, value)
    }

    pub(super) fn assign(&mut self, axis: &'static str, value: &str) -> Result<(), Error> {
        self.discharge(axis)?;
        self.dedicated = Some(axis);
        self.owner = Some(ownership(axis, value)?);
        Ok(())
    }

    fn component(&mut self, tag: &str, name: Option<&str>, value: &str) -> Result<(), Error> {
        if value.is_empty() {
            return Err(Error::InvalidValue);
        }
        self.suffix.push_str("__k_");
        self.suffix.push_str(tag);
        if let Some(name) = name {
            encode(&mut self.suffix, name);
            self.suffix.push('_');
        }
        encode(&mut self.suffix, value);
        Ok(())
    }

    // A shared first use needs names, never the first caller's row values.
    pub(super) fn shape(&self) -> Self {
        let mut shape = self.clone();
        shape.keys = self
            .keys
            .iter()
            .map(|(name, _)| (*name, String::new()))
            .collect();
        shape.facts = Arc::default();
        shape
    }

    pub(super) fn suffix(&self) -> &str {
        &self.suffix
    }
}

// Separators and ASCII case must survive both SQLite and PostgreSQL.
// Escape the escape character too, so the encoding is injective.
fn encode(target: &mut String, value: &str) {
    use std::fmt::Write;
    for byte in value.bytes() {
        if (byte.is_ascii_lowercase() && byte != b'x') || byte.is_ascii_digit() {
            target.push(byte as char);
        } else {
            write!(target, "x{byte:02x}").unwrap();
        }
    }
}

/// A stable, unambiguous ownership value for the family's allocation check.
pub fn ownership(axis: &str, value: &str) -> Result<String, Error> {
    if axis.is_empty() || value.is_empty() || axis.contains('\0') || value.contains('\0') {
        return Err(Error::InvalidValue);
    }
    Ok(format!("{}:{axis}{value}", axis.len()))
}

fn mapping<T: 'static>() -> Result<Arc<Mapping<T>>, Error> {
    crate::assembled::<T, _>(Error::NoSource)
}

pub(super) fn current<T: 'static>() -> Result<Partition, Error> {
    let mapping = mapping::<T>()?;
    let keys = mapping
        .fields
        .iter()
        .map(|(&name, value)| Ok((name, value().map_err(Error::Scope)?)))
        .collect::<Result<_, Error>>()?;
    let tenant = Scope::get::<Tenant>().ok().map(|t| *t);
    mapping.resolve(Partition::new(tenant, keys))
}

/// An administrator supplies published coordinates without impersonating a member.
pub(super) fn explicit<T: 'static>(keys: Vec<(&'static str, String)>) -> Result<Partition, Error> {
    let mapping = mapping::<T>()?;
    if !mapping
        .fields
        .keys()
        .copied()
        .eq(keys.iter().map(|(name, _)| *name))
    {
        return Err(Error::IncompleteCoverage);
    }
    mapping.resolve(Partition::new(None, keys))
}

impl<T> Mapping<T> {
    fn resolve(&self, mut partition: Partition) -> Result<Partition, Error> {
        // Every author sees the same facts before any are discharged.
        let mut active = Vec::new();
        for (&name, (by_key, resolve)) in &self.names {
            if let Some(value) = resolve(&partition)? {
                active.push((name, *by_key, value));
            }
        }
        for (name, by_key, value) in active {
            if by_key {
                partition.discharge(name)?;
            }
            partition.component(if by_key { "s" } else { "n" }, Some(name), &value)?;
        }
        let mut resolved = resource::resolve()?;
        resolved.name = self.name;
        resolved.legacy = !partition.suffix.is_empty();
        for part in &resolved.names {
            let tag = match part.position {
                Position::Prefix => "b",
                Position::Suffix => "a",
            };
            partition.component(tag, None, &part.value)?;
        }
        if resolved.name.is_some() || !resolved.names.is_empty() {
            partition.resource = Some(Arc::new(resolved));
        }
        partition.add_path()?;
        Ok(partition)
    }
}

/// Does the managed mapping need identity beyond the legacy tenant and ID?
/// An external index must also refuse an unbound or closed host.
pub fn uses_containers<T: 'static>() -> Result<bool, Error> {
    let mapping = mapping::<T>()?;
    Ok(!mapping.fields.is_empty()
        || !mapping.names.is_empty()
        || resource::varies()?
        || Scope::get::<Path>().is_ok_and(|path| !path.0.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    fn here(account: &str, market: &str) -> Result<Partition, Error> {
        let mut place = Partition::new(
            Some(Tenant(7)),
            vec![("tenant", account.into()), ("region", "north".into())],
        );
        place.dedicate("tenant", account)?;
        place.component("n", Some("market"), market)?;
        place.add_path()?;
        Ok(place)
    }

    #[test]
    fn only_the_builtin_path_may_differ() {
        let app = kor::App::builder().build().unwrap();
        let run = app.scope(async {
            let ordinary = here("a", "home")?;
            let archive = with(partition("archive"), async {
                let archive = here("a", "home")?;
                assert!(ordinary.different_path_only(&archive));
                assert!(!ordinary.different_path_only(&here("b", "home")?));
                assert!(!ordinary.different_path_only(&here("a", "other")?));

                let mut tenant = archive.clone();
                tenant.tenant = None;
                assert!(!ordinary.different_path_only(&tenant));
                let mut fields = archive.clone();
                fields.keys = Arc::default();
                assert!(!ordinary.different_path_only(&fields));

                let nested = with(partition("2026"), async { here("a", "home") }).await?;
                assert!(archive.different_path_only(&nested));
                let same =
                    with(partition("archive").replace(), async { here("a", "home") }).await?;
                assert!(!archive.different_path_only(&same));
                let fail = with(unpartitioned(), async {
                    assert!(ordinary == here("a", "home")?);
                    Err::<(), _>(Error::Conflict)
                })
                .await;
                assert!(matches!(fail, Err(Error::Conflict)));
                assert!(archive == here("a", "home")?);

                let canceled = with(unpartitioned(), async {
                    assert!(ordinary == here("a", "home")?);
                    std::future::pending::<Result<(), Error>>().await
                });
                assert!(
                    pin!(canceled)
                        .poll(&mut Context::from_waker(Waker::noop()))
                        .is_pending()
                );
                assert!(archive == here("a", "home")?);
                Ok(archive)
            })
            .await?;
            assert!(archive.different_path_only(&here("a", "home")?));
            Ok::<_, Error>(())
        });
        assert!(matches!(
            pin!(run).poll(&mut Context::from_waker(Waker::noop())),
            Poll::Ready(Ok(Ok(())))
        ));
    }
}
