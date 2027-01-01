#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use kor::Module;
use kor_data::{Store, prefix, source};

pub fn tenancy() -> Module {
    Module::new()
        .with(source(Allocation::source))
        .with(prefix(999, Allocation::prefix))
}

#[derive(Clone)]
pub struct Allocation {
    store: Store,
    slug: Option<String>,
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
        self.slug.as_deref()
    }

    pub fn origins(&self) -> Origins {
        self.origins
    }

    /// Compare two successful sign-ins. Layout means shared or dedicated.
    /// The company code used to render a shared prefix is a separate input.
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
                value_changed: previous.slug.is_some() != self.slug.is_some(),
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

/// Resolve the settings once and check the resulting assignment with the owner.
pub fn sign_in(
    company: &str,
    tenant: Settings,
    tier: Settings,
    defaults: Settings,
    authorized: impl FnOnce(&str, &Store, Layout) -> bool,
) -> Result<Allocation, &'static str> {
    let (store, store_origin) =
        resolve(tenant.store, tier.store, defaults.store).ok_or("missing store")?;
    let (layout, layout_origin) =
        resolve(tenant.layout, tier.layout, defaults.layout).ok_or("missing layout")?;
    if !authorized(company, &store, layout) {
        return Err("unauthorized assignment");
    }
    let slug = match layout {
        Layout::Dedicated => None,
        Layout::Shared => {
            if company.is_empty() || !company.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Err("invalid company code");
            }
            Some(company.to_ascii_lowercase())
        }
    };
    Ok(Allocation {
        store,
        slug,
        origins: Origins {
            store: store_origin,
            layout: layout_origin,
        },
    })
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

    pub fn authorized(company: &str, store: &Store, layout: Layout) -> bool {
        match layout {
            Layout::Shared => matches!(company, "CompanyA" | "CompanyB") && store == &SHARED,
            Layout::Dedicated => company == "CompanyC" && store == &PRIVATE,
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
        assert_eq!(shared.prefix(), Some("companya"));

        let private = sign_in("CompanyC", COMPANY_C, REGIONAL, BASELINE, authorized).unwrap();
        assert_eq!(private.source(), &PRIVATE);
        assert_eq!(private.prefix(), None);

        let tenant = Settings {
            layout: Some(Layout::Shared),
            ..INHERIT
        };
        let regional = sign_in("Region1", tenant, REGIONAL, BASELINE, |_, _, _| true).unwrap();
        assert_eq!(regional.source().name(), "regional");
        assert_eq!(regional.prefix(), Some("region1"));
    }

    #[test]
    fn incomplete_settings_or_invalid_shared_names_stop_sign_in() {
        assert!(sign_in("CompanyA", INHERIT, PREMIUM, INHERIT, |_, _, _| true).is_err());
        assert!(sign_in("CompanyC", COMPANY_C, INHERIT, INHERIT, |_, _, _| true).is_err());
        for invalid in ["", "Company A", "company_a", "München", "a#b"] {
            assert!(sign_in(invalid, INHERIT, INHERIT, BASELINE, |_, _, _| true).is_err());
        }
    }

    #[test]
    fn the_owner_can_deny_the_effective_assignment() {
        assert!(sign_in("CompanyA", INHERIT, PREMIUM, BASELINE, authorized).is_err());
        assert!(sign_in("CompanyA", COMPANY_C, PREMIUM, BASELINE, authorized).is_err());
    }
}
