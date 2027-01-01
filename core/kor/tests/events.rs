#![cfg(feature = "watch")]
#![forbid(unsafe_code)]

use std::sync::mpsc::channel;
use std::sync::{Arc, Barrier, Mutex};
use std::task::{Context, Poll, Waker};
use std::thread;

use kor::watch::Subscription;
use kor::{Access, App, Events, Module, Scope, WatchError};
use linqr::Queryable;

#[derive(Queryable)]
struct Reading {
    site: i32,
    value: i32,
}

fn reading(value: i32) -> Reading {
    Reading { site: 1, value }
}

#[test]
fn an_expired_diagnostic_grant_cannot_abort_startup_or_the_observed_operation()
-> Result<(), Box<dyn std::error::Error>> {
    let events = kor::watch::Diagnostics::<Reading>::default();
    let grant = Access::new();
    let interest = events.watch(|_| true).allowed_by(&grant);
    let mut app = App::builder()
        .react(|| interest.when(|_| panic!("expired")))
        .build()?;
    grant.revoke();
    app.start()?;
    assert_eq!(
        app.run(|| {
            interest.when(|_| panic!("expired"));
            events.publish(reading(1));
            77
        })?,
        77
    );
    assert!(matches!(
        interest.subscribe(|_| {}),
        Err(WatchError::Revoked)
    ));
    assert_eq!(events.missed(), 0);
    Ok(())
}

#[test]
fn diagnostics_decline_reentry_and_pressure_without_blocking_other_publishers()
-> Result<(), Box<dyn std::error::Error>> {
    use kor::watch::Diagnostics;
    let events = Arc::new(Diagnostics::<Reading>::default());
    let nested = Arc::downgrade(&events);
    let (seen, received) = channel();
    let pause = Arc::new(Barrier::new(2));
    let worker = pause.clone();
    let _slow = events.watch(|r| r.value == 1).subscribe(move |_| {
        nested.upgrade().unwrap().publish(reading(2));
        worker.wait();
        worker.wait();
    })?;
    let _all = events
        .watch(|_| true)
        .subscribe(move |r| seen.send(r.value).unwrap())?;
    thread::scope(|scope| {
        scope.spawn(|| events.publish(reading(1)));
        pause.wait();
        events.publish(reading(3));
        pause.wait();
    });
    events.publish(reading(4));
    assert_eq!(events.missed(), 2);
    assert_eq!(received.try_iter().collect::<Vec<_>>(), [1, 4]);
    Ok(())
}

#[test]
fn diagnostics_are_owned_but_do_not_interrupt_their_scope() -> Result<(), Box<dyn std::error::Error>>
{
    use kor::watch::Diagnostics;
    let events = Diagnostics::<Reading>::default();
    let (seen, received) = channel();
    let grant = Access::new();
    let app = App::builder().build()?;
    assert_eq!(
        app.run(|| {
            let readings = events.watch(|_| true);
            let seen = seen.clone();
            readings
                .watch(|r| r.value > 0)
                .when(|_| panic!("broken sink"));
            readings
                .allowed_by(&grant)
                .when(move |r| seen.send(r.value).unwrap());
            events.publish(reading(1));
            events.publish(reading(1));
            grant.revoke();
            events.publish(reading(2));
            77
        })?,
        77
    );
    assert_eq!(events.missed(), 1);
    assert_eq!(received.try_iter().collect::<Vec<_>>(), [1, 1]);
    Ok(())
}

#[test]
fn two_identical_occurrences_survive_in_each_matching_branch() -> Result<(), WatchError> {
    let sensor = Events::<Reading>::new();
    let local = sensor.matching(Reading::rule(|r| r.site == 1));
    let high = local.watch(|r| r.value > 40);
    assert!(high.rule().matches(&reading(44)).unwrap());
    assert_eq!(sensor.publish(reading(44))?, 0);
    let (all, local_values) = channel();
    let (alerts, high_values) = channel();
    let parent = local.subscribe(move |r| all.send(r.value).unwrap())?;
    let child = high.subscribe(move |r| alerts.send(r.value).unwrap())?;
    assert_eq!(sensor.publish(Reading { site: 2, value: 80 })?, 0);
    assert_eq!(sensor.publish(reading(20))?, 1);
    assert_eq!(sensor.publish(reading(44))?, 2);
    assert_eq!(sensor.publish(reading(44))?, 2);
    drop(child);
    assert_eq!(sensor.publish(reading(46))?, 1);
    assert_eq!(
        local_values.try_iter().collect::<Vec<_>>(),
        [20, 44, 44, 46]
    );
    assert_eq!(high_values.try_iter().collect::<Vec<_>>(), [44, 44]);
    parent.stop();
    assert_eq!(sensor.publish(reading(55))?, 0);
    Ok(())
}

#[test]
fn a_full_queue_refuses_before_accepting_and_never_drops_an_accepted_event()
-> Result<(), WatchError> {
    let sensor = Events::<Reading>::bounded(2);
    let pause = Arc::new(Barrier::new(2));
    let (send, received) = channel();
    let _listener = sensor.watch(|_| true).subscribe({
        let pause = pause.clone();
        move |r| {
            if r.value == 1 {
                pause.wait();
                pause.wait();
            }
            send.send(r.value).unwrap();
        }
    })?;
    let publisher = sensor.clone();
    let first = thread::spawn(move || publisher.publish(reading(1)));
    pause.wait();
    assert_eq!(sensor.publish(reading(2))?, 1);
    assert_eq!(sensor.publish(reading(3))?, 1);
    assert_eq!(sensor.publish(reading(4)), Err(WatchError::Full));
    pause.wait();
    assert_eq!(first.join().unwrap()?, 1);
    assert_eq!(sensor.publish(reading(4))?, 1);
    assert_eq!(received.try_iter().collect::<Vec<_>>(), [1, 2, 3, 4]);
    Ok(())
}

#[test]
fn detach_stops_admission_while_the_active_callback_retires() -> Result<(), WatchError> {
    let sensor = Events::<Reading>::new();
    let pause = Arc::new(Barrier::new(2));
    let active = sensor.watch(|_| true).subscribe({
        let pause = pause.clone();
        move |r| {
            assert_eq!(r.value, 1);
            pause.wait();
            pause.wait();
        }
    })?;
    let publisher = sensor.clone();
    let first = thread::spawn(move || publisher.publish(reading(1)));
    pause.wait();
    active.stop();
    let mut finished = std::pin::pin!(active.finished());
    let mut cx = Context::from_waker(Waker::noop());
    assert!(finished.as_mut().poll(&mut cx).is_pending());
    let (send, received) = channel();
    let second = sensor
        .watch(|_| true)
        .subscribe(move |r| send.send(r.value).unwrap())?;
    assert_eq!(sensor.publish(reading(2))?, 1);
    pause.wait();
    assert_eq!(first.join().unwrap()?, 1);
    assert_eq!(finished.as_mut().poll(&mut cx), Poll::Ready(Ok(())));
    assert_eq!(received.try_iter().collect::<Vec<_>>(), [2]);
    drop(second);
    assert_eq!(sensor.publish(reading(3))?, 0);
    Ok(())
}

#[test]
fn a_callback_can_publish_then_replace_itself_without_replaying_the_queued_event()
-> Result<(), WatchError> {
    let sensor = Events::<Reading>::bounded(1);
    let (send, received) = channel();
    let owner = Arc::new(Mutex::new(None::<Subscription>));
    let first = sensor.watch(|_| true).subscribe({
        let publisher = sensor.clone();
        let owner = owner.clone();
        move |r| {
            send.send(r.value).unwrap();
            assert_eq!(publisher.publish(reading(2)), Ok(1));
            drop(owner.lock().unwrap().take());
            let send = send.clone();
            let next = publisher
                .watch(|_| true)
                .subscribe(move |r| send.send(r.value).unwrap())
                .unwrap();
            *owner.lock().unwrap() = Some(next);
        }
    })?;
    *owner.lock().unwrap() = Some(first);
    sensor.publish(reading(1))?;
    sensor.publish(reading(3))?;
    assert_eq!(received.try_iter().collect::<Vec<_>>(), [1, 3]);
    drop(owner);
    assert_eq!(sensor.publish(reading(4))?, 0);
    Ok(())
}

#[test]
fn a_revoked_grant_stops_pending_delivery_without_affecting_other_listeners()
-> Result<(), WatchError> {
    let sensor = Events::<Reading>::new();
    let grant = Access::new();
    let other = Access::new();
    let restricted = sensor
        .watch(|_| true)
        .allowed_by(&grant)
        .watch(|r| r.site == 1)
        .allowed_by(&other);
    let (send, received) = channel();
    let _first = sensor.watch(|_| true).subscribe({
        let grant = grant.clone();
        move |r| {
            grant.revoke();
            send.send(r.value).unwrap();
        }
    })?;
    let listener = restricted.subscribe(|_| panic!("revoked callback ran"))?;
    sensor.publish(reading(12))?;
    assert_eq!(listener.error(), Some(WatchError::Revoked));
    assert!(matches!(
        restricted.subscribe(|_| {}),
        Err(WatchError::Revoked)
    ));
    assert_eq!(sensor.publish(reading(42))?, 1);
    assert_eq!(received.try_iter().collect::<Vec<_>>(), [12, 42]);
    Ok(())
}

#[test]
fn delivery_sees_listener_scope_even_when_the_publisher_uses_another_host()
-> Result<(), Box<dyn std::error::Error>> {
    struct Region(i32);
    let sensor = Events::<Reading>::new();
    let observer = App::builder().context(Region(1)).build()?;
    let publisher = App::builder().context(Region(2)).build()?;
    let _unscoped = sensor
        .watch(|_| true)
        .subscribe(|_| assert!(Scope::current().is_err()))?;
    let scoped = observer.run(|| {
        sensor.watch(|_| true).subscribe(|_| {
            assert_eq!(Scope::get::<Region>().unwrap().0, 1);
        })
    })??;
    let publish = || {
        let count = sensor.publish(reading(40))?;
        assert_eq!(Scope::get::<Region>().unwrap().0, 2);
        Ok::<_, WatchError>(count)
    };
    assert_eq!(publisher.run(publish)??, 2);
    drop(observer);
    assert_eq!(scoped.error(), Some(WatchError::Closed));
    assert_eq!(publisher.run(publish)??, 1);
    Ok(())
}

#[test]
fn a_handler_panic_preserves_other_accepted_deliveries_and_future_admission()
-> Result<(), WatchError> {
    let sensor = Events::<Reading>::new();
    let (send, received) = channel();
    let broken = sensor
        .watch(|r| r.value == 1)
        .subscribe(|_| panic!("broken display"))?;
    let normal = sensor
        .watch(|_| true)
        .subscribe(move |r| send.send(r.value).unwrap())?;
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sensor.publish(reading(1))))
            .is_err()
    );
    assert!(matches!(broken.error(), Some(WatchError::Source(_))));
    sensor.publish(reading(2))?;
    assert_eq!(received.try_iter().collect::<Vec<_>>(), [1, 2]);
    drop(sensor);
    assert_eq!(normal.error(), Some(WatchError::Closed));
    Ok(())
}

#[test]
fn a_fallible_rule_cannot_deliver_a_partial_prefix() -> Result<(), WatchError> {
    let sensor = Events::<Reading>::new();
    let (send, received) = channel();
    let _first = sensor
        .watch(|_| true)
        .subscribe(move |r| send.send(r.value).unwrap())?;
    let _last = sensor.watch(|r| r.site / r.value > 0).subscribe(|_| {})?;
    assert!(matches!(
        sensor.publish(reading(0)),
        Err(WatchError::Eval(_))
    ));
    assert_eq!(sensor.publish(reading(1))?, 2);
    assert_eq!(received.try_iter().collect::<Vec<_>>(), [1]);
    Ok(())
}

#[test]
fn scoped_and_explicit_delivery_share_a_rule_but_end_independently()
-> Result<(), Box<dyn std::error::Error>> {
    let sensor = Events::<Reading>::new();
    let high = sensor.watch(|r| r.value > 40);
    let (send, received) = channel();
    let (other, explicit) = channel();
    let mut app = App::builder()
        .react(|| {
            high.when(move |r| send.send(r.value).unwrap());
        })
        .build()?;
    assert_eq!(sensor.publish(reading(44))?, 0);
    let listener = high.subscribe(move |r| other.send(r.value).unwrap())?;
    assert_eq!(sensor.publish(reading(45))?, 1);
    app.start()?;
    assert_eq!(sensor.publish(reading(20))?, 0);
    assert_eq!(sensor.publish(reading(46))?, 2);
    assert_eq!(sensor.publish(reading(46))?, 2);
    drop(app);
    assert_eq!(sensor.publish(reading(47))?, 1);
    assert_eq!(received.try_iter().collect::<Vec<_>>(), [46, 46]);
    assert_eq!(explicit.try_iter().collect::<Vec<_>>(), [45, 46, 46, 47]);
    drop(listener);
    assert_eq!(sensor.publish(reading(48))?, 0);
    Ok(())
}

#[test]
fn nested_modules_own_listeners_for_exactly_one_host_lifetime()
-> Result<(), Box<dyn std::error::Error>> {
    struct Region(i32);
    let (send, received) = channel();
    let site = |events: Events<Reading>, region| {
        let send = send.clone();
        let report = Module::new().context(Region(region)).react(move || {
            events.watch(|r| r.value > 40).when(move |r| {
                send.send((Scope::get::<Region>().unwrap().0, r.value))
                    .unwrap();
            });
        });
        Module::new().with(report)
    };
    let east = Events::new();
    let west = Events::new();
    let mut first = App::builder().with(site(east.clone(), 1)).build()?;
    let mut second = App::builder().with(site(west.clone(), 2)).build()?;
    assert_eq!(east.publish(reading(80))?, 0);
    first.start()?;
    first.start()?;
    second.start()?;
    assert_eq!(east.publish(reading(45))?, 1);
    assert_eq!(west.publish(reading(20))?, 0);
    assert!(
        std::pin::pin!(first.shutdown())
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_ready()
    );
    assert_eq!(east.publish(reading(50))?, 0);
    assert_eq!(west.publish(reading(55))?, 1);
    assert_eq!(received.try_iter().collect::<Vec<_>>(), [(1, 45), (2, 55)]);
    drop(second);
    assert_eq!(west.publish(reading(60))?, 0);
    Ok(())
}

#[test]
fn a_failed_registration_detaches_earlier_listeners_on_the_same_start_attempt()
-> Result<(), Box<dyn std::error::Error>> {
    let sensor = Events::<Reading>::new();
    let revoked = Access::new();
    revoked.revoke();
    let first = sensor.watch(|_| true);
    let refused = first.allowed_by(&revoked);
    let mut app = App::builder()
        .react(|| {
            first.when(|_| panic!("orphan listener"));
            refused.when(|_| panic!("refused listener"));
        })
        .build()?;
    assert!(app.start().is_err());
    assert_eq!(sensor.publish(reading(99))?, 0);
    Ok(())
}
