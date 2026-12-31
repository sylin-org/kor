#![forbid(unsafe_code)]

use std::io;
use std::sync::{Arc, Mutex, OnceLock};
use std::task::{Context, Poll, Waker};

use kor::{
    App, CompositionError, Lease, LeaseError, Lifecycle, LinqSource, Module, Phase, Readiness,
    RunError, Scope, Shared, Status, managed, managed_by, provide,
};

fn now<F: Future>(future: F) -> F::Output {
    match std::pin::pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("unexpected wait"),
    }
}

type Events = Arc<Mutex<Vec<&'static str>>>;
struct Log(Events);
struct Worker(Events);
struct Buffer(Events);
struct Writer {
    log: Events,
    placed: OnceLock<Vec<usize>>,
}

impl Lifecycle for Log {
    async fn shutdown(&self) {
        self.0.lock().unwrap().push("log");
    }
}

impl Lifecycle for Writer {
    fn installed(&self, scope: Scope) {
        self.placed.set(scope.path().to_vec()).unwrap();
    }

    fn status(&self) -> Status {
        assert_eq!(self.placed.get().unwrap(), Scope::current().unwrap().path());
        Status {
            phase: Phase::Open,
            readiness: Readiness::Ready,
            leases: 0,
        }
    }

    async fn shutdown(&self) {
        assert_eq!(Scope::current().unwrap().path(), [0, 2]);
        self.log.lock().unwrap().push("writer");
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        self.0.lock().unwrap().push("buffer");
    }
}

impl Lifecycle for Worker {
    async fn shutdown(&self) {
        self.0.lock().unwrap().push("worker");
    }
}

#[test]
fn the_actual_dependencies_determine_shutdown_order_including_plain_values()
-> Result<(), Box<dyn std::error::Error>> {
    let events = Events::default();
    let group = Module::new()
        .with(managed_by(|b: &Buffer| Worker(b.0.clone())))
        .with(provide(|w: &Writer| {
            assert_eq!(w.placed.get().unwrap(), &[0, 2], "installed before use");
            Buffer(w.log.clone())
        }))
        .with(managed_by(|log: &Log| {
            assert_eq!(Scope::current().unwrap().path(), [0, 2]);
            log.0.lock().unwrap().push("make writer");
            Writer {
                log: log.0.clone(),
                placed: OnceLock::new(),
            }
        }));
    let mut plan = App::new()
        .with(group)
        .with_named("log", managed(Log(events.clone())))?
        .build()?;
    assert!(!plan.if_removed("log")?.viable());
    assert_eq!(plan.if_removed("log")?.affected().len(), 3);
    assert_eq!(plan.of::<Writer>().requirements()[0].providers.len(), 1);
    assert!(matches!(
        plan.run(|_: &Worker| ()),
        Err(RunError::Composition(CompositionError::NeedsStartup { .. }))
    ));
    assert!(matches!(
        plan.bind(|_: &Worker| ()),
        Err(CompositionError::NeedsStartup { .. })
    ));
    assert!(events.lock().unwrap().is_empty());
    plan.start()?;
    plan.start()?;
    assert_eq!(
        plan.of::<Writer>().providers()[0].readiness,
        Readiness::Ready
    );
    plan.run(|w: &Worker| w.0.lock().unwrap().push("use"))?;
    now(plan.shutdown());
    now(plan.shutdown());
    assert!(!plan.capabilities().iter().any(|c| c.retained));
    assert_eq!(
        *events.lock().unwrap(),
        ["make writer", "use", "worker", "buffer", "writer", "log"]
    );
    Ok(())
}

#[test]
fn owner_factories_validate_their_inputs_even_without_a_consumer() {
    let missing = App::new()
        .with(managed_by(|_: &Log| Worker(Events::default())))
        .build();
    assert!(matches!(
        missing,
        Err(CompositionError::MissingDependency { .. })
    ));
    let cycle = App::new()
        .with(managed_by(|_: &Worker| Worker(Events::default())))
        .build();
    assert!(matches!(
        cycle,
        Err(CompositionError::DependencyCycle { .. })
    ));
    let app = App::new().with(managed(Log(Events::default())));
    assert!(matches!(
        app.bind(|_: &Log| ()),
        Err(CompositionError::NeedsHost { .. })
    ));
}

#[test]
fn a_retained_lease_retires_before_the_owner_drains() -> Result<(), Box<dyn std::error::Error>> {
    struct Label(&'static str);
    type Connection = Shared<String, io::Error>;
    type Held = Lease<String, io::Error>;
    let events = Events::default();
    let closed = events.clone();
    let group = Module::new()
        .context(Label("local"))
        .with(provide(|db: &Connection| now(db.lease()).unwrap()))
        .on_start::<Held>()
        .with(managed_by(move || {
            let closed = closed.clone();
            Connection::with_shutdown(
                || async {
                    assert_eq!(Scope::current().unwrap().path(), [0, 1]);
                    Ok(Scope::get::<Label>().unwrap().0.to_string())
                },
                move |name| {
                    let closed = closed.clone();
                    async move {
                        assert_eq!(name, "local");
                        assert_eq!(Scope::current().unwrap().path(), [0, 1]);
                        closed.lock().unwrap().push("closed");
                    }
                },
            )
        }));
    let mut plan = App::new().context(Label("base")).with(group).build()?;
    plan.start()?;
    assert_eq!(plan.of::<Connection>().providers()[0].leases, 1);
    now(plan.shutdown());
    assert_eq!(*events.lock().unwrap(), ["closed"]);
    Ok(())
}

#[test]
fn shutdown_can_resume_after_an_outstanding_lease_and_a_suspended_close()
-> Result<(), Box<dyn std::error::Error>> {
    type Pool = Shared<u8, io::Error>;
    let events = Events::default();
    let finished = events.clone();
    let owner = Pool::with_shutdown(
        || async { Ok(1) },
        move |_| {
            let finished = finished.clone();
            let mut first = true;
            std::future::poll_fn(move |cx| {
                if std::mem::take(&mut first) {
                    finished.lock().unwrap().push("closing");
                    cx.waker().wake_by_ref();
                    Poll::Pending
                } else {
                    finished.lock().unwrap().push("done");
                    Poll::Ready(())
                }
            })
        },
    );
    let mut plan = App::new().with(managed(owner)).build()?;
    let late = plan.run(Pool::lease)?;
    let held = now(plan.run(Pool::lease)?)?;
    let state = plan.of::<Pool>().providers();
    assert_eq!(state[0].readiness, Readiness::Unknown);
    assert_eq!(
        state
            .query(|c| c.phase == Some(Phase::Open) && c.leases == 1)
            .count()?,
        1
    );
    let mut cx = Context::from_waker(Waker::noop());
    assert!(
        Box::pin(plan.shutdown())
            .as_mut()
            .poll(&mut cx)
            .is_pending()
    );
    assert!(matches!(now(late), Err(LeaseError::Closed)));
    assert!(plan.app().bind(|| ()).is_err());
    assert!(plan.select::<Pool>("anything").is_err());
    drop(held);
    assert!(
        Box::pin(plan.shutdown())
            .as_mut()
            .poll(&mut cx)
            .is_pending()
    );
    assert_eq!(plan.capabilities()[0].phase, Some(Phase::Closing));
    now(plan.shutdown());
    let state = &plan.capabilities()[0];
    assert_eq!(state.phase, Some(Phase::Closed));
    assert_eq!(state.readiness, Readiness::Unavailable);
    assert_eq!(*events.lock().unwrap(), ["closing", "done"]);
    Ok(())
}

#[test]
fn a_deadline_releases_only_its_own_wait_on_a_managed_resource()
-> Result<(), Box<dyn std::error::Error>> {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
    type Feed = Shared<(), io::Error>;
    struct Caller;
    let opens = Arc::new(AtomicUsize::new(0));
    let release = Arc::new(AtomicBool::new(false));
    let attempts = opens.clone();
    let ready = release.clone();
    let feed = Feed::new(move || {
        attempts.fetch_add(1, SeqCst);
        let ready = ready.clone();
        std::future::poll_fn(move |cx| {
            assert!(Scope::get::<Caller>().is_err());
            if ready.load(SeqCst) {
                Poll::Ready(Ok(()))
            } else {
                cx.waker().wake_by_ref();
                Poll::Pending
            }
        })
    });
    let mut plan = App::new().with(managed(feed)).build()?;
    let mut first_poll = true;
    let deadline = std::future::poll_fn(move |cx| {
        if std::mem::take(&mut first_poll) {
            cx.waker().wake_by_ref();
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    });
    let mut a = Box::pin(
        plan.scope(plan.run(Feed::lease)?)
            .with(Caller)
            .until(deadline),
    );
    let mut b = Box::pin(plan.scope(plan.run(Feed::lease)?).with(Caller));
    let mut cx = Context::from_waker(Waker::noop());
    assert!(a.as_mut().poll(&mut cx).is_pending());
    assert!(b.as_mut().poll(&mut cx).is_pending());
    assert!(matches!(now(a), Err(kor::ScopeError::Deadline)));
    release.store(true, SeqCst);
    let lease = now(b)??;
    assert_eq!(opens.load(SeqCst), 1);
    drop(lease);
    now(plan.shutdown());
    Ok(())
}

#[test]
fn previews_skip_health_callbacks_and_an_explicit_observation_wins()
-> Result<(), Box<dyn std::error::Error>> {
    let reads = Events::default();
    struct Sink(Events);
    impl Lifecycle for Sink {
        fn status(&self) -> Status {
            self.0.lock().unwrap().push("read");
            Status {
                readiness: Readiness::Ready,
                ..Status::default()
            }
        }
    }
    let observed = reads.clone();
    let mut plan = App::new()
        .with_named("prefix", String::from("app"))?
        .with(managed_by(move |_: &String| Sink(observed.clone())))
        .build()?;
    plan.start()?;
    assert_eq!(plan.if_removed("prefix")?.affected().len(), 1);
    assert!(reads.lock().unwrap().is_empty());
    assert_eq!(plan.capabilities()[1].readiness, Readiness::Ready);
    assert_eq!(
        plan.capabilities_with(|_| Readiness::Unknown)[1].readiness,
        Readiness::Unknown
    );
    now(plan.shutdown());
    Ok(())
}
