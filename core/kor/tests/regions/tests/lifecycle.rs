#![forbid(unsafe_code)]

use std::error::Error;
use std::io;
use std::net::TcpListener;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::task::{Context, Poll, Wake, Waker};

use accounting::inbox::{self, Inbox, Journal, Reader};
use accounting::{Clock, TLS, TlsVerify};
use kor::{App, Capability, LinqSource, Phase, Plan, Readiness, Scope, Setting};
use regional_host::RetryEnabled;
use regions::erp::erp;

// Poll all tasks on this thread. No task gets a second turn without a wake.
struct Signal(AtomicBool);

impl Wake for Signal {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::Release);
    }
}

struct Task<F>(Pin<Box<F>>, Arc<Signal>);

impl<F: Future> Task<F> {
    fn new(future: F) -> Self {
        Self(Box::pin(future), Arc::new(Signal(AtomicBool::new(true))))
    }

    fn tick(&mut self) -> Poll<F::Output> {
        assert!(self.1.0.swap(false, Ordering::AcqRel), "lost wake");
        let wake = Waker::from(self.1.clone());
        let result = self.0.as_mut().poll(&mut Context::from_waker(&wake));
        assert!(Scope::current().is_err(), "scope leaked between tasks");
        result
    }

    fn finish(mut self) -> F::Output {
        for _ in 0..10 {
            if let Poll::Ready(output) = self.tick() {
                return output;
            }
        }
        panic!("task did not finish");
    }
}

fn state(plan: &Plan, path: &str) -> Capability {
    plan.capabilities()
        .into_iter()
        .find(|row| row.address.as_deref() == Some(path))
        .unwrap()
}

async fn request(plan: &Plan, name: &str, clock: u64) -> io::Result<Inbox> {
    let check = || {
        assert_eq!(Scope::get::<Reader>().unwrap().0, name);
        assert_eq!(Scope::get::<Clock>().unwrap().0, clock);
    };
    check();
    let inbox = inbox::listen(plan).await?;
    check();
    Ok(inbox)
}

fn check_journal(journal: &Journal, clock: u64, path: &[usize]) {
    let entries = journal.entries();
    assert_eq!(
        entries.iter().map(|entry| entry.step).collect::<Vec<_>>(),
        [
            "opening",
            "bound",
            "resumed",
            "accepting",
            "retiring",
            "closing",
            "closed"
        ]
    );
    for entry in entries {
        assert_eq!(entry.reader, None, "{entry:?}");
        assert_eq!(entry.clock, clock);
        assert_eq!(entry.office, "accounting");
        assert_eq!(entry.path, path);
    }
}

#[test]
fn private_listener_stays_with_its_installation_when_the_first_caller_cancels()
-> Result<(), Box<dyn Error>> {
    const AR: &str = "erp/accounting/receivables";
    let (tx, rx) = mpsc::channel();
    let retry = Setting::parse("retry", RetryEnabled(true), |s| {
        s.parse().ok().map(RetryEnabled)
    });
    let nested = Journal::default();
    let mut suite = inbox::select(
        App::new()
            .context(Clock(42))
            .context(nested.clone())
            .with_named("erp", erp(tx)?)?
            .with(retry.offer())
            .pin(TLS, TlsVerify(false)),
        AR,
    )
    .build()?;
    let flat = Journal::default();
    let mut standalone = inbox::select(
        App::new()
            .context(Clock(7))
            .context(flat.clone())
            .with_named("accounting", inbox::feeds()?)?,
        "accounting/receivables",
    )
    .build()?;

    assert_eq!(state(&suite, AR).phase, Some(Phase::Idle));
    assert_eq!(state(&suite, "erp/period").readiness, Readiness::Ready);
    assert!(suite.run(|r: &RetryEnabled| r.0)?);
    assert!(nested.entries().is_empty());
    let mut first = Task::new(
        suite
            .scope(request(&suite, "A", 99))
            .with(Reader("A"))
            .with(Clock(99)),
    );
    let mut second = Task::new(suite.scope(request(&suite, "B", 42)).with(Reader("B")));
    let mut other = Task::new(
        standalone
            .scope(request(&standalone, "C", 7))
            .with(Reader("C")),
    );
    assert!(first.tick().is_pending());
    assert!(other.tick().is_pending());
    assert!(second.tick().is_pending());
    assert_eq!(state(&suite, AR).phase, Some(Phase::Opening));
    drop(first);
    assert!(Scope::current().is_err());
    let local = other.finish()??;
    let surviving = second.finish()??;
    assert!(local.verified);
    assert!(!surviving.verified);
    let address = surviving.address()?;
    assert_ne!(address, local.address()?);
    assert!(TcpListener::bind(address).is_err());
    let live = suite.capabilities();
    assert_eq!(
        live.query(|r| r.leases == 1 && r.readiness == Readiness::Ready)
            .count()?,
        1
    );
    assert_eq!(state(&suite, AR).phase, Some(Phase::Open));
    surviving.pause_intake();
    let paused = state(&suite, AR);
    assert_eq!(paused.phase, Some(Phase::Open));
    assert_eq!(paused.readiness, Readiness::Unavailable);
    assert_eq!(paused.leases, 1);
    assert_eq!(
        state(&standalone, "accounting/receivables").readiness,
        Readiness::Ready
    );
    assert_eq!(
        state(&suite, "erp/accounting/payables").phase,
        Some(Phase::Idle)
    );

    Task::new(
        suite
            .scope(async move { drop(surviving) })
            .with(Reader("B")),
    )
    .finish()?;
    assert_eq!(state(&suite, AR).phase, Some(Phase::Closing));
    let mut stop = Task::new(suite.shutdown());
    assert!(stop.tick().is_pending());
    assert!(TcpListener::bind(address).is_err());
    stop.finish();
    drop(TcpListener::bind(address)?);
    check_journal(&nested, 42, &[0, 0, 0]);
    assert_eq!(state(&suite, AR).phase, Some(Phase::Closed));
    assert_eq!(
        state(&suite, "erp/period").readiness,
        Readiness::Unavailable
    );
    assert_eq!(rx.try_recv()?, 42);
    Task::new(suite.shutdown()).finish();
    assert!(rx.try_recv().is_err());

    assert_eq!(state(&standalone, "accounting/receivables").leases, 1);
    drop(local);
    Task::new(standalone.shutdown()).finish();
    check_journal(&flat, 7, &[0, 0]);
    Ok(())
}

#[cfg(feature = "watch")]
#[test]
fn a_sibling_can_watch_accounting_without_borrowing_the_callers_scope() -> Result<(), Box<dyn Error>>
{
    use kor::Module;
    use kor::watch::Change::Entered;

    const AR: &str = "erp/accounting/receivables";
    let (tx, rx) = mpsc::channel();
    let (send, changes) = mpsc::channel();
    let report = |action: &'static str| {
        let send = send.clone();
        move |row: &Capability| {
            assert!(Scope::get::<Reader>().is_err());
            assert_eq!(Scope::get::<Clock>().unwrap().0, 99);
            send.send((action, row.clone())).unwrap();
        }
    };
    let observer = Module::new().context(Clock(99)).react(|| {
        let in_use = Capability::watch(|c| c.leases > 0);
        let available = in_use.watch(|c| c.readiness == Readiness::Ready);
        available
            .when(report("offer"))
            .otherwise(report("withdraw"));
    });
    let mut app = inbox::select(
        App::builder()
            .context(Clock(42))
            .context(Journal::default())
            .with_named("erp", erp(tx)?)?
            .with_named("observer", observer)?,
        AR,
    )
    .build()?;
    let modules = app.modules();
    let accounting = modules
        .iter()
        .find(|m| m.branch.as_deref() == Some("accounting"))
        .unwrap();
    app.start()?;
    app.start()?;
    let connection = Task::new(
        app.scope(request(&app, "B", 7))
            .with(Reader("B"))
            .with(Clock(7)),
    )
    .finish()??;
    assert_eq!(changes.try_recv()?, ("offer", state(&app, AR)));
    let active = app
        .watch(|c| c.leases > 0)
        .on(Entered, |_| panic!("late entry"))?;
    let baseline = active.initial()?;
    assert_eq!(baseline, [state(&app, AR)]);
    let path = baseline[0].path.as_ref().unwrap();
    assert_eq!(&path[..path.len() - 1], accounting.path);
    connection.pause_intake();
    app.refresh_capabilities();
    assert_eq!(changes.try_recv()?, ("withdraw", baseline[0].clone()));
    let paused = active.current()?;
    assert_eq!(paused[0].readiness, Readiness::Unavailable);
    assert_eq!(paused[0].id, baseline[0].id);
    assert_eq!(paused[0].origin, baseline[0].origin);
    assert_eq!(app.modules().len(), modules.len());
    drop(connection);
    assert!(active.current()?.is_empty());
    assert!(changes.try_recv().is_err());
    assert!(app.listener_errors().is_empty());
    Task::new(app.shutdown()).finish();
    assert!(!active.is_active());
    assert_eq!(rx.try_recv()?, 42);
    Ok(())
}

#[cfg(feature = "watch")]
#[test]
fn a_reader_can_watch_the_inbox_for_one_operation() -> Result<(), Box<dyn Error>> {
    const AR: &str = "accounting/receivables";
    let mut app = inbox::select(
        App::builder()
            .context(Clock(42))
            .context(Journal::default())
            .with_named("accounting", inbox::feeds()?)?,
        AR,
    )
    .build()?;
    app.start()?;
    let (send, changes) = mpsc::channel();
    let report = |action: &'static str| {
        let send = send.clone();
        move |row: &Capability| {
            assert_eq!(Scope::get::<Reader>().unwrap().0, "observer");
            assert_eq!(Scope::get::<Clock>().unwrap().0, 99);
            send.send((action, row.clone())).unwrap();
        }
    };
    let operation = async {
        let ready = Capability::watch(|c| c.leases > 0).watch(|c| c.available());
        ready.when(report("offer")).otherwise(report("withdraw"));
        let connection = app
            .scope(request(&app, "reader", 7))
            .with(Reader("reader"))
            .with(Clock(7))
            .await??;
        let offered = state(&app, AR);
        assert_eq!(changes.try_recv()?, ("offer", offered.clone()));
        connection.pause_intake();
        app.refresh_capabilities();
        assert_eq!(state(&app, AR).readiness, Readiness::Unavailable);
        assert_eq!(changes.try_recv()?, ("withdraw", offered));
        Ok::<_, Box<dyn Error>>(())
    };
    Task::new(
        app.scope(operation)
            .with(Reader("observer"))
            .with(Clock(99)),
    )
    .finish()??;

    let reopened = Task::new(inbox::listen(&app)).finish()?;
    assert_eq!(state(&app, AR).readiness, Readiness::Ready);
    assert!(changes.try_recv().is_err());
    drop(reopened);
    Task::new(app.shutdown()).finish();
    assert_eq!(state(&app, AR).phase, Some(Phase::Closed));
    Ok(())
}

#[cfg(feature = "watch")]
#[test]
fn the_host_can_time_a_private_feed_outage_on_its_own_clock() -> Result<(), Box<dyn Error>> {
    use kor::WatchClock;
    use std::time::Duration;

    let (tx, ended) = mpsc::channel();
    let time = WatchClock::new();
    let mut app = inbox::select(
        App::builder()
            .context(Clock(42))
            .context(Journal::default())
            .with_named("erp", erp(tx)?)?
            .with_named("support", inbox::desk())?,
        "erp/accounting/receivables",
    )
    .build()?;
    app.start()?;
    let intake = Task::new(inbox::listen(&app)).finish()?;
    // Predict which consumer will page us without importing the private feed type.
    let facts = app.explain();
    let feed = "erp/accounting/receivables";
    assert_eq!(facts.why(feed)?.resource.unwrap().leases, 1);
    let impact = facts.without(feed)?;
    let blocked: Vec<_> = impact.iter().filter(|row| row.blocked).collect();
    assert_eq!(blocked.len(), 1);
    let predicted = &blocked[0].input.consumer_path;
    assert_eq!(
        Some(predicted),
        facts.why("support")?.provider.path.as_ref()
    );
    let (send, pages) = mpsc::channel();
    let grace = Duration::from_secs(10);
    let stalled = inbox::outages(&app).for_at_least(grace);
    let operation = async {
        stalled.when(move |edge| {
            assert_eq!(Scope::get::<Reader>().unwrap().0, "support");
            send.send(edge.consumer_path.clone()).unwrap();
        });
        intake.pause_intake();
        app.refresh_capabilities();
        time.advance_to(grace)?;
        assert_eq!(&pages.try_recv()?, predicted);
        Ok::<_, Box<dyn Error>>(())
    };
    Task::new(
        app.scope(operation)
            .with(Reader("support"))
            .with(time.clone()),
    )
    .finish()??;
    drop(intake);
    Task::new(app.shutdown()).finish();
    assert_eq!(ended.try_recv()?, 42);
    Ok(())
}
