use std::any::{Any, type_name, type_name_of_val};
use std::panic::Location;

use super::CompositionError;

/// Who can discover a contribution. Inspecting the tree always shows every placement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, linqr::Queryable)]
pub enum Visibility {
    /// The enclosing composition can use this offer within any outer local boundary.
    Exported,
    /// Only this declaration's parent module and its descendants can use this offer.
    Local,
}

/// Let a contributor declare host inputs using types private to its crate.
/// Only exported declarations participate. They run once before graph resolution.
pub struct Setup(
    pub(crate) std::sync::Arc<dyn Fn(super::AppBuilder) -> super::AppBuilder + Send + Sync>,
);
impl Setup {
    pub fn new(
        install: impl Fn(super::AppBuilder) -> super::AppBuilder + Send + Sync + 'static,
    ) -> Self {
        Self(std::sync::Arc::new(install))
    }
}

/// A group of contributions that can be composed before a host exists.
///
/// Use an ordinary function to make fresh instances for different apps.
#[derive(Default)]
#[must_use]
pub struct Module {
    #[cfg(feature = "watch")]
    pub(crate) reactions: Vec<crate::Listener>,
    pub(crate) metadata: Option<Box<crate::inventory::Metadata>>,
    pub(crate) facts: Option<std::sync::Arc<Vec<crate::scope::Fact>>>,
    children: Vec<Declaration>,
    pub(crate) config: crate::settings::Config,
    pub(super) requirements: Vec<crate::compose::Requirement>,
}

// A name and source location belong to the declaration in its parent. The
// same factory can be used under different names without knowing either one.
pub(super) struct Declaration {
    pub value: Box<dyn Any + Send + Sync>,
    pub visibility: Visibility,
    pub name: Option<String>,
    pub origin: &'static Location<'static>,
    pub rust_type: &'static str,
    pub active_inputs: std::sync::atomic::AtomicUsize,
}

impl Module {
    /// Start an empty group. Only an [`App`](crate::App) establishes a root scope.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add an owned value or another [`Module`] in declaration order.
    #[track_caller]
    pub fn with(self, child: impl Any + Send + Sync) -> Self {
        self.add(Visibility::Exported, None, child)
    }

    /// Install several contributions in iteration order, each as a direct child.
    #[track_caller]
    pub fn with_all(mut self, children: impl IntoIterator<Item = impl Any + Send + Sync>) -> Self {
        for child in children {
            self = self.with(child);
        }
        self
    }

    /// Keep a contribution and its descendants local to this module.
    /// Siblings inside this module can still use the contribution.
    #[track_caller]
    pub fn local(self, child: impl Any + Send + Sync) -> Self {
        self.add(Visibility::Local, None, child)
    }

    /// Keep several direct children local to this module in iteration order.
    #[track_caller]
    pub fn locals(mut self, children: impl IntoIterator<Item = impl Any + Send + Sync>) -> Self {
        for child in children {
            self = self.local(child);
        }
        self
    }

    /// Name a child in this group. Names must be distinct among siblings.
    #[track_caller]
    pub fn with_named(
        self,
        name: impl Into<String>,
        child: impl Any + Send + Sync,
    ) -> Result<Self, CompositionError> {
        self.add_named(Visibility::Exported, name.into(), child)
    }

    /// Name a local contribution. Local and exported children share one namespace.
    #[track_caller]
    pub fn local_named(
        self,
        name: impl Into<String>,
        child: impl Any + Send + Sync,
    ) -> Result<Self, CompositionError> {
        self.add_named(Visibility::Local, name.into(), child)
    }

    #[track_caller]
    fn add_named(
        self,
        visibility: Visibility,
        name: String,
        child: impl Any + Send + Sync,
    ) -> Result<Self, CompositionError> {
        if name.is_empty() || name.contains('/') {
            return Err(CompositionError::InvalidName {
                name,
                origin: Location::caller(),
            });
        }
        if let Some(first) = self.child_named(&name) {
            return Err(CompositionError::DuplicateName {
                name,
                first: first.origin,
                second: Location::caller(),
            });
        }
        Ok(self.add(visibility, Some(name), child))
    }

    #[track_caller]
    fn add(
        mut self,
        visibility: Visibility,
        name: Option<String>,
        value: impl Any + Send + Sync,
    ) -> Self {
        self.children.push(Declaration {
            name,
            visibility,
            origin: Location::caller(),
            rust_type: type_name_of_val(&value),
            active_inputs: Default::default(),
            value: Box::new(value),
        });
        self
    }

    /// Borrow the only visible value of type `T` in this subtree. Multiple matches
    /// require an explicit choice, regardless of their declaration order.
    pub fn get<T: Any + Send + Sync>(&self) -> Result<&T, CompositionError> {
        let mut matches = self.visible::<T>();
        let value = matches
            .next()
            .ok_or(CompositionError::MissingType(type_name::<T>()))?;
        if matches.next().is_some() {
            return Err(CompositionError::AmbiguousType(type_name::<T>()));
        }
        Ok(value)
    }

    /// Borrow a direct child by its exact name. Descendant names are local
    /// to their own groups.
    pub fn named<T: Any + Send + Sync>(&self, name: &str) -> Result<&T, CompositionError> {
        let child = self
            .child_named(name)
            .ok_or_else(|| CompositionError::MissingName(name.to_owned()))?;
        child
            .value
            .downcast_ref()
            .ok_or_else(|| CompositionError::WrongType {
                name: name.to_owned(),
                expected: type_name::<T>(),
                actual: child.rust_type,
                origin: child.origin,
            })
    }

    fn child_named(&self, name: &str) -> Option<&Declaration> {
        self.children
            .iter()
            .find(|item| item.name.as_deref() == Some(name))
    }

    /// Visit the root, then each module down to the module at `path`.
    pub(crate) fn ancestors<'a>(&'a self, path: &[usize]) -> impl Iterator<Item = &'a Module> {
        std::iter::once(self).chain(path.iter().scan(self, |module, &index| {
            *module = module.children[index]
                .value
                .downcast_ref::<Module>()
                .expect("indexed module");
            Some(*module)
        }))
    }

    // Paths come from walk() on this same immutable composition.
    pub(super) fn at(&self, path: &[usize]) -> &Declaration {
        let (&last, parents) = path.split_last().expect("every installation has a path");
        let group = self.ancestors(parents).last().expect("includes the root");
        &group.children[last]
    }

    pub(super) fn visible<T: Any>(&self) -> impl Iterator<Item = &T> {
        self.walk(false, |item, _| item.value.downcast_ref())
    }

    // Keep one path for the walk. Typed reads don't copy a path per child.
    pub(super) fn walk<'a, T>(
        &'a self,
        include_hidden: bool,
        select: impl Fn(&'a Declaration, &[usize]) -> Option<T>,
    ) -> impl Iterator<Item = T> {
        let mut levels = vec![self.children.iter().enumerate()];
        let mut path = Vec::new();
        std::iter::from_fn(move || {
            loop {
                let Some((index, child)) = levels.last_mut()?.next() else {
                    levels.pop();
                    path.pop();
                    continue;
                };
                // A local child belongs to its parent. From outside that parent
                // skip the entire branch, including anything exported inside it.
                if !include_hidden && !path.is_empty() && child.visibility == Visibility::Local {
                    continue;
                }
                path.push(index);
                let result = select(child, &path);
                if let Some(group) = child.value.downcast_ref::<Module>() {
                    levels.push(group.children.iter().enumerate());
                } else {
                    path.pop();
                }
                if result.is_some() {
                    return result;
                }
            }
        })
    }
}
