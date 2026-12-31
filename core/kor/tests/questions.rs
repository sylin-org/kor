#![forbid(unsafe_code)]

use kor::explain::{Selection, Support};
use kor::{App, CompositionError, LinqSource, Module, acquire, provide};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering::SeqCst},
};

struct Currency(&'static str);
struct Balance(&'static str);

fn accounts() -> Result<Module, CompositionError> {
    Ok(Module::new()
        .with_named("national", Currency("BRL"))?
        .with_named("foreign", Currency("EUR"))?
        .select::<Currency>("national")
        .with(provide(|c: &Currency| Balance(c.0))))
}

#[test]
fn a_host_can_replace_a_nested_default_without_changing_the_module()
-> Result<(), Box<dyn std::error::Error>> {
    let app = || -> Result<kor::AppBuilder, CompositionError> {
        App::new().with_named("erp", Module::new().with_named("accounting", accounts()?)?)
    };
    let root = app()?.require::<Balance>().build()?;
    assert_eq!(root.run(|b: &Balance| b.0)?, "BRL");
    assert!(root.bind(|c: &Currency| c.0).is_err());
    let path = "erp/accounting/foreign";
    let line = line!() + 1;
    let selected = app()?.select::<Currency>(path);
    let plan = selected.require::<Balance>().build()?;
    assert_eq!(plan.run(|b: &Balance| b.0)?, "EUR");
    let offers = plan.of::<Currency>().providers();
    assert_eq!(offers[1].address.as_deref(), Some(path));
    assert!(
        offers[1]
            .selected_at
            .as_deref()
            .unwrap()
            .contains(&format!(":{line}:"))
    );
    assert_eq!(offers[0].selection, Selection::Unselected);
    let inputs = plan.of::<Balance>().requirements();
    assert_eq!(inputs[0].candidates.len(), 2);
    assert_eq!(inputs[0].providers, [offers[1].id.unwrap()]);
    assert!(!plan.if_removed(path)?.viable());
    assert!(plan.if_removed("erp/accounting/national")?.viable());
    let without_default = Module::new()
        .with_named("foreign", Currency("EUR"))?
        .select::<Currency>("national")
        .with(provide(|c: &Currency| Balance(c.0)));
    let rebuilt = App::new()
        .with_named(
            "erp",
            Module::new().with_named("accounting", without_default)?,
        )?
        .select::<Currency>(path)
        .require::<Balance>()
        .build()?;
    assert_eq!(rebuilt.run(|b: &Balance| b.0)?, "EUR");
    assert!(app()?.select::<Currency>("erp/accounting").build().is_err());
    assert!(app()?.select::<Currency>("erp//foreign").build().is_err());
    let invalid = accounts()?.select::<Currency>("foreign");
    assert!(matches!(
        App::new()
            .with_named("a", invalid)?
            .select::<Currency>("a/national")
            .build(),
        Err(CompositionError::ConflictingSelection { .. })
    ));
    Ok(())
}

#[test]
fn two_addresses_of_one_provider_are_the_same_choice() -> Result<(), CompositionError> {
    let app = App::new().with_named("erp", Module::new().with_named("db", Currency("EUR"))?)?;
    let line = line!() + 1;
    let first = app.select::<Currency>("erp");
    let plan = first.select::<Currency>("erp/db").build()?;
    let row = &plan.of::<Currency>().providers()[0];
    assert!(
        row.selected_at
            .as_ref()
            .unwrap()
            .contains(&format!(":{line}:"))
    );
    let unnamed = App::new()
        .with_named("erp", Module::new().with(Currency("BRL")))?
        .build()?;
    assert!(unnamed.of::<Currency>().providers()[0].address.is_none());
    Ok(())
}

#[test]
fn selection_evidence_is_independent_of_sibling_order() -> Result<(), CompositionError> {
    for reverse in [false, true] {
        let offer = Module::new()
            .with_named("db", Currency("EUR"))?
            .select::<Currency>("db");
        let sibling = Module::new().require::<Currency>();
        let modules = if reverse {
            [sibling, offer]
        } else {
            [offer, sibling]
        };
        let plan = App::new().with_all(modules).build()?;
        let currency = plan.of::<Currency>();
        assert_eq!(currency.providers()[0].selection, Selection::Explicit);
        assert_eq!(currency.consumers()[0].selection, Selection::Unique);
    }
    Ok(())
}

#[test]
fn deferred_calls_own_different_answers_for_the_same_input()
-> Result<(), Box<dyn std::error::Error>> {
    let plan = App::new()
        .with_named("accounts", accounts()?)?
        .defer::<Currency>()
        .build()?;
    let read = |b: &Balance| b.0;
    let a = plan.select::<Currency>("accounts/national")?.bind(read)?;
    let b = plan.select::<Currency>("accounts/foreign")?.bind(read)?;
    assert_eq!((a.run(), b.run(), a.run()), ("BRL", "EUR", "BRL"));
    assert_ne!(
        a.dependencies()[1].installation.as_ref().unwrap().path(),
        b.dependencies()[1].installation.as_ref().unwrap().path()
    );
    let inputs = plan.of::<Currency>().consumers();
    assert_eq!(inputs.len(), 1);
    assert!(!inputs[0].resolved && inputs[0].providers.is_empty());
    assert_eq!(inputs[0].candidates.len(), 2);
    assert!(plan.if_removed("accounts/national")?.viable());
    assert!(!plan.if_removed("accounts")?.viable());
    Ok(())
}

#[test]
fn a_deferred_offer_has_to_be_addressable_and_its_inputs_must_bind() -> Result<(), CompositionError>
{
    struct Missing;
    let broken = || provide(|_: &Missing| Currency("missing"));
    let partial = App::new()
        .with_named("stranded", broken())?
        .with(Currency("unreachable"))
        .with_named("private", Module::new().local(Currency("hidden")))?;
    let Err(error) = partial.defer::<Currency>().build() else {
        panic!("no addressable route")
    };
    let reason = error.to_string();
    assert!(reason.contains("stranded") && reason.contains("Missing"));
    let cycle = App::new().with_named("cycle", provide(|_: &Currency| Currency("cycle")))?;
    assert!(cycle.defer::<Currency>().build().is_err());
    let grouped = Module::new()
        .with(Currency("only"))
        .with_named("stranded", broken())?;
    let plan = App::new()
        .with_named("a", grouped)?
        .with_named("b", Currency("fallback"))?
        .defer::<Currency>()
        .build()?;
    assert!(plan.select::<Currency>("a").is_err());
    assert!(!plan.if_removed("b")?.viable());
    assert!(plan.if_removed("a/stranded")?.viable());
    Ok(())
}

#[test]
fn transitive_deferral_checks_a_route_without_acquiring_it()
-> Result<(), Box<dyn std::error::Error>> {
    struct Feed;
    let attempts = Arc::new(AtomicUsize::new(0));
    let open = attempts.clone();
    let plan = App::new()
        .with_named("report", provide(|c: &Currency| Balance(c.0)))?
        .with_named("pending", provide(|_: &Feed| Currency("never")))?
        .with_named(
            "active",
            acquire(move || -> std::io::Result<Currency> {
                open.fetch_add(1, SeqCst);
                Ok(Currency("USD"))
            }),
        )?
        .defer::<Balance>()
        .defer::<Currency>()
        .build()?;
    assert!(!plan.if_removed("active")?.viable());
    let report = |b: &Balance| b.0;
    assert!(
        plan.select::<Balance>("report")?
            .select::<Currency>("pending")?
            .run(report)
            .is_err()
    );
    assert_eq!(attempts.load(SeqCst), 0);
    assert_eq!(
        plan.select::<Balance>("report")?
            .select::<Currency>("active")?
            .run(report)?,
        "USD"
    );
    assert_eq!(attempts.load(SeqCst), 1);
    Ok(())
}

#[test]
fn one_question_per_parameter_even_with_repetition_collections_and_absence()
-> Result<(), Box<dyn std::error::Error>> {
    struct Tax;
    struct Receipt;
    let plan = App::new()
        .with_named("primary", Currency("BRL"))?
        .with_named("other", Currency("EUR"))?
        .with(provide(
            |_: &Currency, _: &Currency, _: Vec<&Currency>, _: Option<&Tax>| Receipt,
        ))
        .with(provide(|_: Option<&Tax>| Balance("dormant")))
        .select::<Currency>("primary")
        .require::<Receipt>()
        .build()?;
    let inputs = plan.of::<Currency>().consumers();
    assert_eq!(inputs.len(), 3);
    assert_eq!(inputs[0].position, 0);
    assert_eq!(inputs[1].position, 1);
    assert_eq!(inputs[0].providers, inputs[1].providers);
    assert_eq!(
        inputs.query(|i| i.all && i.providers.len() == 2).count()?,
        1
    );
    let absent = plan.of::<Tax>().consumers();
    assert_eq!(absent.len(), 2);
    assert_eq!(
        absent
            .query(|i| i.optional && i.resolved && i.providers.is_empty())
            .count()?,
        1
    );
    assert!(absent[1].candidates.is_empty() && !absent[1].resolved);
    assert_eq!(
        plan.of::<Balance>().providers()[0].support,
        Support::Offered
    );
    let removed = plan.if_removed("other")?;
    assert!(removed.viable() && removed.affected().len() == 1);
    assert_eq!(plan.edges().len(), 6);
    drop(plan);
    assert_eq!(inputs.query(|i| i.candidates.len() == 2).count()?, 3);
    Ok(())
}

#[test]
fn removal_predicts_real_build_results_without_running_or_changing_the_host()
-> Result<(), Box<dyn std::error::Error>> {
    struct Audit;
    struct Ledger;
    struct Report(bool);
    let calls = Arc::new(AtomicUsize::new(0));
    let build = |ledger, audit| -> Result<_, CompositionError> {
        let record = calls.clone();
        let mut app = App::new()
            .with_named(
                "report",
                provide(move |_: &Balance, a: Option<&Audit>| {
                    record.fetch_add(1, SeqCst);
                    Report(a.is_some())
                }),
            )?
            .with_named("balance", provide(|_: &Ledger| Balance("held")))?;
        if ledger {
            app = app.with_named("storage", Ledger)?;
        }
        if audit {
            app = app.with_named("audit", Audit)?;
        }
        app.on_start::<Report>().build()
    };
    let mut plan = build(true, true)?;
    assert!(plan.if_removed("unknown").is_err());
    let different = plan.if_removed("audit")?;
    assert!(different.viable() && different.missing().is_empty());
    assert_eq!(different.affected().len(), 1);
    let unavailable = plan.if_removed("storage")?;
    assert_eq!(unavailable.affected().len(), 2);
    assert_eq!(unavailable.missing().len(), 1);
    assert_eq!(build(false, true).is_ok(), unavailable.viable());
    assert_eq!(build(true, false).is_ok(), different.viable());
    assert_eq!(calls.load(SeqCst), 0);
    plan.start()?;
    assert!(!plan.if_removed("storage")?.viable());
    assert!(plan.run(|r: &Report| r.0)?);
    assert!(!build(true, false)?.run(|r: &Report| r.0)?);
    assert_eq!(calls.load(SeqCst), 2);
    Ok(())
}
