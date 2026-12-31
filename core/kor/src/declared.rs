//! Declaration evidence for the entity and value attributes. A concrete
//! value knows its own fields, even if LinqR does not query all of them.
//! Other types contribute one leaf. This keeps scalar aliases transparent
//! and leaves an unverified nested struct visibly incomplete.
use linqr::policy::{Policy, RuleError};
use std::marker::PhantomData;

pub trait Embedded {
    fn paths() -> Vec<Vec<&'static str>>;

    // None distinguishes an unknown path from an unmarked child of a
    // protected parent. Handwritten values can supply just their leaves.
    fn protection(path: &[&str]) -> Option<bool> {
        Self::paths()
            .iter()
            .any(|p| p.starts_with(path))
            .then_some(false)
    }
}

impl<T: Embedded> Embedded for Option<T> {
    fn paths() -> Vec<Vec<&'static str>> {
        T::paths()
    }

    fn protection(path: &[&str]) -> Option<bool> {
        T::protection(path)
    }
}

pub struct Field<T>(PhantomData<fn() -> T>);

pub fn field<T>() -> Field<T> {
    Field(PhantomData)
}

pub trait Declare {
    fn protection(self, path: &[&str], marked: bool) -> Option<bool>;
    fn declare(self, name: &'static str, into: &mut Vec<Vec<&'static str>>);
}

// Method resolution runs at the concrete field declaration. A known
// value uses both borrows. A scalar needs just one.
impl<T: Embedded> Declare for &&Field<T> {
    fn protection(self, path: &[&str], marked: bool) -> Option<bool> {
        if path.is_empty() {
            Some(marked)
        } else {
            T::protection(path).map(|child| marked || child)
        }
    }

    fn declare(self, name: &'static str, into: &mut Vec<Vec<&'static str>>) {
        for mut path in T::paths() {
            path.insert(0, name);
            into.push(path);
        }
    }
}

impl<T> Declare for &Field<T> {
    fn protection(self, path: &[&str], marked: bool) -> Option<bool> {
        path.is_empty().then_some(marked)
    }

    fn declare(self, name: &'static str, into: &mut Vec<Vec<&'static str>>) {
        into.push(vec![name]);
    }
}

// Resolve at the concrete struct, before a generic application receives T.
// An entity may have no annotated impl. A second source of local invariants
// is a conflicting impl, independent of macro expansion order.
pub trait Invariants: super::Entity {
    fn invariants() -> Result<Policy<Self>, RuleError>;
}

pub trait PolicySource<T: super::Entity> {
    fn local_policy(self) -> Result<Policy<T>, RuleError>;
}

impl<T: Invariants> PolicySource<T> for &&Field<T> {
    fn local_policy(self) -> Result<Policy<T>, RuleError> {
        T::invariants()
    }
}

impl<T: super::Entity> PolicySource<T> for &Field<T> {
    fn local_policy(self) -> Result<Policy<T>, RuleError> {
        Ok(Policy::new())
    }
}
