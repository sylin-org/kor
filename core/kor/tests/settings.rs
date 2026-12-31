#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::error::Error;
use std::str::FromStr;

use kor::{
    App, CompositionError, Deployment, Module, Resolved, Setting, SettingError, SettingSource,
};

const ENABLED: Setting<bool> = Setting::new("listener.enabled", true);

fn deployment(key: &str, value: &str) -> Deployment {
    Deployment::from(BTreeMap::from([(key.to_owned(), value.to_owned())]))
}

#[test]
fn absence_false_and_a_pin_equal_to_the_convention_have_distinct_origins()
-> Result<(), SettingError> {
    let empty = Deployment::new();
    let supplied = deployment("listener.enabled", "false");
    let convention = ENABLED.resolve(&empty)?;
    assert!(convention.value);
    assert_eq!(convention.source, SettingSource::Convention);
    let disabled = ENABLED.resolve(&supplied)?;
    assert!(!disabled.value);
    assert_eq!(disabled.source, SettingSource::Deployment { line: None });

    let choice = ENABLED.pin(true).resolve(&supplied)?;
    assert!(choice.value);
    assert_eq!(choice.source, SettingSource::Application);
    assert_eq!(choice.key, convention.key);
    assert!(!ENABLED.resolve(&supplied)?.value);
    assert!(!ENABLED.pin(false).resolve(&empty)?.value);
    assert!(ENABLED.resolve(&empty)?.value);
    Ok(())
}

#[test]
fn only_absence_allows_a_default() -> Result<(), SettingError> {
    let retries = Setting::new("sender.retries", 3_u8);
    assert_eq!(
        retries.resolve(&deployment("sender.retries", "0"))?.value,
        0
    );
    for raw in ["", "256", "-1", "maybe"] {
        let supplied = deployment("sender.retries", raw);
        let pinned = retries.pin(2).resolve(&supplied)?;
        assert_eq!(pinned.value, 2);
        assert_eq!(pinned.source, SettingSource::Application);
        assert!(matches!(
            retries.resolve(&supplied),
            Err(SettingError::Invalid {
                key: "sender.retries",
                ..
            })
        ));
    }
    Ok(())
}

#[test]
fn each_installation_can_resolve_the_same_key_its_own_way() -> Result<(), Box<dyn Error>> {
    let shared = deployment("listener.enabled", "false");
    let listener = |choice: Setting<bool>| -> Result<Module, SettingError> {
        Ok(Module::new().with(choice.resolve(&shared)?))
    };
    let app = App::new()
        .with_named("public", listener(ENABLED)?)?
        .with_named("admin", listener(ENABLED.pin(true))?)?;
    let public = app.named::<Module>("public")?.get::<Resolved<bool>>()?;
    let admin = app.named::<Module>("admin")?.get::<Resolved<bool>>()?;
    assert!(!public.value);
    assert!(admin.value);
    assert!(matches!(
        app.get::<Resolved<bool>>(),
        Err(CompositionError::AmbiguousType(_))
    ));
    Ok(())
}

#[test]
fn independent_apps_can_resolve_concurrently() {
    let start = std::sync::Barrier::new(2);
    let run = |raw: &str| {
        let input = deployment("listener.enabled", raw);
        start.wait();
        App::new().with(ENABLED.resolve(&input).unwrap())
    };
    std::thread::scope(|scope| {
        let a = scope.spawn(|| run("true"));
        let b = scope.spawn(|| run("false"));
        let (a, b) = (a.join().unwrap(), b.join().unwrap());
        assert!(a.get::<Resolved<bool>>().unwrap().value);
        assert!(!b.get::<Resolved<bool>>().unwrap().value);
    });
}

#[test]
fn the_owner_controls_parsing_and_diagnostics_never_echo_values() -> Result<(), Box<dyn Error>> {
    // This type deliberately lacks Debug and Clone. Its parser error includes the raw input.
    struct Credential(String);

    impl FromStr for Credential {
        type Err = String;

        fn from_str(raw: &str) -> Result<Self, Self::Err> {
            if raw.starts_with("token-") {
                Ok(Self(raw.to_owned()))
            } else {
                Err(format!("invalid credential {raw}"))
            }
        }
    }

    let credential = || Setting::new("peer.credential", Credential(String::new()));
    let secret = "token-unique-sensitive-value";
    let good = credential().resolve(&deployment("peer.credential", secret))?;
    assert!(!format!("{good:?}").contains(secret));
    let app = App::new().with(good);
    assert_eq!(app.get::<Resolved<Credential>>()?.value.0, secret);
    let info = &app.structure()[0];
    assert!(!info.rust_type.contains(secret));
    assert!(info.name.is_none());

    let bad = "sensitive-invalid-input";
    let error = credential()
        .resolve(&deployment("peer.credential", bad))
        .unwrap_err();
    let message = format!("{error} {error:?}");
    assert!(message.contains("peer.credential"));
    assert!(!message.contains(bad));
    assert!(error.source().is_none());
    Ok(())
}
