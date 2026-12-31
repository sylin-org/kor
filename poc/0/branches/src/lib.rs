#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use kor::{Module, ScopeKey};
use std::collections::{HashMap, HashSet};

/// The account confirmed for this request.
#[derive(Clone)]
pub struct Account(pub String);

/// A branch the directory confirmed for the caller.
#[derive(Clone)]
pub struct Membership {
    branch: String,
}

/// The people and branches known to one account.
pub struct Directory {
    members: HashMap<String, HashSet<String>>,
}

impl Directory {
    pub fn new<'a>(entries: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let mut members = HashMap::<String, HashSet<String>>::new();
        for (person, branch) in entries {
            members
                .entry(person.to_owned())
                .or_default()
                .insert(branch.to_owned());
        }
        Self { members }
    }

    pub fn membership(&self, person: &str, branch: &str) -> Option<Membership> {
        let branch = self.members.get(person)?.get(branch)?;
        Some(Membership {
            branch: branch.clone(),
        })
    }
}

/// Require a confirmed account for this subject.
pub fn by_tenant<T: 'static>() -> ScopeKey<T> {
    ScopeKey::new("tenant", |account: &Account| account.0.clone())
}

/// Require a confirmed branch for this subject.
pub fn by_branch<T: 'static>() -> ScopeKey<T> {
    ScopeKey::new("branch", |membership: &Membership| {
        membership.branch.clone()
    })
}

/// Separate this subject by both account and branch.
pub fn branches<T: 'static>() -> Module {
    Module::new().with(by_tenant::<T>()).with(by_branch::<T>())
}
