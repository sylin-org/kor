//! Resolve the identity of one use before asking a family to choose a layout.
use crate::{Error, Tenant};
use kor::{AppBuilder, Contribution, Scope, ScopeError, assemble};
use std::marker::PhantomData;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Default)]
struct Path(Vec<String>);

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

impl PartitionScope {
    /// Start at the root instead of under the current partition.
    pub fn replace(mut self) -> Self {
        self.replace = true;
        self
    }

    pub async fn scope<F: Future>(self, work: F) -> Result<F::Output, ScopeError> {
        let scope = Scope::current()?;
        let mut path = if self.replace {
            Path::default()
        } else {
            Scope::get::<Path>().as_deref().cloned().unwrap_or_default()
        };
        if let Some(part) = self.part {
            path.0.push(part);
        }
        scope.carry(work).with(path).await
    }
}

type Resolve = dyn Fn(&Partition) -> Result<Option<String>, Error> + Send + Sync;

/// Add one independent component to a model's table or collection name.
pub struct Container<T> {
    name: &'static str,
    key: bool,
    resolve: Arc<Resolve>,
    model: PhantomData<fn() -> T>,
}

impl<T> Container<T> {
    /// Use a scope key as a name component for selected allocations.
    /// Remaining keys still constrain the rows or documents.
    pub fn by_key(
        name: &'static str,
        when: impl Fn(&Partition) -> bool + Send + Sync + 'static,
    ) -> Self {
        Self {
            name,
            key: true,
            resolve: Arc::new(move |scope| {
                let value = scope.get(name).ok_or(Error::Incompatible)?;
                Ok(when(scope).then(|| value.to_owned()))
            }),
            model: PhantomData,
        }
    }

    /// An additional name never discharges an existing scope requirement.
    pub fn suffix(
        name: &'static str,
        resolve: impl Fn(&Partition) -> Result<Option<String>, Error> + Send + Sync + 'static,
    ) -> Self {
        Self {
            name,
            key: false,
            resolve: Arc::new(resolve),
            model: PhantomData,
        }
    }
}

struct Names<T>(Arc<OnceLock<Vec<Container<T>>>>);

pub(super) fn install<T: 'static>(app: AppBuilder) -> AppBuilder {
    let slot = Arc::new(OnceLock::new());
    app.context(Names::<T>(slot.clone())).with(assemble(
        move |parts: &[Contribution<'_, Container<T>>]| {
            let mut names: Vec<Container<T>> = parts
                .iter()
                .map(|part| {
                    let c = part.value;
                    Container {
                        name: c.name,
                        key: c.key,
                        resolve: c.resolve.clone(),
                        model: PhantomData,
                    }
                })
                .collect();
            names.sort_by_key(|n| n.name);
            if names.iter().any(|n| n.name.is_empty())
                || names.windows(2).any(|p| p[0].name == p[1].name)
            {
                return Err(Error::AmbiguousContainer(std::any::type_name::<T>()));
            }
            slot.set(names).map_err(|_| Error::Incompatible)?;
            Ok(Names::<T>(slot.clone()))
        },
    ))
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
            dedicated: None,
            owner: None,
        }
    }

    /// Resolve the declared shape for an explicit table or collection. No
    /// subject, membership lookup, or fabricated key value is needed. A
    /// runtime-dependent name cannot be inferred from a declaration alone.
    /// Only a call outside a host has no declarations at all.
    pub fn declared<T: 'static>() -> Result<Option<Self>, Error> {
        let keys = match crate::scope_keys::<T>() {
            Err(kor::ScopeError::Outside) => return Ok(None),
            result => result.map_err(Error::Scope)?,
        };
        if !contributions::<T>()?
            .0
            .get()
            .ok_or(Error::NoSource)?
            .is_empty()
        {
            // With no keys, a contributor can resolve its name using exactly
            // the same empty set of facts as an ordinary operation.
            if keys.names().len() == 0 {
                return resolve::<T>(Self::new(None, vec![])).map(Some);
            }
            return Err(Error::IncompleteCoverage);
        }
        let mut shape = Self::new(
            None,
            keys.names().map(|name| (name, String::new())).collect(),
        );
        shape.facts = Arc::default();
        shape.add_path()?;
        Ok(Some(shape))
    }

    fn add_path(&mut self) -> Result<(), Error> {
        if let Ok(path) = Scope::get::<Path>() {
            for part in &path.0 {
                self.component("p", None, part)?;
            }
        }
        Ok(())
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
        if base.to_ascii_lowercase().contains("__k_") || (fixed && self.has_name()) {
            return Err(Error::Incompatible);
        }
        Ok(format!("{base}{}", self.suffix))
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

fn contributions<T: 'static>() -> Result<Arc<Names<T>>, Error> {
    Scope::get::<Names<T>>().map_err(Error::Scope)
}

pub(super) fn current<T: 'static>() -> Result<Partition, Error> {
    let keys = crate::scope_keys::<T>()
        .and_then(|keys| keys.current())
        .map_err(Error::Scope)?;
    let tenant = Scope::get::<Tenant>().ok().map(|t| *t);
    resolve::<T>(Partition::new(tenant, keys))
}

pub(super) fn resolve<T: 'static>(mut partition: Partition) -> Result<Partition, Error> {
    let names = contributions::<T>()?;
    // Evaluate every author against the same facts before realizing any of them.
    let mut active = Vec::new();
    for c in names.0.get().ok_or(Error::NoSource)? {
        if let Some(value) = (c.resolve)(&partition)? {
            active.push((c, value));
        }
    }
    for (c, value) in active {
        if c.key {
            partition.discharge(c.name)?;
        }
        partition.component(if c.key { "s" } else { "n" }, Some(c.name), &value)?;
    }
    partition.add_path()?;
    Ok(partition)
}

/// Does this use need container identity? An external index that cannot carry
/// this identity must refuse even if the current key set is empty.
pub fn uses_containers<T: 'static>() -> bool {
    Scope::get::<Path>().is_ok_and(|path| !path.0.is_empty())
        || Scope::get::<Names<T>>()
            .is_ok_and(|names| names.0.get().is_some_and(|all| !all.is_empty()))
}
