#![forbid(unsafe_code)]
#![cfg(feature = "toml")]

use std::error::Error;
use std::fs;
use std::io::ErrorKind;
use std::num::NonZeroU16;
use std::path::PathBuf;

use kor::{App, Deployment, Resolved, Setting, SettingError, SettingSource};

const ENABLED: Setting<bool> = Setting::new("listener.enabled", true);
const PORT: Setting<NonZeroU16> = Setting::new("listener.port", NonZeroU16::MIN);

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("settings.toml"));
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn only_an_explicit_read_observes_a_file_change() -> Result<(), Box<dyn Error>> {
    let target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
    fs::create_dir_all(&target)?;
    let dir = target.join(format!("settings-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let scratch = Scratch(dir);
    let file = scratch.0.join("settings.toml");
    assert!(matches!(
        Deployment::from_toml_file(&file),
        Err(SettingError::Read(ErrorKind::NotFound))
    ));

    fs::write(&file, "[listener]\nport = 8_080\n")?;
    let omitted = Deployment::from_toml_file(&file)?;
    assert_eq!(ENABLED.resolve(&omitted)?.source, SettingSource::Convention);
    assert_eq!(PORT.resolve(&omitted)?.value.get(), 8080);

    fs::write(&file, "[listener]\nenabled = false\nport = 0\n")?;
    let inputs = Deployment::from_toml_file(&file)?;
    let pinned = PORT.pin(NonZeroU16::new(9090).unwrap()).resolve(&inputs)?;
    assert_eq!(pinned.source, SettingSource::Application);
    assert_eq!(pinned.value.get(), 9090);
    assert!(matches!(
        PORT.resolve(&inputs),
        Err(SettingError::Invalid {
            key: "listener.port",
            line: Some(3),
            ..
        })
    ));

    let app = App::new().with(ENABLED.resolve(&inputs)?);
    fs::write(&file, "[listener]\nenabled = true\n")?;
    let changed = Deployment::from_toml_file(&file)?;
    fs::remove_file(&file)?;
    let observed = app.get::<Resolved<bool>>()?;
    assert!(!observed.value);
    assert_eq!(observed.source, SettingSource::Deployment { line: Some(2) });
    assert!(ENABLED.resolve(&changed)?.value);
    assert!(!ENABLED.resolve(&inputs)?.value);
    assert!(ENABLED.resolve(&omitted)?.value);
    Ok(())
}

#[test]
fn invalid_shapes_and_float_literals_do_not_become_integers_or_defaults() -> Result<(), SettingError>
{
    for text in [
        "listener.port = 8080.0",
        "listener.port = 8e3",
        "listener.port = [80]",
        "listener.port = {}",
        "listener = false",
        "listener = []",
    ] {
        let inputs = Deployment::from_toml(text)?;
        assert!(
            matches!(
                PORT.resolve(&inputs),
                Err(SettingError::Invalid {
                    key: "listener.port",
                    line: Some(1),
                    ..
                })
            ),
            "{text}"
        );
    }
    let nested = Deployment::from_toml("listener = { port = 80 }")?;
    assert_eq!(PORT.resolve(&nested)?.value.get(), 80);
    assert_eq!(ENABLED.resolve(&nested)?.source, SettingSource::Convention);
    Ok(())
}

#[test]
fn collisions_are_rejected_even_when_table_traversal_reverses_the_lines() {
    for (text, line) in [
        ("listener.port = 80\nlistener.port = 81", 2),
        ("\"listener.port\" = 80\n[listener]\nport = 81", 3),
        (
            "listener.host = 'h'\n\"listener.port\" = 80\nlistener.port = 81",
            3,
        ),
    ] {
        let err = Deployment::from_toml(text).unwrap_err();
        assert!(
            matches!(err, SettingError::Document { line: Some(n) } if n == line),
            "{err}"
        );
    }
}

#[test]
fn malformed_documents_and_selected_values_explain_without_printing_input()
-> Result<(), SettingError> {
    let secret = "unprintable-canary";
    let bad = Deployment::from_toml(&format!("# comment\nlistener.port = '{secret}")).unwrap_err();
    assert!(matches!(bad, SettingError::Document { .. }));
    let inputs = Deployment::from_toml(&format!("# é\r\nlistener.port = '{secret}'"))?;
    let invalid = PORT.resolve(&inputs).unwrap_err();
    assert!(invalid.to_string().contains("line 2"));
    for err in [bad, invalid] {
        assert!(err.source().is_none());
        assert!(!format!("{err} {err:?} {inputs:?}").contains(secret));
    }
    Ok(())
}
