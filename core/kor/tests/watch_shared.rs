#![forbid(unsafe_code)]
#![cfg(feature = "watch")]

mod support;

use std::future::poll_fn;
use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::pin::{Pin, pin};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, mpsc};
use std::task::{Context, Poll, Waker};

use kor::watch::Change::{Entered, Exited, Modified};
use kor::{
    App, Capability, LeaseError, Module, Phase, Readiness, Scope, Shared, managed, managed_by,
};

type Listener = Shared<TcpListener, io::Error>;
type Result = std::result::Result<(), Box<dyn std::error::Error>>;

fn poll<F: Future>(task: Pin<&mut F>) -> Poll<F::Output> {
    task.poll(&mut Context::from_waker(Waker::noop()))
}

fn now<F: Future>(task: F) -> F::Output {
    match poll(pin!(task)) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("expected immediate progress"),
    }
}

#[test]
fn an_operation_can_discover_a_late_owner_without_opening_it_or_reading_early() -> Result {
    struct Region;
    let reads = Arc::new(AtomicUsize::new(0));
    let accepting = Arc::new(AtomicBool::new(true));
    let inbox = managed_by({
        let reads = reads.clone();
        let accepting = accepting.clone();
        move || {
            let reads = reads.clone();
            let accepting = accepting.clone();
            Shared::new(|| async { TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) }).readiness(
                move || {
                    assert!(Scope::get::<Region>().is_ok());
                    reads.fetch_add(1, SeqCst);
                    if accepting.load(SeqCst) {
                        Readiness::Ready
                    } else {
                        Readiness::Unavailable
                    }
                },
            )
        }
    });
    let mut app = App::builder()
        .with(Module::new().context(Region).with(inbox))
        .require::<Listener>()
        .build()?;
    let missing = Capability::watch(|c| c.required).watch(|c| c.unavailable());
    app.start()?;
    let lease = now(app.run(Listener::lease)?)?;
    let address = lease.local_addr()?;
    assert_eq!(reads.load(SeqCst), 0);
    let (send, reports) = mpsc::channel();
    app.run(|| {
        let send = send.clone();
        missing.when(move |row| send.send(row.leases).unwrap());
        assert_eq!(reads.load(SeqCst), 1);
        assert!(reports.try_recv().is_err());
        accepting.store(false, SeqCst);
        app.refresh_capabilities();
        assert_eq!(reports.try_recv(), Ok(1));
    })?;
    let before = reads.load(SeqCst);
    app.refresh_capabilities();
    assert_eq!(reads.load(SeqCst), before);
    drop(lease);
    let _rebound = support::rebind(address)?;
    now(app.shutdown());
    Ok(())
}

#[test]
fn a_pending_request_does_not_retain_the_installations_health_reader() -> Result {
    let health = Arc::new(Readiness::Ready);
    let weak = Arc::downgrade(&health);
    let listener = Shared::new(|| async { TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) })
        .readiness(move || *health);
    let pending = listener.lease();
    let mut app = App::builder().with(managed(listener)).build()?;
    app.start()?;
    let status = app
        .watch(|c| c.phase.is_some())
        .on(Modified, |_: &Capability| {})?;
    assert!(weak.upgrade().is_some());
    drop(app);
    assert!(!status.is_active());
    assert!(weak.upgrade().is_none());
    assert!(matches!(now(pending), Err(LeaseError::Closed)));
    Ok(())
}

#[test]
fn a_late_status_read_cannot_hide_a_more_recent_change() -> Result {
    use std::sync::Mutex;
    use std::time::Duration;
    let timeout = Duration::from_secs(10);
    let (sampled, pending) = mpsc::channel();
    let (resume, wait) = mpsc::channel();
    let wait = Mutex::new(wait);
    let pause = Arc::new(AtomicBool::new(false));
    let accepting = Arc::new(AtomicBool::new(true));
    let listener =
        Shared::new(|| async { TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) }).readiness({
            let pause = pause.clone();
            let accepting = accepting.clone();
            move || {
                let ready = accepting.load(SeqCst);
                if pause.swap(false, SeqCst) {
                    sampled.send(()).unwrap();
                    wait.lock().unwrap().recv_timeout(timeout).unwrap();
                }
                if ready {
                    Readiness::Ready
                } else {
                    Readiness::Unavailable
                }
            }
        });
    let mut app = App::builder().with(managed(listener)).build()?;
    app.start()?;
    let lease = now(app.run(Listener::lease)?)?;
    let status = app
        .watch(|c| c.phase.is_some())
        .on(Modified, |_: &Capability| {})?;
    // Invalidate the same observation both from its owner and from the host.
    for full_refresh in [false, true] {
        accepting.store(true, SeqCst);
        app.run(Listener::health_changed)?;
        assert_eq!(status.current()?[0].readiness, Readiness::Ready);
        std::thread::scope(|scope| {
            pause.store(true, SeqCst);
            let first = scope.spawn(|| app.run(Listener::health_changed).unwrap());
            pending.recv_timeout(timeout).unwrap();
            accepting.store(false, SeqCst);
            if full_refresh {
                app.refresh_capabilities();
            } else {
                app.run(Listener::health_changed).unwrap();
            }
            resume.send(()).unwrap();
            first.join().unwrap();
        });
        assert_eq!(status.current()?[0].readiness, Readiness::Unavailable);
    }
    drop(lease);
    now(app.shutdown());
    Ok(())
}

#[test]
fn an_outage_can_end_without_positive_evidence_of_recovery() -> Result {
    let ready = Arc::new(AtomicBool::new(false));
    let accepting = ready.clone();
    let inbox = Shared::new(|| async { TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) }).readiness(
        move || {
            if accepting.load(SeqCst) {
                Readiness::Ready
            } else {
                Readiness::Unavailable
            }
        },
    );
    let (send, changes) = mpsc::channel();
    let report = |action| {
        let send = send.clone();
        move |row: &Capability| send.send((action, row.readiness)).unwrap()
    };
    let mut app = App::builder()
        .with(managed(inbox))
        .require::<Listener>()
        .react(|| {
            let required = Capability::watch(|c| c.required);
            let missing = required.watch(|c| c.unavailable());
            missing.when(report("outage")).otherwise(report("clear"));
            required.watch(|c| c.available()).when(report("ready"));
        })
        .build()?;
    app.start()?;
    let lease = now(app.run(Listener::lease)?)?;
    assert_eq!(changes.try_recv()?, ("outage", Readiness::Unavailable));
    drop(lease);
    assert_eq!(changes.try_recv()?, ("clear", Readiness::Unavailable));
    assert!(changes.try_recv().is_err());
    ready.store(true, SeqCst);
    let serving = now(app.run(Listener::lease)?)?;
    assert_eq!(changes.try_recv()?, ("ready", Readiness::Ready));
    drop(serving);
    now(app.shutdown());
    assert!(changes.try_recv().is_err());
    Ok(())
}

#[test]
fn an_existing_outage_is_a_baseline_and_idle_is_not_recovery() -> Result {
    struct Region;
    let accepting = Arc::new(AtomicBool::new(false));
    let reads = Arc::new(AtomicUsize::new(0));
    let listener =
        Shared::new(|| async { TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) }).readiness({
            let accepting = accepting.clone();
            let reads = reads.clone();
            move || {
                assert!(Scope::get::<Region>().is_ok());
                reads.fetch_add(1, SeqCst);
                if accepting.load(SeqCst) {
                    Readiness::Ready
                } else {
                    Readiness::Unavailable
                }
            }
        });
    let mut app = App::builder()
        .with(Module::new().context(Region).with(managed(listener)))
        .require::<Listener>()
        .build()?;
    app.start()?;

    let required = app.watch(|c| c.required);
    let outages = required.watch(|c| c.readiness == Readiness::Unavailable);
    let lease = now(app.run(Listener::lease)?)?;
    let address = lease.local_addr()?;
    app.run(Listener::health_changed)?;
    assert_eq!(reads.load(SeqCst), 0);

    let (tx, alerts) = mpsc::channel();
    let active = outages.on(Entered, move |row: &Capability| {
        tx.send(row.path.clone()).unwrap()
    })?;
    assert_eq!(active.current()?.len(), 1);
    assert!(alerts.try_recv().is_err());
    let (tx, recoveries) = mpsc::channel();
    let ready = required
        .watch(|c| c.readiness == Readiness::Ready)
        .on(Entered, move |_: &Capability| tx.send(()).unwrap())?;

    accepting.store(true, SeqCst);
    app.run(Listener::health_changed)?;
    assert_eq!(recoveries.try_recv(), Ok(()));
    assert!(active.current()?.is_empty());

    accepting.store(false, SeqCst);
    app.run(Listener::health_changed)?;
    app.run(Listener::health_changed)?;
    assert_eq!(alerts.try_recv()?, Some(vec![0, 0]));
    assert!(alerts.try_recv().is_err());
    drop(lease);
    assert!(active.current()?.is_empty());
    assert!(ready.current()?.is_empty());
    assert!(recoveries.try_recv().is_err());
    assert_eq!(app.modules().len(), 1);
    let _rebound = support::rebind(address)?;

    active.stop();
    ready.stop();
    let before = reads.load(SeqCst);
    let second = now(app.run(Listener::lease)?)?;
    app.run(Listener::health_changed)?;
    assert_eq!(reads.load(SeqCst), before);
    drop(second);
    now(app.shutdown());
    Ok(())
}

#[test]
fn failed_open_reports_once_and_a_successful_retry_updates_every_lease_count() -> Result {
    let busy = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let address = busy.local_addr()?;
    let attempts = Arc::new(AtomicUsize::new(0));
    let count = attempts.clone();
    let listener = Shared::new(move || {
        let first = count.fetch_add(1, SeqCst) == 0;
        async move {
            if first {
                TcpListener::bind(address)
            } else {
                TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            }
        }
    })
    .readiness(|| Readiness::Ready);
    let mut app = App::builder()
        .with(managed(listener))
        .require::<Listener>()
        .build()?;
    app.start()?;
    let required = app.watch(|c| c.required);
    let (tx, failures) = mpsc::channel();
    let outages = required
        .watch(|c| c.readiness == Readiness::Unavailable)
        .on(Entered, move |_: &Capability| tx.send(()).unwrap())?;
    let serving = required.watch(|c| c.phase == Some(Phase::Open));
    let (tx, counts) = mpsc::channel();
    let leases = serving.on(Modified, move |c: &Capability| tx.send(c.leases).unwrap())?;
    let (tx, releases) = mpsc::channel();
    let released = serving.on(Exited, move |_: &Capability| tx.send(()).unwrap())?;
    assert_eq!(attempts.load(SeqCst), 0);

    assert!(
        matches!(now(app.run(Listener::lease)?), Err(LeaseError::Open(e)) if e.kind() == io::ErrorKind::AddrInUse)
    );
    assert_eq!(failures.try_recv(), Ok(()));
    let first = now(app.run(Listener::lease)?)?;
    assert!(failures.try_recv().is_err());
    assert!(outages.current()?.is_empty());
    assert_eq!(leases.current()?[0].leases, 1);
    assert!(counts.try_recv().is_err());
    let second = now(app.run(Listener::lease)?)?;
    assert_eq!(counts.try_recv()?, 2);
    drop(first);
    assert_eq!(counts.try_recv()?, 1);
    assert!(releases.try_recv().is_err());
    let other = second.local_addr()?;
    now(second.release());
    assert_eq!(releases.try_recv(), Ok(()));
    assert!(released.current()?.is_empty());
    assert_eq!(attempts.load(SeqCst), 2);
    let _rebound = support::rebind(other)?;
    now(app.shutdown());
    assert!(!leases.is_active());
    Ok(())
}

async fn pause_once() {
    let mut first = true;
    poll_fn(|cx| {
        if std::mem::take(&mut first) {
            cx.waker().wake_by_ref();
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    })
    .await
}

#[test]
fn observing_a_pending_open_or_close_never_drives_the_resource() -> Result {
    let listener = Shared::with_shutdown(
        || async {
            pause_once().await;
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        },
        |socket| async move {
            pause_once().await;
            drop(socket);
        },
    );
    let mut app = App::builder().with(managed(listener)).build()?;
    app.start()?;
    let status = app
        .watch(|c| c.phase.is_some())
        .on(Modified, |_: &Capability| {})?;
    let phase = || Ok::<_, Box<dyn std::error::Error>>(status.current()?[0].phase.unwrap());
    assert_eq!(phase()?, Phase::Idle);
    let mut opening = Box::pin(app.run(Listener::lease)?);
    assert!(poll(opening.as_mut()).is_pending());
    assert_eq!(phase()?, Phase::Opening);
    drop(opening);
    assert_eq!(phase()?, Phase::Idle);

    let mut opening = pin!(app.run(Listener::lease)?);
    assert!(poll(opening.as_mut()).is_pending());
    let lease = now(opening)?;
    let address = lease.local_addr()?;
    assert_eq!(phase()?, Phase::Open);
    let mut closing = pin!(lease.release());
    assert!(poll(closing.as_mut()).is_pending());
    assert_eq!(phase()?, Phase::Closing);
    assert!(TcpListener::bind(address).is_err());
    now(closing);
    assert_eq!(phase()?, Phase::Idle);
    let _rebound = support::rebind(address)?;
    now(app.shutdown());
    Ok(())
}
