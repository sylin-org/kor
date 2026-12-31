#![forbid(unsafe_code)]
#![cfg(feature = "watch")]

use kor::explain::RequirementInfo;
use kor::watch::Change::Entered;
use kor::{App, Lifecycle, Readiness, Status, WatchClock, managed, provide};
use std::net::{Ipv4Addr, TcpListener};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering::SeqCst},
    mpsc,
};
use std::time::Duration;

type Test = Result<(), Box<dyn std::error::Error>>;
const SECOND: Duration = Duration::from_secs(1);

struct Route {
    listening: Mutex<Option<TcpListener>>,
    reads: AtomicUsize,
}
impl Route {
    fn open() -> std::io::Result<Self> {
        Ok(Self {
            listening: Mutex::new(Some(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?)),
            reads: AtomicUsize::new(0),
        })
    }
    fn stop(&self) {
        self.listening.lock().unwrap().take();
    }
    fn start(&self) -> std::io::Result<()> {
        *self.listening.lock().unwrap() = Some(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?);
        Ok(())
    }
}
impl Lifecycle for Route {
    fn status(&self) -> Status {
        self.reads.fetch_add(1, SeqCst);
        let readiness = if self.listening.lock().unwrap().is_some() {
            Readiness::Ready
        } else {
            Readiness::Unavailable
        };
        Status {
            readiness,
            ..Status::default()
        }
    }
}

struct Delivery;
struct Digest;
struct Preview;
struct Absent;
struct Standby;

#[test]
fn only_selected_routes_count_and_a_replacement_is_one_answer() -> Test {
    let clock = WatchClock::new();
    let app = App::builder()
        .context(clock.clone())
        .with_named("east", managed(Route::open()?))?
        .with_named("west", managed(Route::open()?))?
        .with(provide(|_: Vec<&Route>| Delivery))
        .with(provide(|_: Option<&Route>| Digest))
        .with(provide(|_: Option<&Absent>| Preview))
        .with(provide(|_: &Route| Standby))
        .with(42u32)
        .select::<Route>("east")
        .require::<Delivery>()
        .require::<Digest>()
        .require::<Preview>()
        .build()?;
    let delivery = app.of::<Delivery>().requirements().remove(0);
    let digest = app.of::<Digest>().requirements().remove(0);
    assert!(app.edges().contains(&delivery));
    assert_eq!(delivery.providers.len(), 2);
    assert_eq!(digest.providers.len(), 1);
    assert_eq!(digest.candidates.len(), 2);
    assert!(digest.optional);
    let both = app.of::<Route>().all_unavailable();
    let critical = both.watch(|edge| !edge.optional);
    let ready = app.of::<Route>().any_available();
    let east = app
        .run(|routes: Vec<&Route>| (routes[0].reads.load(SeqCst), routes[1].reads.load(SeqCst)))?;
    assert_eq!(east, (0, 0));
    let changes = Arc::new(AtomicUsize::new(0));
    let individual = app.watch(|c| c.unavailable()).on(Entered, {
        let changes = changes.clone();
        move |_| {
            changes.fetch_add(1, SeqCst);
        }
    })?;
    let (send, events) = mpsc::channel();
    let report = |action| {
        let send = send.clone();
        move |row: &RequirementInfo| send.send((action, row.clone())).unwrap()
    };
    let outages = both.on(Entered, report("lost"))?;
    let available = ready.on(Entered, report("ready"))?;
    let absent = app
        .of::<Absent>()
        .all_unavailable()
        .on(Entered, |_| panic!("no provider"))?;
    assert!(absent.initial()?.is_empty());
    assert!(outages.initial()?.is_empty());
    assert_eq!(available.initial()?.len(), 2);
    app.run(|routes: Vec<&Route>| -> Test {
        let (east, west) = (routes[0], routes[1]);
        critical
            .for_at_least(10 * SECOND)
            .when(report("page"))
            .otherwise(report("clear"));
        east.stop();
        app.refresh_capabilities();
        assert_eq!(events.try_recv()?, ("lost", digest.clone()));
        assert!(events.try_recv().is_err());
        assert_eq!(individual.current()?.len(), 1);
        assert_eq!(available.current()?, std::slice::from_ref(&delivery));
        // Make a single complete substitution. Neither side of the collective answer changes.
        east.start()?;
        west.stop();
        app.refresh_capabilities();
        assert_eq!(events.try_recv()?, ("ready", digest.clone()));
        assert!(events.try_recv().is_err());
        east.stop();
        app.refresh_capabilities();
        assert_eq!(individual.current()?.len(), 2);
        assert_eq!(changes.load(SeqCst), 3);
        assert_eq!(events.try_iter().count(), 2);
        assert!(outages.current()?.contains(&delivery));
        assert_eq!(app.run(|value: &u32| *value)?, 42);
        let reads = east.reads.load(SeqCst);
        clock.advance_to(9 * SECOND)?;
        assert!(events.try_recv().is_err());
        clock.advance_to(10 * SECOND)?;
        assert_eq!(events.try_recv()?, ("page", delivery.clone()));
        clock.advance_to(20 * SECOND)?;
        assert!(events.try_recv().is_err());
        assert_eq!(east.reads.load(SeqCst), reads);
        west.start()?;
        app.refresh_capabilities();
        assert_eq!(events.try_recv()?, ("ready", delivery.clone()));
        assert_eq!(events.try_recv()?, ("clear", delivery.clone()));
        assert_eq!(outages.current()?, std::slice::from_ref(&digest));
        Ok(())
    })??;
    Ok(())
}

#[test]
fn unknown_is_neither_an_outage_nor_ready() -> Test {
    let app = App::builder()
        .with(managed(Route::open()?))
        .with(Route::open()?)
        .with(provide(|_: Vec<&Route>| Delivery))
        .require::<Delivery>()
        .build()?;
    let down = app.of::<Route>().all_unavailable().on(Entered, |_| {})?;
    let ready = app.of::<Route>().any_available().on(Entered, |_| {})?;
    assert_eq!(ready.initial()?.len(), 1);
    app.run(|routes: Vec<&Route>| {
        routes[0].stop();
    })?;
    app.refresh_capabilities();
    assert!(down.current()?.is_empty());
    assert!(ready.current()?.is_empty());
    Ok(())
}
