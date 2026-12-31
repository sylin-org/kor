#![forbid(unsafe_code)]
#![cfg(feature = "watch")]

mod support;

use kor::watch::Change::{Entered, Exited, Modified};
use kor::watch::Listener;
use kor::{Access, App, Module, Scope, Source, WatchError};
use std::net::{Ipv4Addr, TcpListener};
use std::pin::pin;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, mpsc};
use std::task::{Context, Poll, Waker};
use std::thread;
use std::time::Duration;

#[derive(linqr::Queryable, Clone, Debug, PartialEq)]
struct Item {
    id: i32,
    count: i32,
}
fn row(count: i32) -> Item {
    Item { id: 1, count }
}
type Test = Result<(), Box<dyn std::error::Error>>;
const WAIT: Duration = Duration::from_secs(10);

#[test]
fn owner_and_consumer_keep_their_scopes_and_either_can_end_the_observation() -> Test {
    struct Region(u8);
    let owner = App::builder().context(Region(1)).build()?;
    let reads = Arc::new(AtomicUsize::new(0));
    let source = owner.run(|| {
        Source::new(|r: &Item| r.id, {
            let reads = reads.clone();
            move || {
                assert_eq!(Scope::get::<Region>().unwrap().0, 1);
                Ok(vec![row(reads.fetch_add(1, SeqCst) as i32)])
            }
        })
    })?;
    let query = source.watch(|r| r.count > 0);
    let (send, changes) = mpsc::channel();
    let listen = Listener::new(move || {
        let send = send.clone();
        query.on(Entered, move |r| {
            send.send((Scope::get::<Region>().unwrap().0, r.count))
                .unwrap()
        })
    });
    let mut consumer = App::builder()
        .with(Module::new().context(Region(2)).with(listen))
        .build()?;
    assert_eq!(reads.load(SeqCst), 0);
    consumer.start()?;
    source.refresh()?;
    assert_eq!(changes.try_recv()?, (2, 1));
    drop(owner);
    assert_eq!(consumer.listener_errors(), [WatchError::Closed]);
    assert!(matches!(
        source.watch(|_| true).on(Modified, |_| {}),
        Err(WatchError::Closed)
    ));
    assert_eq!(reads.load(SeqCst), 2);
    Ok(())
}

#[test]
fn panicking_listener_does_not_interrupt_healthy_refreshes() -> Test {
    let reads = AtomicUsize::new(0);
    let source = Source::new(
        |r: &Item| r.id,
        move || Ok(vec![row(reads.fetch_add(1, SeqCst) as i32)]),
    );
    let all = source.watch(|_| true);
    let broken = all.on(Modified, {
        let source = source.clone();
        move |_| {
            source.refresh().unwrap();
            panic!("handler interrupted")
        }
    })?;
    let (tx, changes) = mpsc::channel();
    let peer = all.on(Modified, move |r| tx.send(r.count).unwrap())?;
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| source.refresh())).is_err());
    assert!(!broken.is_active());
    source.refresh()?;
    assert_eq!(changes.try_iter().collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(peer.current()?, [row(3)]);
    Ok(())
}

#[test]
fn consecutive_commits_arriving_during_baseline_projection_stay_distinct() -> Test {
    let source = Source::ordered(|r: &Item| r.id, 0, vec![row(0)]);
    let (start, started) = mpsc::channel();
    let (release, gate) = mpsc::channel();
    let gate = Mutex::new(gate);
    let query = source.watch(|_| true).select(move |r| {
        if r.count == 0 {
            start.send(()).unwrap();
            gate.lock().unwrap().recv_timeout(WAIT).unwrap();
        }
        r.count
    });
    let (tx, changes) = mpsc::channel();
    thread::scope(|threads| -> Test {
        let attaching = threads.spawn(|| query.on(Modified, move |value| tx.send(*value).unwrap()));
        started.recv_timeout(WAIT)?;
        for i in 1..=3 {
            source.commit(i, vec![row(i as i32)])?;
        }
        release.send(())?;
        let live = attaching.join().unwrap()?;
        assert_eq!(live.initial()?, [0]);
        assert_eq!(live.current()?, [3]);
        assert_eq!(changes.try_iter().collect::<Vec<_>>(), [1, 2, 3]);
        Ok(())
    })
}

#[test]
fn cancelling_finished_releases_the_executor_on_an_idle_source() -> Test {
    struct Task;
    impl std::task::Wake for Task {
        fn wake(self: Arc<Self>) {
            panic!("a cancelled wait must not be woken")
        }
    }
    let source = Source::ordered(|r: &Item| r.id, 0, vec![]);
    let listener = source.watch(|_| true).on(Entered, |_| {})?;
    let task = Arc::new(Task);
    {
        let waker = Waker::from(task.clone());
        let mut waiting = pin!(listener.finished());
        assert!(
            waiting
                .as_mut()
                .poll(&mut Context::from_waker(&waker))
                .is_pending()
        );
    }
    assert_eq!(Arc::strong_count(&task), 1);
    assert!(listener.is_active());
    listener.stop();
    Ok(())
}

#[test]
fn subscribe_before_read_coalesces_invalidations_and_releases_the_socket() -> Test {
    let reads = Arc::new(AtomicUsize::new(0));
    let value = Arc::new(AtomicUsize::new(0));
    let (connected, rx) = mpsc::channel();
    let (sampled, sampling) = mpsc::channel();
    let (resume, gate) = mpsc::channel();
    let gate = Arc::new(Mutex::new(gate));
    let source = Source::connect(|r: &Item| r.id, {
        let reads = reads.clone();
        let value = value.clone();
        move |signal| {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                .map_err(|e| WatchError::Source(e.to_string()))?;
            connected
                .send((signal, listener.local_addr().unwrap()))
                .unwrap();
            let (reads, value, gate, sampled) =
                (reads.clone(), value.clone(), gate.clone(), sampled.clone());
            Ok(move || {
                let _keep_open = &listener;
                let before = value.load(SeqCst);
                if reads.fetch_add(1, SeqCst) == 0 {
                    sampled.send(()).unwrap();
                    gate.lock().unwrap().recv_timeout(WAIT).unwrap();
                }
                Ok(vec![row(before as i32)])
            })
        }
    });
    let active = source.watch(|r| r.count > 0);
    active.watch(|r| r.count > 100).rule().validate()?;
    source.refresh()?;
    assert!(rx.try_recv().is_err());
    assert_eq!(reads.load(SeqCst), 0);

    let (send, alerts) = mpsc::channel();
    thread::scope(|threads| -> Test {
        let first = threads.spawn(|| active.on(Entered, move |v| send.send(v.count).unwrap()));
        let (signal, address) = rx.recv_timeout(WAIT)?;
        sampling.recv_timeout(WAIT)?;
        assert!(TcpListener::bind(address).is_err());
        let second = threads.spawn(|| active.on(Modified, |_| {}));
        for n in 1..=3 {
            value.store(n, SeqCst);
            signal.refresh()?;
        }
        resume.send(())?;
        let first = first.join().unwrap()?;
        let second = second.join().unwrap()?;
        assert!(first.initial()?.is_empty());
        assert_eq!(first.current()?, [row(3)]);
        assert_eq!(second.current()?, [row(3)]);
        assert_eq!(alerts.try_iter().collect::<Vec<_>>(), [3]);
        assert_eq!(reads.load(SeqCst), 2);
        assert!(rx.try_recv().is_err());
        drop(first);
        assert!(TcpListener::bind(address).is_err());
        drop(second);
        drop(support::rebind(address)?);
        let again = active.on(Entered, |_| panic!("late registration"))?;
        let _new = rx.recv_timeout(WAIT)?;
        assert_eq!(signal.refresh(), Err(WatchError::Closed));
        assert_eq!(again.initial()?, [row(3)]);
        assert_eq!(reads.load(SeqCst), 3);
        Ok(())
    })
}

#[test]
fn a_change_already_read_is_baseline_even_with_a_buffered_signal() -> Test {
    let reads = Arc::new(AtomicUsize::new(0));
    let source = Source::connect(|r: &Item| r.id, {
        let reads = reads.clone();
        move |signal| {
            signal.refresh()?;
            let reads = reads.clone();
            Ok(move || {
                reads.fetch_add(1, SeqCst);
                Ok(vec![row(2)])
            })
        }
    });
    let active = source
        .watch(|r| r.count > 0)
        .on(Entered, |_| panic!("not an entry"))?;
    assert_eq!(active.initial()?, [row(2)]);
    assert_eq!(reads.load(SeqCst), 2);
    Ok(())
}

#[test]
fn incomplete_refresh_stops_without_exits_and_reconnects_cleanly() -> Test {
    let calls = Arc::new(AtomicUsize::new(0));
    let source = Source::new(|r: &Item| r.id, {
        let calls = calls.clone();
        move || match calls.fetch_add(1, SeqCst) {
            0 => Ok(vec![row(6)]),
            1 | 2 => Err(WatchError::Incomplete),
            _ => Ok(vec![]),
        }
    });
    let all = source.watch(|_| true);
    let first = all.on(Exited, |_| panic!("partial snapshot invented an exit"))?;
    assert_eq!(source.refresh(), Err(WatchError::Incomplete));
    assert_eq!(first.current(), Err(WatchError::Incomplete));
    assert!(matches!(
        all.on(Entered, |_| {}),
        Err(WatchError::Incomplete)
    ));
    source.refresh()?;
    assert_eq!(calls.load(SeqCst), 3);
    assert!(all.on(Entered, |_| {})?.current()?.is_empty());
    Ok(())
}

#[test]
fn revocation_during_read_denies_the_old_view_without_affecting_peers() -> Test {
    let calls = Arc::new(AtomicUsize::new(0));
    let (pending, pause) = mpsc::channel();
    let (resume, gate) = mpsc::channel();
    let gate = Mutex::new(gate);
    let source = Source::new(
        |r: &Item| r.id,
        move || {
            let count = calls.fetch_add(1, SeqCst);
            if count == 1 {
                pending.send(()).unwrap();
                gate.lock().unwrap().recv_timeout(WAIT).unwrap();
            }
            Ok(vec![row(1 + count as i32)])
        },
    );
    let all = source.watch(|_| true);
    let grant = Access::new();
    let restricted = all
        .allowed_by(&grant)
        .on(Modified, |_| panic!("old view leaked"))?;
    let (tx, changes) = mpsc::channel();
    let peer = all.on(Modified, move |r| tx.send(r.count).unwrap())?;
    thread::scope(|threads| -> Test {
        let refresh = threads.spawn(|| source.refresh());
        pause.recv_timeout(WAIT)?;
        grant.revoke();
        assert_eq!(restricted.current(), Err(WatchError::Revoked));
        assert_eq!(restricted.initial(), Err(WatchError::Revoked));
        resume.send(())?;
        refresh.join().unwrap()?;
        Ok(())
    })?;
    assert_eq!(changes.try_recv()?, 2);
    let narrower = Access::new();
    let limited = all
        .watch(|r| r.count >= 3)
        .allowed_by(&narrower)
        .on(Exited, |_| panic!("grant change invented an exit"))?;
    assert!(limited.initial()?.is_empty());
    source.refresh()?;
    assert_eq!(limited.current()?, peer.current()?);
    let mut stopped = pin!(limited.finished());
    let mut cx = Context::from_waker(Waker::noop());
    assert!(stopped.as_mut().poll(&mut cx).is_pending());
    narrower.revoke();
    assert_eq!(
        stopped.as_mut().poll(&mut cx),
        Poll::Ready(Err(WatchError::Revoked))
    );
    assert!(peer.is_active());
    Ok(())
}

#[test]
fn shutdown_drains_a_contributors_pending_health_read_before_cleanup() -> Test {
    struct Feed(mpsc::Sender<Scope>);
    impl kor::Lifecycle for Feed {
        fn installed(&self, scope: Scope) {
            self.0.send(scope).unwrap();
        }
    }
    let (send, scopes) = mpsc::channel();
    let mut app = App::builder().with(kor::managed(Feed(send))).build()?;
    let installation = scopes.recv_timeout(WAIT)?;
    let active = app
        .watch(|_| true)
        .on(Modified, |_| panic!("post-shutdown delivery"))?;
    let (start, started) = mpsc::channel();
    let (resume, gate) = mpsc::channel();
    thread::scope(|threads| -> Test {
        let scope = installation.clone();
        let read = threads.spawn(move || {
            scope.observed(|| {
                start.send(()).unwrap();
                gate.recv_timeout(WAIT).unwrap();
                kor::Status {
                    readiness: kor::Readiness::Ready,
                    ..Default::default()
                }
            })
        });
        started.recv_timeout(WAIT)?;
        let mut shutdown = pin!(app.shutdown());
        let mut cx = Context::from_waker(Waker::noop());
        assert!(shutdown.as_mut().poll(&mut cx).is_pending());
        assert!(!active.is_active());
        resume.send(())?;
        read.join().unwrap();
        assert!(shutdown.as_mut().poll(&mut cx).is_ready());
        installation.observed(|| panic!("read after end of ownership"));
        Ok(())
    })
}

#[test]
fn a_failed_connection_can_be_retried_without_reusing_its_signal() -> Test {
    let (send, signals) = mpsc::channel();
    let attempt = AtomicUsize::new(0);
    let source = Source::connect(
        |r: &Item| r.id,
        move |signal| {
            send.send(signal).unwrap();
            if attempt.fetch_add(1, SeqCst) == 0 {
                return Err(WatchError::Source("feed unavailable".into()));
            }
            Ok(|| Ok(vec![row(1)]))
        },
    );
    let query = source.watch(|_| true);
    assert!(matches!(
        query.on(Entered, |_| {}),
        Err(WatchError::Source(_))
    ));
    let live = query.on(Entered, |_| panic!("baseline generated an entry"))?;
    assert_eq!(signals.try_recv()?.refresh(), Err(WatchError::Closed));
    assert_eq!(live.revision()?, 0);
    signals.try_recv()?.refresh()?;
    assert_eq!(live.revision()?, 1);
    assert_eq!(live.initial()?, [row(1)]);
    Ok(())
}

#[test]
fn shutdown_refuses_new_callbacks_and_waits_for_an_admitted_one() -> Test {
    let mut app = App::builder().build()?;
    let source = Source::ordered(|r: &Item| r.id, 0, vec![]);
    let (start, started) = mpsc::channel();
    let (release, gate) = mpsc::channel();
    let gate = Arc::new(Mutex::new(gate));
    let listener = app.run(|| {
        source.watch(|_| true).on(Entered, {
            let gate = gate.clone();
            let start = start.clone();
            move |_| {
                start.send(()).unwrap();
                gate.lock().unwrap().recv_timeout(WAIT).unwrap();
            }
        })
    })??;
    thread::scope(|threads| -> Test {
        let delivery = threads.spawn(|| source.commit(1, vec![row(3)]));
        started.recv_timeout(WAIT)?;
        let mut shutdown = pin!(app.shutdown());
        let mut cx = Context::from_waker(Waker::noop());
        assert!(shutdown.as_mut().poll(&mut cx).is_pending());
        assert!(!listener.is_active());
        source.commit(2, vec![row(3), Item { id: 2, count: 7 }])?;
        release.send(())?;
        delivery.join().unwrap()?;
        assert!(shutdown.as_mut().poll(&mut cx).is_ready());
        assert!(started.try_recv().is_err());
        Ok(())
    })
}

#[test]
fn a_temporary_query_lives_for_the_observation_even_after_conversion() -> Test {
    use kor::watch::Subscription;
    let (notify, signals) = mpsc::channel();
    let (send, counts) = mpsc::channel();
    let observation = Source::connect(
        |r: &Item| r.id,
        move |signal| {
            notify.send(signal).unwrap();
            let reads = AtomicUsize::new(0);
            Ok(move || Ok(vec![row(reads.fetch_add(1, SeqCst) as i32)]))
        },
    )
    .watch(|_| true)
    .on(Modified, move |r| send.send(r.count).unwrap())?;
    let signal = signals.try_recv()?;
    assert_eq!(observation.initial()?, [row(0)]);
    signal.refresh()?;
    assert_eq!(counts.try_recv()?, 1);
    let owned = Subscription::from(observation);
    signal.refresh()?;
    assert_eq!(counts.try_recv()?, 2);
    drop(owned);
    assert_eq!(signal.refresh(), Err(WatchError::Closed));
    Ok(())
}

#[test]
fn periodic_ticks_never_extend_a_slow_initial_read() -> Test {
    let reads = Arc::new(AtomicUsize::new(0));
    let count = reads.clone();
    let live = Source::connect(
        |r: &Item| r.id,
        move |signal| {
            let count = count.clone();
            Ok(move || {
                let i = count.fetch_add(1, SeqCst);
                if i < 8 {
                    signal.sample()?;
                }
                Ok(vec![row(i as i32)])
            })
        },
    )
    .watch(|_| true)
    .on(Entered, |_| {})?;
    assert_eq!(live.current()?, [row(0)]);
    assert_eq!(reads.load(SeqCst), 1);
    Ok(())
}
