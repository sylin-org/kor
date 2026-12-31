#![forbid(unsafe_code)]
mod support;

use kor::explain::{Explained, Selection};
use kor::{
    App, Lifecycle, LinqSource, Module, Phase, Readiness, ResourceChange, Shared, Status, managed,
    managed_by, provide,
};
use linqr::Queryable;
use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::task::{Context, Poll, Waker};

type Test = Result<(), Box<dyn std::error::Error>>;
type Relay = Shared<TcpListener, io::Error>;

fn finish<F: Future>(task: F) -> F::Output {
    let Poll::Ready(result) = std::pin::pin!(task).poll(&mut Context::from_waker(Waker::noop()))
    else {
        panic!("unexpected wait")
    };
    result
}

fn relay() -> Relay {
    Shared::new(|| async { TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) })
        .readiness(|| panic!("explain must not sample health"))
}

#[test]
fn a_saved_answer_owns_no_socket_or_health_reader() -> Test {
    let mut app = App::builder()
        .with_named(
            "store",
            Module::new().with_named("inbox", managed(relay()))?,
        )?
        .with_named("backup", managed(relay()))?
        .select::<Relay>("store/inbox")
        .require::<Relay>()
        .build()?;
    let idle = app.explain();
    let inbox = idle.why("store/inbox")?;
    assert_eq!(inbox.module, idle.why("store")?.provider.id);
    assert_eq!(inbox.provider.selection, Selection::Explicit);
    assert_eq!(inbox.provider.readiness, Readiness::Unknown);
    assert_eq!(inbox.resource.unwrap().last_change, None);
    assert_eq!(
        idle.why("backup")?.provider.selection,
        Selection::Unselected
    );
    assert!(idle.without("backup")?.is_empty());
    assert!(idle.why("missing").is_err());
    let socket = finish(app.run(Relay::lease)?)?;
    let address = socket.local_addr()?;
    let live = app.explain();
    assert_eq!(
        live.providers().query(|p| p.provider.leases > 0).count()?,
        1
    );
    let current = live.why("store/inbox")?;
    assert_eq!(current.resource.unwrap().leases, 1);
    assert!(current.to_string().contains("open with one lease"));
    assert!(live.without("store")?[0].blocked);
    drop(socket);
    drop(support::rebind(address)?);
    let released = app.explain();
    assert_eq!(
        released.why("store/inbox")?.resource.unwrap().last_change,
        Some(ResourceChange::Released)
    );
    finish(app.shutdown());
    let stopped = app.explain();
    assert!(stopped.closed);
    assert_eq!(
        stopped.why("store/inbox")?.provider.phase,
        Some(Phase::Closed)
    );
    drop(app);
    assert_eq!(idle.why("store/inbox")?.provider.phase, Some(Phase::Idle));
    assert_eq!(live.why("store/inbox")?.provider.phase, Some(Phase::Open));
    drop(support::rebind(address)?);
    Ok(())
}

#[test]
fn fixed_loss_propagates_through_required_links_only() -> Test {
    struct Job;
    struct Batch;
    struct Trace;
    struct Pipeline;
    struct Dormant;
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let app = App::builder()
        .with_named("east", 1_u32)?
        .with_named("west", 2_u32)?
        .select::<u32>("east")
        .with_named(
            "job",
            provide(move |_: &u32| {
                count.fetch_add(1, SeqCst);
                Job
            }),
        )?
        .with_named("batch", provide(|_: Vec<&u32>| Batch))?
        .with_named("trace", provide(|_: Option<&u32>| Trace))?
        .with_named("unused", provide(|_: &u32| Dormant))?
        .with_named(
            "pipeline",
            provide(|_: &Job, _: &Batch, _: &Trace| Pipeline),
        )?
        .require::<Pipeline>()
        .build()?;
    let facts = app.explain();
    let impact = facts.without("east")?;
    assert_eq!(impact.len(), 7);
    assert_eq!(impact.query(|i| i.blocked).count()?, 3);
    assert_eq!(impact.query(|i| i.input.optional && i.blocked).count()?, 0);
    let batch = impact.iter().find(|i| i.input.all).unwrap();
    assert_eq!(batch.remaining, [facts.why("west")?.provider.id.unwrap()]);
    assert!(
        impact
            .iter()
            .any(|i| i.input.consumer_path.is_empty() && i.blocked)
    );
    assert!(
        facts
            .edges()
            .iter()
            .any(|e| !e.resolved && e.output == facts.why("unused").unwrap().provider.id)
    );
    assert!(facts.why("job")?.opaque);
    assert!(facts.why("job")?.to_string().contains("opaque"));
    assert_eq!(calls.load(SeqCst), 0);
    assert_eq!(facts.without("west")?.query(|i| i.blocked).count()?, 0);
    assert_eq!(app.if_removed("east")?.affected().len(), 4);
    Ok(())
}

#[test]
fn preview_rules_on_one_capture_and_check_the_actual_reselection() -> Test {
    fn configured(destination: &str) -> Result<App, kor::CompositionError> {
        App::builder()
            .with_named("first", 11_u32)?
            .with_named("second", 22_u32)?
            .select::<u32>(destination)
            .require::<u32>()
            .build()
    }
    let app = configured("first")?;
    let snapshot = app.explain();
    let old = Explained::rule(|p| p.provider.selection == Selection::Explicit);
    let proposed = Explained::rule(|p| p.provider.name.is_some_and(|name| name == "second"));
    let added = proposed.except(&old);
    let dropped = old.except(&proposed);
    assert_eq!(snapshot.providers().query(added.test()).count()?, 1);
    assert_eq!(snapshot.providers().query(dropped.test()).count()?, 1);
    let predicted = snapshot
        .providers()
        .iter()
        .find(|row| added.matches(row).unwrap())
        .unwrap();
    let changed = configured("second")?;
    let actual = changed.explain();
    let selected = actual.edges()[0].providers[0];
    assert_eq!(
        predicted.provider.address,
        actual.providers()[selected].provider.address
    );
    assert_eq!(changed.run(|n: &u32| *n)?, 22);
    assert_eq!(app.run(|n: &u32| *n)?, 11);
    Ok(())
}

#[test]
fn demand_belongs_to_the_dispatch_even_for_deferred_choices_and_unwind() -> Test {
    let app = App::builder()
        .with_named("one", 1_u32)?
        .with_named("two", 2_u32)?
        .defer::<u32>()
        .build()?;
    assert_eq!(app.explain().deferred[0].selection, Selection::Deferred);
    let count = || app.explain().why("two").unwrap().active_inputs;
    let call = app.select::<u32>("two")?.bind(|_: &u32| count())?;
    assert_eq!(count(), 0);
    assert_eq!(call.run(), 1);
    assert_eq!(count(), 0);
    let aborted = catch_unwind(AssertUnwindSafe(|| {
        let _ = app.select::<u32>("two").unwrap().run(|_: &u32| {
            assert_eq!(count(), 1);
            assert_eq!(app.explain().why("one").unwrap().active_inputs, 0);
            assert_eq!(call.run(), 2);
            panic!("interrupted")
        });
    }));
    assert!(aborted.is_err());
    assert_eq!(count(), 0);
    Ok(())
}

#[test]
fn inspection_cannot_borrow_the_callers_scope_or_activate_the_inspected_app() -> Test {
    struct Reader;
    impl Lifecycle for Reader {
        fn evidence(&self) -> Option<kor::ResourceEvidence> {
            assert!(matches!(
                kor::Scope::current(),
                Err(kor::ScopeError::Outside)
            ));
            Some(kor::ResourceEvidence::default())
        }
    }
    let inspected = App::builder()
        .context(7_u32)
        .with_named("reader", managed(Reader))?
        .build()?;
    let caller = App::builder().context(11_u32).build()?;
    caller.run(|| {
        let facts = inspected.explain();
        assert_eq!(
            facts.why("reader").unwrap().resource.unwrap().phase,
            Phase::Idle
        );
        assert_eq!(*kor::Scope::get::<u32>().unwrap(), 11);
    })?;
    assert!(kor::Scope::current().is_err());
    Ok(())
}

#[test]
fn an_opaque_owner_can_decline_evidence_without_being_probed() -> Test {
    struct Archive;
    impl Lifecycle for Archive {
        fn status(&self) -> Status {
            panic!("no health read")
        }
    }
    let mut app = App::builder()
        .with_named("archive", managed_by(|| Archive))?
        .build()?;
    assert!(!app.explain().why("archive")?.provider.retained);
    app.start()?;
    let before = app.explain();
    let owner = before.why("archive")?;
    assert!(owner.resource.is_none() && owner.provider.retained);
    assert!(owner.to_string().contains("unknown"));
    finish(app.shutdown());
    let after = app.explain();
    assert_eq!(
        after.why("archive")?.resource.unwrap().last_change,
        Some(ResourceChange::Stopped)
    );
    Ok(())
}

#[cfg(feature = "watch")]
#[test]
fn only_a_live_observation_can_supply_existing_health_evidence() -> Test {
    let reads = Arc::new(AtomicUsize::new(0));
    let sample = reads.clone();
    let owner = relay().readiness(move || {
        sample.fetch_add(1, SeqCst);
        Readiness::Ready
    });
    let app = App::builder().with_named("port", managed(owner))?.build()?;
    let socket = finish(app.run(Relay::lease)?)?;
    let state = || app.explain().why("port").unwrap().provider.readiness;
    assert_eq!(state(), Readiness::Unknown);
    let watch = app
        .watch(|c| c.available())
        .on(kor::watch::Change::Entered, |_| {})?;
    assert_eq!(state(), Readiness::Ready);
    assert_eq!(reads.load(SeqCst), 1);
    drop(watch);
    assert_eq!(state(), Readiness::Unknown);
    drop(socket);
    Ok(())
}
