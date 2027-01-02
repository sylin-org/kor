#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use kor::{Module, Scope, ScopeError};
use kor_data::Container;
use std::collections::{HashMap, HashSet};

/// The account confirmed for this request.
#[derive(Clone)]
pub struct Account(pub String);

/// A branch the directory confirmed for the caller.
#[derive(Clone)]
pub struct Membership {
    branch: String,
}

impl Membership {
    pub fn branch(&self) -> &str {
        &self.branch
    }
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

/// Look up the confirmed account at use.
pub fn account() -> Result<String, ScopeError> {
    Ok(Scope::get::<Account>()?.0.clone())
}

/// Look up the confirmed branch at use.
pub fn branch() -> Result<String, ScopeError> {
    Ok(Scope::get::<Membership>()?.branch.clone())
}

/// Separate records by both account and branch.
pub fn branches<T: 'static>() -> Module {
    Module::new()
        .with(Container::<T>::discriminator("account", account))
        .with(Container::<T>::discriminator("branch", branch))
}

/// Install the same separation for records and their named attachments.
#[cfg(feature = "files")]
pub fn with_attachments<T: Send + Sync + 'static>(
    app: kor::AppBuilder,
    library: p1_library::Library,
) -> kor::AppBuilder {
    use p1_library::Attach;
    app.with(branches::<T>())
        .attachments_in::<T>(library, || Ok(vec![account()?, branch()?]))
}
