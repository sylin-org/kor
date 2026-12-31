#![forbid(unsafe_code)]
#![cfg(feature = "watch")]

use kor::{Access, App, Capability, Events, Module, Readiness, Scope, Source, WatchError};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, mpsc};

type Test = Result<(), Box<dyn std::error::Error>>;

#[derive(linqr::Queryable, Clone, PartialEq)]
struct Job {
    id: u64,
    priority: i32,
}

fn job(id: u64, priority: i32) -> Job {
    Job { id, priority }
}

#[test]
fn one_reaction_compares_each_key_and_withdraws_its_last_visible_value() -> Test {
    let queue = Source::ordered(|j: &Job| j.id, 0, vec![job(1, 8), job(2, 2)]);
    let critical = queue.watch(|j| j.priority >= 8);
    let grant = Access::new();
    let (send, received) = mpsc::channel();
    let report = |action| {
        let send = send.clone();
        move |j: &Job| send.send((action, j.id, j.priority)).unwrap()
    };
    let app = App::builder().build()?;
    app.react(|| {
        critical
            .allowed_by(&grant)
            .when(report("show"))
            .otherwise(report("clear"));
    })?;
    assert!(received.try_recv().is_err());
    queue.commit(1, vec![job(1, 9), job(2, 8)])?;
    queue.commit(2, vec![job(1, 2), job(2, 10)])?;
    queue.commit(3, vec![job(1, 1)])?;
    queue.commit(4, vec![job(1, 9)])?;
    grant.revoke();
    queue.commit(5, vec![])?;
    assert_eq!(
        received.try_iter().collect::<Vec<_>>(),
        [
            ("show", 2, 8),
            ("clear", 1, 9),
            ("clear", 2, 10),
            ("show", 1, 9)
        ]
    );
    assert_eq!(app.listener_errors(), [WatchError::Revoked]);
    Ok(())
}

#[test]
fn both_branches_exist_before_a_signal_can_race_the_baseline() -> Test {
    let reads = Arc::new(AtomicUsize::new(0));
    let projections = Arc::new(AtomicUsize::new(0));
    let source = Source::connect(|j: &Job| j.id, {
        let reads = reads.clone();
        move |signal| {
            let reads = reads.clone();
            Ok(move || {
                let read = reads.fetch_add(1, SeqCst);
                if read < 2 {
                    signal.refresh()?;
                }
                Ok(vec![job(1, if read == 1 { 10 } else { 0 })])
            })
        }
    });
    let urgent = source.watch(|j| j.priority > 5).select({
        let projections = projections.clone();
        move |j| {
            projections.fetch_add(1, SeqCst);
            j.id
        }
    });
    let (send, transitions) = mpsc::channel();
    let clear = send.clone();
    let app = App::builder().build()?;
    app.react(|| {
        let report = urgent.when(move |id| send.send((true, *id)).unwrap());
        assert_eq!(reads.load(SeqCst), 0);
        report.otherwise(move |id| clear.send((false, *id)).unwrap());
        assert_eq!(reads.load(SeqCst), 0);
    })?;
    assert_eq!(
        transitions.try_iter().collect::<Vec<_>>(),
        [(true, 1), (false, 1)]
    );
    assert_eq!(reads.load(SeqCst), 3);
    assert_eq!(projections.load(SeqCst), 1, "one comparison per match");
    drop(app);
    source.refresh()?;
    assert_eq!(reads.load(SeqCst), 3);
    Ok(())
}

#[test]
fn a_reusable_question_follows_its_declaring_module_without_changing_inventory() -> Test {
    struct Office(u32);
    let events = Events::<Job>::new();
    let urgent = events.watch(|j| j.priority > 5);
    let (send, calls) = mpsc::channel();
    let register = || {
        let send = send.clone();
        urgent.when(move |_| {
            send.send((
                Scope::get::<Office>().unwrap().0,
                Scope::current().unwrap().path().to_vec(),
            ))
            .unwrap();
        });
    };
    let mut app = App::builder()
        .context(Office(1))
        .react(register)
        .with(Module::new().context(Office(2)).react(register))
        .build()?;
    assert_eq!(app.modules().len(), 1);
    assert_eq!(app.structure().len(), 1);
    assert_eq!(events.publish(job(1, 8))?, 0);
    app.start()?;
    app.start()?;
    assert_eq!(events.publish(job(1, 8))?, 2);
    let mut visits = calls.try_iter().collect::<Vec<_>>();
    visits.sort();
    assert_eq!(visits, [(1, vec![]), (2, vec![0])]);
    Ok(())
}

#[test]
fn nested_calls_release_only_their_own_reactions_and_a_saved_scope_cannot_extend_them() -> Test {
    let app = App::builder().build()?;
    let events = Events::<Job>::new();
    let register = || events.watch(|_| true).when(|_| {});
    app.react(register)?;
    let saved = app.run(|| -> Result<_, WatchError> {
        app.react(register)?;
        assert_eq!(events.publish(job(2, 3))?, 2);
        app.run(|| {
            app.react(register).unwrap();
            assert_eq!(events.publish(job(3, 4)).unwrap(), 3);
        })
        .unwrap();
        assert_eq!(events.publish(job(4, 5))?, 2);
        Ok(Scope::current().unwrap())
    })??;
    assert_eq!(events.publish(job(5, 6))?, 1);
    assert_eq!(
        saved.enter(|| app.react(|| panic!("expired operation"))),
        Err(WatchError::Closed)
    );
    drop(app);
    assert_eq!(events.publish(job(6, 7))?, 0);
    Ok(())
}

#[test]
fn a_failed_group_preserves_existing_reactions_and_never_rebinds_a_foreign_host() -> Test {
    let app = App::builder().build()?;
    let other = App::builder().build()?;
    let events = Events::<Job>::new();
    let register = || events.watch(|_| true).when(|_| {});
    app.react(register)?;
    let missing = other.watch(|c| c.unavailable());
    let result = app.react(|| {
        register();
        missing.when(|_| panic!("wrong host"));
    });
    assert_eq!(result, Err(WatchError::WrongHost));
    assert_eq!(events.publish(job(1, 1))?, 1);
    Ok(())
}

#[test]
fn capability_rules_agree_on_objects_and_in_the_watched_question() -> Test {
    let app = App::builder().with(42u32).require::<u32>().build()?;
    let mut row = app
        .capabilities()
        .into_iter()
        .find(|row| row.required)
        .unwrap();
    let required = Capability::watch(|c| c.required);
    let missing = required.watch(|c| c.unavailable());
    let serving = required.watch(|c| c.available());
    for (status, absent, ready) in [
        (Readiness::Ready, false, true),
        (Readiness::Unavailable, true, false),
        (Readiness::Unknown, false, false),
    ] {
        row.readiness = status;
        assert_eq!(missing.rule().matches(&row)?, absent);
        assert_eq!(serving.rule().matches(&row)?, ready);
        assert_eq!(row.unavailable(), absent);
        assert_eq!(row.available(), ready);
    }
    Ok(())
}

#[test]
#[should_panic(expected = "in app.run")]
fn a_bare_reaction_never_silently_loses_its_owner() {
    Capability::watch(|c| c.unavailable()).when(|_| {});
}

#[test]
#[should_panic(expected = "same expression")]
fn a_branch_cannot_be_attached_after_the_registration_boundary() {
    let mut late = None;
    let _monitor = Module::new().react(|| {
        late = Some(Capability::watch(|c| c.unavailable()).when(|_| {}));
    });
    late.unwrap().otherwise(|_| {});
}

#[test]
fn nested_declarations_and_unwind_restore_the_outer_group() -> Test {
    let events = Events::<Job>::new();
    let register = || events.watch(|_| true).when(|_| {});
    let mut app = App::builder()
        .react(|| {
            register();
            let unused = Module::new().react(register);
            drop(unused);
            assert!(
                catch_unwind(AssertUnwindSafe(|| {
                    let _ = Module::new().react(|| {
                        register();
                        panic!("aborted declaration")
                    });
                }))
                .is_err()
            );
            register();
        })
        .build()?;
    app.start()?;
    assert_eq!(events.publish(job(1, 2))?, 2);
    Ok(())
}
