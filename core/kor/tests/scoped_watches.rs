#![forbid(unsafe_code)]
#![cfg(feature = "watch")]

use kor::{
    Access, App, Capability, Events, Lifecycle, RunError, Scope, ScopeError, Source, WatchError,
    managed,
};
use std::future::pending;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::pin;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, mpsc};
use std::task::{Context, Poll, Wake, Waker};

#[derive(linqr::Queryable, Clone, PartialEq)]
struct Reading {
    value: i32,
}

type Test = Result<(), Box<dyn std::error::Error>>;

#[test]
fn a_watch_declared_from_a_local_source_lives_through_the_operation() -> Test {
    let app = App::builder().build()?;
    let (send, calls) = mpsc::channel();
    app.run(|| {
        let stream = Events::<Reading>::new();
        let send = send.clone();
        stream
            .watch(|r| r.value == 1)
            .when(move |_| send.send(1).unwrap());
        stream.publish(Reading { value: 1 }).unwrap();
    })?;
    assert_eq!(calls.try_recv(), Ok(1));
    Ok(())
}

#[test]
fn the_next_statement_can_publish_to_an_ordinary_function() -> Test {
    fn monitor(source: &Source<Reading, i32>, send: mpsc::Sender<i32>) {
        let high = source.watch(|r| r.value >= 10);
        let clear = send.clone();
        high.when(move |r| send.send(r.value).unwrap())
            .otherwise(move |r| clear.send(-r.value).unwrap());
    }
    let app = App::builder().build()?;
    let source = Source::ordered(|_: &Reading| 1, 0, vec![]);
    let (send, calls) = mpsc::channel();
    app.run(|| {
        monitor(&source, send.clone());
        source.commit(1, vec![Reading { value: 10 }]).unwrap();
        assert_eq!(calls.try_recv(), Ok(10));
        source.commit(2, vec![Reading { value: 20 }]).unwrap();
        source.commit(3, vec![]).unwrap();
        assert_eq!(calls.try_recv(), Ok(-20));
    })?;
    source.commit(4, vec![Reading { value: 30 }])?;
    assert!(calls.try_recv().is_err());
    Ok(())
}

#[test]
fn the_first_read_can_race_both_branches_and_a_quiet_one_armed_reaction() -> Test {
    let app = App::builder().build()?;
    for paired in [false, true] {
        let source = Source::connect(
            |_: &Reading| 1,
            |signal| {
                let counter = AtomicUsize::new(0);
                Ok(move || {
                    let read = counter.fetch_add(1, SeqCst);
                    if read < 2 {
                        signal.refresh()?;
                    }
                    Ok(if read == 1 {
                        vec![Reading { value: 3 }]
                    } else {
                        vec![]
                    })
                })
            },
        );
        let high = source.watch(|r| r.value > 0);
        let (send, calls) = mpsc::channel();
        app.run(|| {
            let tx = send.clone();
            let registration = high.when(move |v| tx.send(v.value).unwrap());
            assert!(
                calls.try_recv().is_err(),
                "delivered before assembly finished"
            );
            if paired {
                let tx = send.clone();
                registration.otherwise(move |v| tx.send(-v.value).unwrap());
            }
        })?;
        assert_eq!(
            calls.try_iter().collect::<Vec<_>>(),
            if paired { vec![3, -3] } else { vec![3] }
        );
    }
    Ok(())
}

#[test]
fn publication_on_another_thread_while_otherwise_is_being_built_keeps_both_edges() -> Test {
    let app = App::builder().build()?;
    let source = Source::ordered(|_: &Reading| 1, 0, vec![]);
    let high = source.watch(|r| r.value > 0);
    let (send, calls) = mpsc::channel();
    app.run(|| {
        let tx = send.clone();
        high.when(move |v| tx.send(v.value).unwrap()).otherwise({
            std::thread::scope(|threads| {
                threads
                    .spawn(|| {
                        source.commit(1, vec![Reading { value: 8 }]).unwrap();
                        source.commit(2, vec![]).unwrap();
                    })
                    .join()
                    .unwrap();
            });
            assert!(calls.try_recv().is_err());
            let tx = send.clone();
            move |v| tx.send(-v.value).unwrap()
        });
        assert_eq!(calls.try_iter().collect::<Vec<_>>(), [8, -8]);
    })?;
    Ok(())
}

#[test]
fn a_nested_operation_owns_its_reactions_even_during_group_declaration() -> Test {
    let app = App::builder().build()?;
    let readings = Events::<Reading>::new();
    let listen = || readings.watch(|_| true).when(|_| {});
    let publish = || readings.publish(Reading { value: 2 }).unwrap();
    app.react(|| {
        listen();
        app.run(|| {
            listen();
            assert_eq!(publish(), 1);
        })
        .unwrap();
        assert_eq!(publish(), 0);
        listen();
    })?;
    assert_eq!(publish(), 2);
    Ok(())
}

#[test]
fn a_quiet_change_during_installation_reaches_the_new_handler() -> Test {
    struct Sensor(mpsc::Sender<i32>);
    impl Lifecycle for Sensor {
        fn installed(&self, _: Scope) {
            let source = Source::connect(
                |_: &Reading| 1,
                |signal| {
                    let reads = AtomicUsize::new(0);
                    Ok(move || {
                        if reads.fetch_add(1, SeqCst) == 0 {
                            signal.refresh()?;
                            Ok(vec![])
                        } else {
                            Ok(vec![Reading { value: 7 }])
                        }
                    })
                },
            );
            let send = self.0.clone();
            source
                .watch(|r| r.value > 0)
                .when(move |r| send.send(r.value).unwrap());
        }
    }
    let (send, readings) = mpsc::channel();
    let _app = App::builder().with(managed(Sensor(send))).build()?;
    assert_eq!(readings.try_recv()?, 7);
    Ok(())
}

#[test]
fn a_bound_function_a_nested_call_and_an_unwind_all_have_distinct_lifetimes() -> Test {
    let app = App::builder().build()?;
    let stream = Events::<Reading>::new();
    let high = stream.watch(|r| r.value >= 10);
    let publish = || stream.publish(Reading { value: 10 }).unwrap();
    let bound = app.bind(|| {
        high.when(|_| {});
        publish()
    })?;
    app.run(|| {
        high.when(|_| {});
        assert_eq!(publish(), 1);
        assert_eq!(bound.run(), 2);
        assert_eq!(publish(), 1);
        let failed = catch_unwind(AssertUnwindSafe(|| {
            let _ = app.run(|| {
                high.when(|_| {});
                assert_eq!(publish(), 2);
                panic!("abort this call")
            });
        }));
        assert!(failed.is_err());
        assert_eq!(publish(), 1);
    })?;
    assert_eq!(publish(), 0);
    Ok(())
}

#[test]
fn refusal_belongs_to_the_declaring_scope_and_an_infallible_binding_reports_to_its_parent() -> Test
{
    let app = App::builder().build()?;
    let source = Source::new(|_: &Reading| 1, || Err(WatchError::Incomplete));
    let declare = || {
        source.watch(|_| true).when(|_| panic!("invalid baseline"));
    };
    assert!(matches!(
        app.run(declare),
        Err(RunError::Observation {
            source: WatchError::Incomplete,
            ..
        })
    ));
    let mut waiting = pin!(app.scope(async {
        declare();
        pending::<()>().await;
    }));
    assert_eq!(
        waiting
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop())),
        Poll::Ready(Err(ScopeError::Observation(WatchError::Incomplete)))
    );
    assert!(app.listener_errors().is_empty());
    app.bind(declare)?.run();
    assert_eq!(app.listener_errors(), [WatchError::Incomplete]);
    Ok(())
}

#[test]
fn a_quiet_refusal_wakes_the_correct_operation_and_releases_its_other_work() -> Test {
    struct Notify(AtomicUsize);
    impl Wake for Notify {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, SeqCst);
        }
    }
    let app = App::builder().build()?;
    let events = Events::<Reading>::new();
    let grant = Access::new();
    let mut operation = pin!(app.scope(async {
        events.watch(|_| true).when(|_| {});
        events.watch(|_| true).allowed_by(&grant).when(|_| {});
        pending::<()>().await;
    }));
    let task = Arc::new(Notify(AtomicUsize::new(0)));
    let waker = Waker::from(task.clone());
    let mut cx = Context::from_waker(&waker);
    assert!(operation.as_mut().poll(&mut cx).is_pending());
    assert_eq!(events.publish(Reading { value: 3 })?, 2);
    grant.revoke();
    assert_eq!(task.0.load(SeqCst), 1);
    assert_eq!(
        operation.as_mut().poll(&mut cx),
        Poll::Ready(Err(ScopeError::Observation(WatchError::Revoked)))
    );
    assert_eq!(events.publish(Reading { value: 4 })?, 0);
    Ok(())
}

#[test]
fn a_captured_scope_cannot_start_a_late_read_or_switch_hosts() -> Test {
    let first = App::builder().build()?;
    let second = App::builder().build()?;
    let saved = first.run(Scope::current)??;
    let dormant = Source::new(|_: &Reading| 1, || panic!("expired operation read"));
    saved.enter(|| {
        dormant.watch(|_| true).when(|_| {});
    });
    let bound = first.watch(|c| c.required);
    assert!(matches!(
        second.run(|| {
            bound.when(|_| {});
        }),
        Err(RunError::Observation {
            source: WatchError::WrongHost,
            ..
        })
    ));
    let required = Capability::watch(|c| c.required);
    let monitor = || {
        required
            .watch(|c| c.unavailable())
            .when(|_| {})
            .otherwise(|_| {});
    };
    first.run(monitor)?;
    second.run(monitor)?;
    Ok(())
}
