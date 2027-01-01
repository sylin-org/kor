#![forbid(unsafe_code)]

use kor_data::Store;
use p1_allocation::{Change, INHERIT, Origin::*, Origins, Setting, Settings, example::*, sign_in};

#[test]
fn identical_values_keep_the_winning_layer_for_each_setting() {
    let inherited = sign_in("CompanyA", INHERIT, INHERIT, BASELINE, authorized).unwrap();
    let tenant = Settings {
        store: Some(Store::new(SHARED.name())),
        ..INHERIT
    };
    let pinned = sign_in("CompanyA", tenant, BASELINE, BASELINE, authorized).unwrap();
    assert_eq!(inherited.source(), pinned.source());
    assert_eq!(inherited.prefix(), pinned.prefix());
    assert_eq!(
        pinned.origins(),
        Origins {
            store: Tenant,
            layout: Tier,
        }
    );
    assert!(pinned.changes_since(&inherited).eq([
        Change {
            setting: Setting::Store,
            from: Solution,
            to: Tenant,
            value_changed: false,
        },
        Change {
            setting: Setting::Layout,
            from: Solution,
            to: Tier,
            value_changed: false,
        },
    ]));

    let restored = sign_in("CompanyA", INHERIT, BASELINE, BASELINE, authorized).unwrap();
    assert!(restored.changes_since(&pinned).eq([Change {
        setting: Setting::Store,
        from: Tenant,
        to: Tier,
        value_changed: false,
    }]));
    let changed_default = sign_in("CompanyA", INHERIT, BASELINE, PREMIUM, authorized).unwrap();
    assert!(changed_default.changes_since(&restored).next().is_none());
}

#[test]
fn a_new_value_at_the_same_layer_is_visible_without_exposing_the_route() {
    let previous = sign_in("Client42", BASELINE, INHERIT, INHERIT, |_, _, _| true).unwrap();
    let tenant = Settings {
        store: Some(Store::named("hidden-route")),
        ..INHERIT
    };
    let next = sign_in("Client42", tenant, PREMIUM, BASELINE, |_, _, _| true).unwrap();
    let changes: Vec<_> = next.changes_since(&previous).collect();
    assert_eq!(
        changes,
        [
            Change {
                setting: Setting::Store,
                from: Tenant,
                to: Tenant,
                value_changed: true,
            },
            Change {
                setting: Setting::Layout,
                from: Tenant,
                to: Tier,
                value_changed: true,
            },
        ]
    );
    let evidence = format!("{:?} {changes:?}", next.origins()).to_ascii_lowercase();
    for private in ["client42", "hidden-route", SHARED.name()] {
        assert!(!evidence.contains(private));
    }
    let denied = sign_in("Client42", COMPANY_C, PREMIUM, BASELINE, authorized);
    assert_eq!(denied.map(|a| a.origins()), Err("unauthorized assignment"));
}

#[test]
fn a_different_company_prefix_is_not_a_layout_change() {
    let a = sign_in("CompanyA", INHERIT, INHERIT, BASELINE, authorized).unwrap();
    let b = sign_in("CompanyB", INHERIT, INHERIT, BASELINE, authorized).unwrap();
    assert_ne!(a.prefix(), b.prefix());
    assert!(b.changes_since(&a).next().is_none());
}
