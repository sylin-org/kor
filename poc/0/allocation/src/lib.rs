#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use kor::Module;
use kor_data::{DATABASE, Store, prefix};

pub fn tenancy() -> Module {
    Module::new()
        .with(DATABASE.from(|a: &Allocation| Some(a.store.clone())))
        .with(prefix(Allocation::prefix))
}

/// Issued once by the owner. Never derive this from a display name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct AllocationId(pub u64);

#[derive(Clone)]
pub struct Allocation {
    store: Store,
    prefix: Option<String>,
    origins: Origins,
}

/// The first layer that supplied a setting at sign-in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Tenant,
    Tier,
    Solution,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Origins {
    pub store: Origin,
    pub layout: Origin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Store,
    Layout,
}

/// Evidence for a reader allowed to compare both assignments. No setting values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub setting: Setting,
    pub from: Origin,
    pub to: Origin,
    /// False when only the winning layer changed.
    pub value_changed: bool,
}

impl Allocation {
    pub fn source(&self) -> &Store {
        &self.store
    }

    pub fn prefix(&self) -> Option<&str> {
        self.prefix.as_deref()
    }

    pub fn origins(&self) -> Origins {
        self.origins
    }

    /// Compare two successful sign-ins. Layout includes the shared storage handle.
    pub fn changes_since(&self, previous: &Self) -> impl Iterator<Item = Change> + use<> {
        [
            Change {
                setting: Setting::Store,
                from: previous.origins.store,
                to: self.origins.store,
                value_changed: previous.store != self.store,
            },
            Change {
                setting: Setting::Layout,
                from: previous.origins.layout,
                to: self.origins.layout,
                value_changed: previous.prefix != self.prefix,
            },
        ]
        .into_iter()
        .filter(|change| change.value_changed || change.from != change.to)
    }
}

#[derive(Clone, Copy)]
pub enum Layout {
    Shared,
    Dedicated,
}

pub struct Settings {
    pub store: Option<Store>,
    pub layout: Option<Layout>,
}

pub const INHERIT: Settings = Settings {
    store: None,
    layout: None,
};

fn resolve<T>(tenant: Option<T>, tier: Option<T>, solution: Option<T>) -> Option<(T, Origin)> {
    tenant
        .map(|value| (value, Origin::Tenant))
        .or_else(|| tier.map(|value| (value, Origin::Tier)))
        .or_else(|| solution.map(|value| (value, Origin::Solution)))
}

/// Resolve each setting once. The owner can now look up just the selected
/// resource before issuing an allocation.
pub struct Choice {
    pub store: Store,
    pub layout: Layout,
    origins: Origins,
}

impl Settings {
    pub fn resolve(self, tier: Settings, defaults: Settings) -> Result<Choice, &'static str> {
        let (store, store_origin) =
            resolve(self.store, tier.store, defaults.store).ok_or("missing store")?;
        let (layout, layout_origin) =
            resolve(self.layout, tier.layout, defaults.layout).ok_or("missing layout")?;
        Ok(Choice {
            store,
            layout,
            origins: Origins {
                store: store_origin,
                layout: layout_origin,
            },
        })
    }
}

impl Choice {
    pub fn grant(self, AllocationId(id): AllocationId) -> Allocation {
        let prefix = match self.layout {
            Layout::Dedicated => None,
            Layout::Shared => Some(format!("a{id:x}")),
        };
        Allocation {
            store: self.store,
            prefix,
            origins: self.origins,
        }
    }
}

/// A directory can authorize the choice synchronously.
pub fn sign_in(
    company: &str,
    tenant: Settings,
    tier: Settings,
    defaults: Settings,
    authorized: impl FnOnce(&str, &Store, Layout) -> Option<AllocationId>,
) -> Result<Allocation, &'static str> {
    let choice = tenant.resolve(tier, defaults)?;
    let id = authorized(company, &choice.store, choice.layout).ok_or("unauthorized assignment")?;
    Ok(choice.grant(id))
}

/// Authorized settings used by both example hosts.
pub mod example {
    use super::*;

    pub const SHARED: Store = Store::named("shared");
    pub const PRIVATE: Store = Store::named("private");
    pub const BASELINE: Settings = Settings {
        store: Some(SHARED),
        layout: Some(Layout::Shared),
    };
    pub const PREMIUM: Settings = Settings {
        layout: Some(Layout::Dedicated),
        ..INHERIT
    };
    pub const COMPANY_C: Settings = Settings {
        store: Some(PRIVATE),
        ..INHERIT
    };

    pub fn authorized(company: &str, store: &Store, layout: Layout) -> Option<AllocationId> {
        match (layout, company, store) {
            (Layout::Shared, "CompanyA", s) if s == &SHARED => Some(AllocationId(1)),
            (Layout::Shared, "CompanyB", s) if s == &SHARED => Some(AllocationId(2)),
            (Layout::Dedicated, "CompanyC", s) if s == &PRIVATE => Some(AllocationId(3)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{example::*, *};

    #[test]
    fn each_setting_takes_its_first_defined_value() {
        const REGIONAL: Settings = Settings {
            store: Some(Store::named("regional")),
            ..PREMIUM
        };
        let shared = sign_in("CompanyA", INHERIT, INHERIT, BASELINE, authorized).unwrap();
        assert_eq!(shared.source(), &SHARED);
        assert_eq!(shared.prefix(), Some("a1"));

        let private = sign_in("CompanyC", COMPANY_C, REGIONAL, BASELINE, authorized).unwrap();
        assert_eq!(private.source(), &PRIVATE);
        assert_eq!(private.prefix(), None);

        let tenant = Settings {
            layout: Some(Layout::Shared),
            ..INHERIT
        };
        let regional = sign_in("Region1", tenant, REGIONAL, BASELINE, |_, _, _| {
            Some(AllocationId(4))
        })
        .unwrap();
        assert_eq!(regional.source().name(), "regional");
        assert_eq!(regional.prefix(), Some("a4"));
    }

    #[test]
    fn incomplete_assignments_never_reach_the_grant_callback() {
        for (tenant, tier, reason) in [
            (INHERIT, PREMIUM, "missing store"),
            (COMPANY_C, INHERIT, "missing layout"),
        ] {
            let result = sign_in("CompanyC", tenant, tier, INHERIT, |_, _, _| {
                panic!("requested a grant for an incomplete assignment")
            });
            assert_eq!(result.err(), Some(reason));
        }
    }

    #[test]
    fn renaming_a_company_does_not_relocate_its_records() {
        let login = |name| {
            sign_in(name, INHERIT, INHERIT, BASELINE, |_, _, _| {
                Some(AllocationId(42))
            })
            .unwrap()
        };
        let original = login("Company A");
        let renamed = login("München #1");
        assert_eq!(original.prefix(), renamed.prefix());
        assert!(renamed.changes_since(&original).next().is_none());
    }
}
