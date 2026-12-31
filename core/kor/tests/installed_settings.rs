#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::error::Error;

use kor::{App, CompositionError, Deployment, Module, Setting, provide};

// These types deliberately don't implement Clone, FromStr or Debug.
struct TlsVerify(bool);
struct Retry(bool);

const VERIFY: Setting<TlsVerify> = Setting::parse("tls.verify", TlsVerify(true), |s| {
    s.parse().ok().map(TlsVerify)
});
const RETRY: Setting<Retry> =
    Setting::parse("jobs.retry", Retry(false), |s| s.parse().ok().map(Retry));

fn verify(input: &TlsVerify) -> bool {
    input.0
}

fn data(key: &str, value: &str) -> Deployment {
    Deployment::from(BTreeMap::from([(key.to_owned(), value.to_owned())]))
}

#[test]
fn binding_distinguishes_settings_with_the_same_representation() -> Result<(), Box<dyn Error>> {
    let app = App::new().with(RETRY.offer());
    assert!(matches!(
        app.bind(verify),
        Err(CompositionError::MissingDependency { .. })
    ));
    let app = app.with(VERIFY.offer());
    assert!(app.bind(verify)?.run());
    let plan = app.build()?;
    assert_eq!(
        plan.run(|v: &TlsVerify, r: &Retry| (v.0, r.0))?,
        (true, false)
    );
    Ok(())
}

#[test]
fn pins_match_both_the_setting_key_and_the_contract() -> Result<(), Box<dyn Error>> {
    let other_key = Setting::parse("proxy.verify", TlsVerify(true), |_| None);
    let other_type = Setting::parse("tls.verify", Retry(false), |_| None);
    let plan = App::new()
        .with(VERIFY.offer())
        .pin(other_key, TlsVerify(false))
        .pin(other_type, Retry(false))
        .build()?;
    assert!(plan.run(verify)?);
    Ok(())
}

#[test]
fn application_pin_wins_before_parsing_and_keeps_its_origin() -> Result<(), Box<dyn Error>> {
    let input = data("tls.verify", "invalid");
    let nested = Module::new()
        .pin(VERIFY, TlsVerify(false))
        .with(VERIFY.pin(TlsVerify(false)).offer());
    let app = App::new().deployment(input).with(nested);
    let site = line!() + 1;
    let plan = app.pin(VERIFY, TlsVerify(true)).build()?;
    assert!(plan.run(verify)?);
    let facts = plan.of::<TlsVerify>().providers();
    assert_eq!(facts[0].setting_key.as_deref(), Some("tls.verify"));
    assert!(
        facts[0]
            .pinned_at
            .as_deref()
            .unwrap()
            .contains(&format!(":{site}:"))
    );
    assert!(facts[0].setting_line.is_none());
    Ok(())
}

#[test]
fn a_contributor_pin_also_skips_the_deployment_parser() -> Result<(), Box<dyn Error>> {
    let pinned = VERIFY.pin(TlsVerify(false));
    let app = App::new()
        .deployment(data("tls.verify", "invalid"))
        .with(pinned.offer());
    let call = app.bind(verify)?;
    assert!(!call.run());
    assert!(!call.run());
    Ok(())
}

#[test]
fn subgrouping_does_not_change_explicit_deployment_sections() -> Result<(), Box<dyn Error>> {
    struct Choice(bool);
    let dep = data("regions.south.tls.verify", "false").section("regions");
    let network = || Module::new().with(VERIFY.offer());
    let region = |name, settings| {
        Module::new()
            .deployment(dep.section(name))
            .local(settings)
            .with(provide(|v: &TlsVerify| Choice(v.0)))
    };
    let plan = App::new()
        .deployment(data("tls.verify", "invalid"))
        .with(region("south", Module::new().with(network())))
        .with(region("north", network()))
        .build()?;
    let flags = plan.run(|all: Vec<&Choice>| all.into_iter().map(|v| v.0).collect::<Vec<_>>())?;
    assert_eq!(flags, [false, true]);
    Ok(())
}

#[test]
fn invalid_sections_and_values_never_fall_back_or_echo_inputs() {
    let secret = "unexpected-confidential-input";
    for key in [
        "regions",
        "regions.south",
        "regions.south.tls",
        "regions.south.tls.verify",
    ] {
        let section = data(key, secret).section("regions").section("south");
        assert!(VERIFY.resolve(&section).is_err());
        let result = App::new()
            .with(VERIFY.offer())
            .deployment(section)
            .require::<TlsVerify>()
            .build();
        let Err(error) = result else {
            panic!("a malformed input must fail at build");
        };
        let message = format!("{error} {error:?}");
        assert!(message.contains("tls.verify"));
        assert!(!message.contains(secret));
    }
}

#[cfg(feature = "toml")]
#[test]
fn projecting_a_toml_section_preserves_the_source_line() -> Result<(), Box<dyn Error>> {
    let inputs = Deployment::from_toml("# markets\n[markets.south.tls]\nverify = false")?;
    let view = inputs.section("markets.south");
    let source = VERIFY.resolve(&view)?.source;
    assert_eq!(source, kor::SettingSource::Deployment { line: Some(3) });
    let plan = App::new()
        .with(Module::new().deployment(view).with(VERIFY.offer()))
        .build()?;
    assert!(!plan.run(verify)?);
    let facts = plan.of::<TlsVerify>().providers();
    assert_eq!(facts[0].setting_line, Some(3));
    assert!(facts[0].pinned_at.is_none());
    Ok(())
}
