//! Required work when a record enters, leaves or continues to match a condition.

use crate::Tenant;
use linqr::{HasKey, Rule};

/// A durable obligation. The name identifies the recipient across restarts.
/// Declaring it starts no worker and acquires no resources.
pub struct Reaction<T: HasKey> {
    pub name: String,
    pub when: Rule<T>,
    pub transition: Transition,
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
    pub tenant: Tenant,
    pub name: String,
    pub key: K,
    pub revision: i64,
}
