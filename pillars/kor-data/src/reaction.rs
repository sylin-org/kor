//! Required work when a record enters, leaves or continues to match a condition.

use crate::Error;
use kor::Contribution;
use linqr::{HasKey, Rule};

/// A durable obligation. The name identifies the recipient across restarts.
/// Offer it with `Module::with` for a model managed by configured databases.
/// Declaring it starts no worker and acquires no resources.
pub struct Reaction<T: HasKey> {
    pub name: String,
    pub when: Rule<T>,
    pub transition: Transition,
}

impl<T: HasKey> Clone for Reaction<T> {
    fn clone(&self) -> Self {
        Self {
            name: self.name.clone(),
            when: self.when.clone(),
            transition: self.transition,
        }
    }
}

impl<T: HasKey> Reaction<T> {
    /// Names are durable identifiers, shared by declarations and stored work.
    pub fn valid_name(name: &str) -> bool {
        !name.trim().is_empty() && !name.contains('\0')
    }
}

pub(super) fn collect<T: HasKey>(
    parts: &[Contribution<'_, Reaction<T>>],
) -> Result<Vec<Reaction<T>>, Error> {
    let mut names = std::collections::BTreeMap::new();
    for part in parts {
        if !Reaction::<T>::valid_name(&part.value.name) {
            return Err(Error::InvalidValue);
        }
        if let Some(first) = names.insert(&part.value.name, part) {
            return Err(Error::DuplicateReaction(
                part.value.name.clone(),
                first.origin,
                part.origin,
            ));
        }
    }
    Ok(names.into_values().map(|part| part.value.clone()).collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    Enter,
    Exit,
    WhileMatching,
}

/// Request work when a previously absent or nonmatching record starts matching.
pub fn on_enter<T: HasKey>(name: impl Into<String>, when: Rule<T>) -> Reaction<T> {
    Reaction {
        name: name.into(),
        when,
        transition: Transition::Enter,
    }
}

/// Request work when a matching record stops matching.
pub fn on_exit<T: HasKey>(name: impl Into<String>, when: Rule<T>) -> Reaction<T> {
    Reaction {
        name: name.into(),
        when,
        transition: Transition::Exit,
    }
}

/// Keep one request for each matching record's latest revision. An edit
/// supersedes the previous request and leaving the condition retires it.
pub fn while_matching<T: HasKey>(name: impl Into<String>, when: Rule<T>) -> Reaction<T> {
    Reaction {
        name: name.into(),
        when,
        transition: Transition::WhileMatching,
    }
}

/// A committed request, identified within its original model binding.
/// Consumers must recheck the source before acting on an old observation.
#[derive(Debug, PartialEq, Eq)]
pub struct Pending<K> {
    pub name: String,
    pub key: K,
    pub revision: i64,
}
