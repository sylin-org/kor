#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::error::Error;
use std::sync::Barrier;
use std::thread;

use accounting::{AuditSink, Books, Clock, Ledger, TlsVerify, accounting};
use kor::explain::{Selection, SettingOrigin};
use kor::{App, CompositionError, Deployment, LinqSource, Visibility};
use regional_host::{RetryEnabled, suite, summaries};
use regions::{Summary, brazil, portugal};

fn inputs() -> Deployment {
    Deployment::from(BTreeMap::from([
        ("brazil.tls.verify".into(), "true".into()),
        ("portugal.tls.verify".into(), "true".into()),
    ]))
}

#[test]
fn two_regions_and_a_standalone_host_keep_their_own_choices() -> Result<(), Box<dyn Error>> {
    let standalone = App::new().with(Clock(1)).with(accounting()?).build()?;
    let plan = suite(Clock(2), &inputs())?;

    let start = Barrier::new(2);
    let (single, both) = thread::scope(|s| {
        let first = s.spawn(|| {
            start.wait();
            standalone.run(|books: &Books| books.clone())
        });
        start.wait();
        let both = summaries(&plan);
        (first.join().unwrap(), both)
    });

    let ar = Books {
        ledger: "AR",
        verified: true,
        audit: None,
        closed_at: 1,
    };
    assert_eq!(single?, ar);
    assert_eq!(
        both?,
        [
            Summary(
                "BR",
                Books {
                    audit: Some("sped-br"),
                    closed_at: 2,
                    ..ar
                }
            ),
            Summary(
                "PT",
                Books {
                    ledger: "AP",
                    verified: false,
                    audit: None,
                    closed_at: 2
                }
            ),
        ]
    );
    assert!(!plan.run(|r: &RetryEnabled| r.0)?);
    drop(standalone);
    assert_eq!(summaries(&plan)?.len(), 2);
    Ok(())
}

#[test]
fn four_offers_satisfy_two_ledger_inputs_and_only_one_branch_has_an_auditor()
-> Result<(), Box<dyn Error>> {
    let plan = suite(Clock(3), &inputs())?;
    let ledgers = plan.of::<Ledger>().providers();
    assert_eq!(ledgers.len(), 4);
    assert_eq!(
        ledgers
            .query(|l| l.selection == Selection::Explicit)
            .count()?,
        2
    );

    let inputs = plan.of::<Ledger>().consumers();
    assert_eq!(inputs.len(), 2);
    assert_eq!(
        inputs
            .query(|d| d.candidates.len() == 2 && d.resolved && d.providers.len() == 1)
            .count()?,
        2
    );
    assert_ne!(inputs[0].consumer_path, inputs[1].consumer_path);
    assert_ne!(inputs[0].providers, inputs[1].providers);
    assert!(
        inputs[0]
            .candidates
            .iter()
            .all(|c| !inputs[1].candidates.contains(c))
    );
    assert_eq!(
        plan.of::<AuditSink>().providers()[0].visibility,
        Visibility::Local
    );
    let requirements = plan.of::<Books>().requirements();
    assert_eq!(requirements.len(), 8);
    assert_eq!(
        requirements
            .query(|d| d.optional && d.resolved && d.providers.is_empty())
            .count()?,
        1
    );

    let tls = plan.of::<TlsVerify>().providers();
    assert_eq!(tls.len(), 2);
    assert!(
        tls.iter()
            .all(|row| row.setting_key.as_deref() == Some("tls.verify"))
    );
    assert_eq!(tls[0].setting_source, Some(SettingOrigin::Deployment));
    assert_eq!(tls[1].setting_source, Some(SettingOrigin::Application));
    assert!(tls[1].pinned_at.is_some());

    assert!(plan.if_removed("erp/brazil")?.viable());
    let without_clock = plan.if_removed("clock")?;
    assert!(!without_clock.viable());
    assert_eq!(without_clock.affected().len(), 4);
    assert_eq!(summaries(&plan)?.len(), 2);
    Ok(())
}

#[test]
fn regrouping_preserves_sections_and_private_inputs_stay_with_the_provider()
-> Result<(), Box<dyn Error>> {
    let input = Deployment::from(BTreeMap::from([
        ("brazil.tls.verify".into(), "false".into()),
        ("portugal.tls.verify".into(), "invalid but pinned".into()),
    ]));
    let flat = App::new()
        .with(Clock(4))
        .with_all([brazil(&input)?, portugal(&input)?])
        .build()?;
    let nested = suite(Clock(4), &input)?;
    let results = summaries(&flat)?;
    assert!(results.iter().all(|summary| !summary.1.verified));
    assert_eq!(results, summaries(&nested)?);

    for plan in [&flat, &nested] {
        assert!(plan.app().get::<AuditSink>().is_err());
        assert_eq!(plan.app().values::<Ledger>().count(), 0);
        assert!(plan.run(|audit: Option<&AuditSink>| audit.is_none())?);
        assert!(plan.bind(|_: &Books| ()).is_err());
        assert!(plan.bind(|_: &TlsVerify| ()).is_err());
    }

    Ok(())
}

#[test]
fn a_host_provider_cannot_capture_a_region_by_accident() -> Result<(), CompositionError> {
    struct Report;
    let report = |app: kor::AppBuilder| {
        app.with(Clock(5))
            .with(kor::provide(|_: &Ledger| Report))
            .require::<Report>()
            .build()
    };
    let private = App::new().with(brazil(&inputs())?);
    assert!(
        matches!(report(private), Err(CompositionError::Requirement { cause, .. })
        if matches!(*cause, CompositionError::MissingDependency { .. }))
    );
    let public = App::new().with_all([accounting()?, accounting()?]);
    assert!(
        matches!(report(public), Err(CompositionError::Requirement { cause, .. })
        if matches!(*cause, CompositionError::AmbiguousDependency { .. }))
    );
    Ok(())
}
