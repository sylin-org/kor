#![forbid(unsafe_code)]

use kor::{App, CompositionError, Deployment, Module, Setting, SettingError};
use std::collections::BTreeMap;
use std::error::Error;

type Test = Result<(), Box<dyn Error>>;

#[test]
fn a_bad_setting_names_its_placement_without_echoing_the_supplied_value() -> Test {
    let secret = "private-deployment-input";
    let deployment = Deployment::from(BTreeMap::from([("retry".to_owned(), secret.to_owned())]));
    let retry = Setting::new("retry", false);
    let line = line!() + 1;
    let accounting = Module::new().local(retry.offer());
    let erp = Module::new().with_named("portugal", accounting)?;
    let error = App::builder()
        .with_named("erp", erp)?
        .deployment(deployment)
        .build()
        .err()
        .expect("invalid retry setting");
    let CompositionError::Setting {
        address,
        path,
        origin,
        ..
    } = &error
    else {
        panic!("{error}")
    };
    assert_eq!(address, "erp/portugal/<unnamed 0>");
    assert_eq!(path, &[0, 0, 0]);
    assert_eq!(origin.line(), line);
    let message = error.to_string();
    assert!(message.contains(address));
    assert!(message.contains(&format!("{}:{line}:", file!())));
    assert!(message.contains("retry"));
    assert!(error.source().unwrap().is::<SettingError>());
    assert!(!format!("{message} {error:?}").contains(secret));
    Ok(())
}

#[cfg(feature = "watch")]
mod observations {
    use super::*;
    use kor::{
        Capability, RunError, Source, WatchError,
        watch::{Change, Listener},
    };
    use std::time::Duration;

    fn assert_failure(error: RunError, label: &str, indices: &[usize], line: u32) {
        let RunError::Observation {
            address,
            path,
            origin,
            ..
        } = &error
        else {
            panic!("{error}")
        };
        assert_eq!(address, label);
        assert_eq!(path, indices);
        assert_eq!(origin.unwrap().line(), line);
        let message = error.to_string();
        assert!(message.contains(label));
        assert!(message.contains(&format!("{}:{line}:", file!())));
        assert!(message.contains("WatchClock"));
        assert_eq!(
            error.source().unwrap().downcast_ref(),
            Some(&WatchError::MissingClock)
        );
    }

    #[test]
    fn a_local_listener_preserves_names_on_both_sides_of_an_unnamed_group() -> Test {
        let feed = Source::new(|row: &Capability| row.id, || Ok(Vec::new()));
        let late = feed.watch(|_| true).for_at_least(Duration::from_secs(1));
        let failed = Listener::new(move || late.on(Change::Entered, |_| {}));
        let line = line!() + 1;
        let local = Module::new().local_named("intake", failed)?;
        let mut app = App::builder()
            .with_named("erp", Module::new().with(local))?
            .build()?;
        assert_failure(
            app.start().unwrap_err(),
            "erp/<unnamed 0>/intake",
            &[0, 0, 0],
            line,
        );
        Ok(())
    }

    #[test]
    fn a_failed_reaction_points_at_the_declaration_in_each_host() -> Test {
        let late = Capability::watch(|_| true).for_at_least(Duration::from_secs(1));
        let line = line!() + 2;
        let declare = || {
            late.when(|_| {});
        };
        let erp = Module::new().with_named("support", Module::new().react(declare))?;
        let mut nested = App::builder().with_named("erp", erp)?.build()?;
        assert_failure(nested.start().unwrap_err(), "erp/support", &[0, 0], line);
        let mut root = App::builder().react(declare).build()?;
        assert_failure(root.start().unwrap_err(), "the application root", &[], line);
        assert_failure(
            root.run(declare).unwrap_err(),
            "the application root",
            &[],
            line,
        );
        let bound = root.bind(declare)?;
        assert_failure(
            root.run(|| bound.run()).unwrap_err(),
            "the application root",
            &[],
            line,
        );
        Ok(())
    }
}
