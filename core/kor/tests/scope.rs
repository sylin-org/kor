#![forbid(unsafe_code)]

use std::future::{pending, poll_fn, ready};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::task::{Context, Poll, Wake, Waker};
use std::thread;

use kor::{App, Scope, ScopeError, provide};

fn poll<F: Future>(future: Pin<&mut F>, waker: &Waker) -> Poll<F::Output> {
    future.poll(&mut Context::from_waker(waker))
}

fn now<F: Future>(future: F) -> F::Output {
    let Poll::Ready(result) = poll(std::pin::pin!(future), Waker::noop()) else {
        panic!("expected immediate completion")
    };
    result
}

struct Tenant(&'static str);
struct Region(&'static str);

#[test]
fn assembled_facts_follow_the_host_snapshot_and_restore_after_cancellation() {
    struct CheckDrop;
    impl Drop for CheckDrop {
        fn drop(&mut self) {
            assert_eq!(Scope::get::<Region>().unwrap().0, "nested");
        }
    }

    let host = App::builder()
        .with(kor::assemble(|_: &[kor::Contribution<'_, Tenant>]| {
            Ok::<_, std::convert::Infallible>(Region("east"))
        }))
        .context_from::<Region>();
    let before = host.scope(async { Scope::get::<Region>() });
    let east = host.build().unwrap();
    assert!(matches!(
        now(before).unwrap(),
        Err(ScopeError::Missing { .. })
    ));
    let west = App::builder().context(Region("west")).build().unwrap();
    let bound = east.bind(|region: &Region| region.0).unwrap();
    now(east.scope(async {
        let work = east
            .scope(async {
                let _guard = CheckDrop;
                assert_eq!(bound.run(), "east");
                assert_eq!(west.run(Scope::get::<Region>).unwrap().unwrap().0, "west");
                pending::<()>().await;
            })
            .with(Region("nested"));
        let mut task = Box::pin(work);
        assert!(poll(task.as_mut(), Waker::noop()).is_pending());
        drop(task);
        assert_eq!(Scope::get::<Region>().unwrap().0, "east");
    }))
    .unwrap();
    assert!(matches!(Scope::current(), Err(ScopeError::Outside)));
}

fn location() -> (&'static str, &'static str) {
    (
        Scope::get::<Region>().unwrap().0,
        Scope::get::<Tenant>().unwrap().0,
    )
}

#[test]
fn interleaved_roots_and_nested_overrides_restore_the_previous_caller() {
    let east = App::new().context(Region("east")).build().unwrap();
    let west = App::new().context(Region("west"));
    let bound = east.bind(location).unwrap();
    let mut first = true;
    let mut call = Box::pin(
        east.scope(poll_fn(|cx| {
            assert_eq!(bound.run(), ("east", "A"));
            assert_eq!(east.run(location).unwrap(), ("east", "A"));
            assert_eq!(
                now(east.scope(async { location() })).unwrap(),
                ("east", "A")
            );
            if first {
                first = false;
                cx.waker().wake_by_ref();
                return Poll::Pending;
            }
            let nested = east
                .scope(async {
                    assert_eq!(location(), ("east", "B"));
                    Err::<(), _>("declined")
                })
                .with(Tenant("B"));
            assert_eq!(now(nested).unwrap(), Err("declined"));
            assert_eq!(location(), ("east", "A"));
            now(west.scope(async {
                assert!(matches!(
                    Scope::get::<Tenant>(),
                    Err(ScopeError::Missing { .. })
                ));
                assert_eq!(Scope::get::<Region>().unwrap().0, "west");
                assert!(matches!(
                    east.run(Scope::get::<Tenant>).unwrap(),
                    Err(ScopeError::Missing { .. })
                ));
            }))
            .unwrap();
            Poll::Ready(location())
        }))
        .with(Tenant("A")),
    );

    assert!(poll(call.as_mut(), Waker::noop()).is_pending());
    assert!(matches!(Scope::current(), Err(ScopeError::Outside)));
    assert_eq!(
        now(west.scope(async { location() }).with(Tenant("C"))).unwrap(),
        ("west", "C")
    );
    assert_eq!(now(call).unwrap(), ("east", "A"));
    assert!(Scope::current().is_err());
}

#[test]
fn task_handoff_is_explicit_and_uses_the_same_clock_and_sequence_as_startup() {
    struct Clock(u64);
    struct Sequence(AtomicUsize);
    #[derive(Debug, PartialEq, Eq)]
    struct Stamp(u64, usize);
    fn stamp() -> Stamp {
        Stamp(
            Scope::get::<Clock>().unwrap().0,
            Scope::get::<Sequence>().unwrap().0.fetch_add(1, SeqCst),
        )
    }
    let mut plan = App::new()
        .context(Clock(410))
        .context(Sequence(AtomicUsize::new(70)))
        .with(provide(stamp))
        .on_start::<Stamp>()
        .build()
        .unwrap();
    plan.start().unwrap();
    plan.run(|initial: &Stamp| assert_eq!(*initial, Stamp(410, 70)))
        .unwrap();
    now(plan
        .scope(async {
            let here = Scope::current().unwrap();
            assert!(here.path().is_empty());
            let child = here.carry(async {
                assert_eq!(Scope::get::<Tenant>().unwrap().0, "A");
                stamp()
            });
            let received = thread::spawn(move || {
                assert!(Scope::current().is_err());
                let answer = now(child).unwrap();
                assert!(Scope::current().is_err());
                answer
            })
            .join()
            .unwrap();
            assert_eq!(received, Stamp(410, 71));
            assert_eq!(stamp(), Stamp(410, 72));
        })
        .with(Tenant("A")))
    .unwrap();
    assert!(Scope::current().is_err());
}

#[test]
fn missing_requirements_and_expired_deadlines_refuse_before_the_first_effect() {
    let app = App::new();
    let effect = || async { panic!("must not run") };
    let missing = now(app.scope(effect()).requiring::<Tenant>());
    assert!(matches!(missing, Err(ScopeError::Missing { .. })));
    assert!(missing.unwrap_err().to_string().contains("Tenant"));
    let expired = now(app.scope(effect()).until(ready(())));
    assert!(matches!(expired, Err(ScopeError::Deadline)));
    let supplied = app
        .scope(async { Scope::get::<Tenant>().unwrap().0 })
        .requiring::<Tenant>()
        .with(Tenant("A"));
    assert_eq!(now(supplied).unwrap(), "A");
    assert!(Scope::current().is_err());
}

#[test]
fn cancellation_timeout_and_unwind_leave_the_outer_operation_intact() {
    struct Record<'a>(&'a std::cell::Cell<Option<&'static str>>);
    impl Drop for Record<'_> {
        fn drop(&mut self) {
            self.0
                .set(Scope::get::<Tenant>().ok().map(|tenant| tenant.0));
        }
    }

    let app = App::new();
    now(app
        .scope(async {
            let observed = std::cell::Cell::new(None);
            let work = || async {
                let _record = Record(&observed);
                pending::<()>().await;
            };
            let mut abandoned = Box::pin(app.scope(work()).with(Tenant("canceled")));
            assert!(poll(abandoned.as_mut(), Waker::noop()).is_pending());
            drop(abandoned);
            assert_eq!(observed.take(), Some("canceled"));
            assert_eq!(Scope::get::<Tenant>().unwrap().0, "outer");

            let mut elapsed = false;
            let deadline = poll_fn(move |cx| {
                if std::mem::replace(&mut elapsed, true) {
                    return Poll::Ready(());
                }
                cx.waker().wake_by_ref();
                Poll::Pending
            });
            let mut timed = Box::pin(app.scope(work()).with(Tenant("timed")).until(deadline));
            assert!(poll(timed.as_mut(), Waker::noop()).is_pending());
            assert!(matches!(now(timed), Err(ScopeError::Deadline)));
            assert_eq!(observed.take(), Some("timed"));
            assert_eq!(Scope::get::<Tenant>().unwrap().0, "outer");

            let panic = catch_unwind(AssertUnwindSafe(|| {
                now(app
                    .scope(async { panic!("halt") })
                    .with(Tenant("panicking")))
            }));
            assert!(panic.is_err());
            assert_eq!(Scope::get::<Tenant>().unwrap().0, "outer");
        })
        .with(Tenant("outer")))
    .unwrap();
    assert!(Scope::current().is_err());
}

#[derive(Default)]
struct Signal(AtomicUsize);

impl Wake for Signal {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, SeqCst);
    }
}

#[test]
fn shutdown_wakes_admitted_operations_and_refuses_unpolled_or_new_work() {
    let mut plan = App::new().build().unwrap();
    let late = plan.scope(async { panic!("stale admission") });
    let mut active = Box::pin(plan.scope(pending::<()>()));
    let previous = Arc::new(Signal::default());
    let worker = Arc::new(Signal::default());
    let owner = Arc::new(Signal::default());
    assert!(poll(active.as_mut(), &previous.clone().into()).is_pending());
    assert!(poll(active.as_mut(), &worker.clone().into()).is_pending());
    let mut closing = Box::pin(plan.shutdown());
    assert!(poll(closing.as_mut(), &owner.clone().into()).is_pending());
    assert!(worker.0.load(SeqCst) > 0);
    assert_eq!(previous.0.load(SeqCst), 0);
    assert!(matches!(now(active), Err(ScopeError::Closed)));
    assert!(owner.0.load(SeqCst) > 0);
    now(closing);
    assert!(matches!(now(late), Err(ScopeError::Closed)));
    assert!(matches!(
        now(plan.scope(ready(()))),
        Err(ScopeError::Closed)
    ));
    assert!(plan.run(|| panic!("late call")).is_err());
    assert!(plan.bind(|| ()).is_err());
    assert!(plan.start().is_err());
    now(plan.shutdown());
}

#[test]
fn dropping_the_host_closes_detached_work() {
    let detached = {
        let plan = App::new().build().unwrap();
        plan.scope(async { panic!("host gone") })
    };
    assert!(matches!(now(detached), Err(ScopeError::Closed)));
}

#[test]
fn a_panicking_destructor_cannot_strand_a_canceled_operation() {
    struct Cleanup;
    impl Drop for Cleanup {
        fn drop(&mut self) {
            panic!("cleanup failed");
        }
    }

    let mut plan = App::new().build().unwrap();
    let mut active = Box::pin(plan.scope(async {
        let _guard = Cleanup;
        pending::<()>().await;
    }));
    assert!(poll(active.as_mut(), Waker::noop()).is_pending());
    assert!(catch_unwind(AssertUnwindSafe(|| drop(active))).is_err());
    assert!(Scope::current().is_err());
    now(plan.shutdown());
}
