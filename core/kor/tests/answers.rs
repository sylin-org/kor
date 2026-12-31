#![forbid(unsafe_code)]
#![cfg(feature = "watch")]

use std::pin::pin;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, OnceLock, Weak, mpsc::channel};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use kor::watch::Change::{Entered, Exited, Modified};
use kor::watch::Observation;
use kor::{Access, Source, WatchError};

#[derive(linqr::Queryable, Clone, Debug, PartialEq)]
struct Job {
    id: u64,
    priority: i32,
}

fn job(id: u64, priority: i32) -> Job {
    Job { id, priority }
}

#[test]
fn refinement_is_idle_and_each_listener_starts_at_its_own_boundary() -> Result<(), WatchError> {
    let source = Source::ordered(|j: &Job| j.id, 0, vec![job(1, 1)]);
    let local = source.watch(|j| j.id < 4);
    let urgent = local.watch(|j| j.priority > 7);
    let reads = Arc::new(AtomicUsize::new(0));
    let count = reads.clone();
    let ids = urgent.select(move |j| {
        count.fetch_add(1, SeqCst);
        j.id
    });
    ids.rule().validate().unwrap();
    source.commit(1, vec![job(1, 8), job(9, 10)])?;
    assert_eq!(reads.load(SeqCst), 0);
    let (enter, entries) = channel();
    let child = ids.on(Entered, move |id| enter.send(*id).unwrap())?;
    assert_eq!(child.initial()?, [1]);
    assert!(reads.load(SeqCst) > 0);
    assert!(entries.try_recv().is_err());

    let (change, changes) = channel();
    let parent = local.on(Modified, move |j| change.send(j.priority).unwrap())?;
    source.commit(2, vec![job(1, 6)])?;
    assert!(child.current()?.is_empty());
    assert_eq!(changes.try_recv(), Ok(6));
    source.commit(3, vec![job(1, 8)])?;
    assert_eq!(entries.try_recv(), Ok(1));
    assert_eq!(changes.try_recv(), Ok(8));

    let (send, late_entries) = channel();
    let late = ids.on(Entered, move |id| send.send(*id).unwrap())?;
    assert_eq!(late.initial()?, [1]);
    assert_eq!(late.revision()?, 3);
    assert!(late_entries.try_recv().is_err());
    source.commit(4, vec![job(1, 8), job(2, 9)])?;
    assert_eq!(entries.try_recv(), Ok(2));
    assert_eq!(late_entries.try_recv(), Ok(2));
    late.stop();
    child.stop();
    let before = reads.load(SeqCst);
    source.commit(5, vec![job(1, 10)])?;
    assert_eq!(reads.load(SeqCst), before);
    assert_eq!(changes.try_recv(), Ok(10));
    assert_eq!(parent.current()?, [job(1, 10)]);
    Ok(())
}

#[test]
fn a_private_edit_changes_only_the_listener_whose_projection_includes_it() -> Result<(), WatchError>
{
    // Only the projected answer needs to be cloneable and comparable.
    #[derive(linqr::Queryable)]
    struct Assignment {
        priority: i32,
        detail: i32,
    }
    let assignment = |detail| Assignment {
        priority: 5,
        detail,
    };
    let source = Source::ordered(|_: &Assignment| 1, 0, vec![assignment(0)]);
    let high = source.watch(|j| j.priority > 3);
    let (send, public) = channel();
    let priorities = high
        .select(|j| j.priority)
        .on(Modified, move |p| send.send(*p).unwrap())?;
    let (send, private) = channel();
    let details = high
        .select(|j| j.detail)
        .on(Modified, move |d| send.send(*d).unwrap())?;
    source.commit(1, vec![assignment(9)])?;
    assert!(public.try_recv().is_err());
    assert_eq!(private.try_recv(), Ok(9));
    assert_eq!(priorities.revision()?, 1);
    assert_eq!(details.revision()?, 1);
    assert_eq!(priorities.current()?, [5]);
    assert_eq!(details.current()?, [9]);
    Ok(())
}

#[test]
fn capacity_bounds_the_final_answer_of_one_listener() -> Result<(), WatchError> {
    let source = Source::ordered(|j: &Job| j.id, 4, vec![job(1, 5)]);
    let ids = source.watch(|j| j.priority > 3).select(|j| j.id);
    let (enter, entries) = channel();
    let (exit, exits) = channel();
    let small = ids
        .limit(1)
        .on(Entered, move |id| enter.send(*id).unwrap())?;
    let large = ids.limit(2).on(Exited, move |id| exit.send(*id).unwrap())?;
    source.commit(5, vec![job(2, 6)])?;
    assert_eq!(small.current()?, [2]);
    assert_eq!(entries.try_recv(), Ok(2));
    assert_eq!(exits.try_recv(), Ok(1));

    source.commit(6, vec![job(3, 7), job(4, 8)])?;
    assert_eq!(small.error(), Some(WatchError::Capacity { limit: 1 }));
    assert!(!small.is_active());
    assert!(entries.try_recv().is_err());
    assert_eq!(exits.try_recv(), Ok(2));
    assert_eq!(large.current()?, [3, 4]);
    Ok(())
}

#[test]
fn a_gap_ends_continuity_and_the_next_listener_gets_an_authoritative_baseline()
-> Result<(), WatchError> {
    let source = Source::ordered(|j: &Job| j.id, 5, vec![job(1, 4)]);
    let high = source.watch(|j| j.priority > 3);
    let (send, exits) = channel();
    let first = high.on(Exited, move |j| send.send(j.id).unwrap())?;
    source.commit(6, vec![job(1, 4)])?;
    let gap = WatchError::Gap {
        expected: 7,
        observed: 8,
    };
    assert_eq!(source.commit(8, vec![job(2, 8)]), Err(gap.clone()));
    assert_eq!(first.error(), Some(gap));
    assert!(!first.is_active());
    assert!(exits.try_recv().is_err());

    let (send, entries) = channel();
    let next = high.on(Entered, move |j| send.send(j.id).unwrap())?;
    assert_eq!(next.initial()?, [job(2, 8)]);
    assert_eq!(next.revision()?, 8);
    assert!(entries.try_recv().is_err());
    source.commit(9, vec![job(3, 8)])?;
    assert_eq!(entries.try_recv(), Ok(3));
    Ok(())
}

#[test]
fn an_invalid_baseline_leaves_no_subscription_behind() -> Result<(), WatchError> {
    let source = Source::ordered(|j: &Job| j.id, 2, vec![job(1, 4), job(1, 5)]);
    let high = source.watch(|j| j.priority > 3);
    let (send, entries) = channel();
    assert!(matches!(
        high.on(Entered, move |j| send.send(j.id).unwrap()),
        Err(WatchError::Source(_))
    ));
    assert_eq!(
        entries.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Disconnected)
    );
    source.commit(3, vec![job(2, 8)])?;
    let next = high.on(Entered, |_| panic!("baseline entered"))?;
    assert_eq!(next.initial()?, [job(2, 8)]);
    Ok(())
}

#[test]
fn revocation_after_projection_stops_delivery_without_reporting_a_false_exit()
-> Result<(), WatchError> {
    let source = Source::ordered(|j: &Job| j.id, 1, vec![job(1, 4)]);
    let high = source.watch(|j| j.priority > 3);
    let access = Access::new();
    let before_delivery = access.clone();
    let limited = high.allowed_by(&access).select(move |j| {
        let projected = j.priority;
        if projected == 8 {
            before_delivery.revoke();
        }
        projected
    });
    let (send, listener) = channel();
    let active = high.on(Modified, move |j| send.send(j.priority).unwrap())?;
    let private = limited.on(Modified, |_| {
        panic!("revoked projection reached a listener")
    })?;
    let exited = limited.on(Exited, |_| panic!("revocation fabricated an exit"))?;
    assert_eq!(private.initial()?, [4]);
    source.commit(2, vec![job(1, 8)])?;
    assert_eq!(private.error(), Some(WatchError::Revoked));
    assert_eq!(exited.error(), Some(WatchError::Revoked));
    assert_eq!(private.initial(), Err(WatchError::Revoked));
    assert_eq!(private.current(), Err(WatchError::Revoked));
    assert_eq!(private.revision(), Err(WatchError::Revoked));
    assert_eq!(listener.try_recv(), Ok(8));
    source.commit(3, vec![job(1, 10)])?;
    assert_eq!(active.current()?, [job(1, 10)]);
    assert_eq!(listener.try_recv(), Ok(10));
    Ok(())
}

#[test]
fn detaching_inside_a_callback_allows_another_listener_to_join_before_it_returns()
-> Result<(), WatchError> {
    const BOUND: Duration = Duration::from_secs(10);
    let source = Source::ordered(|j: &Job| j.id, 0, vec![]);
    let high = source.watch(|j| j.priority > 3);
    let stop = Arc::new(OnceLock::<Weak<Observation<u64, Job>>>::new());
    let detach = stop.clone();
    let (begun, entered) = channel();
    let (release, finish) = channel();
    let finish = Mutex::new(finish);
    let listener = Arc::new(high.on(Entered, move |_| {
        detach.get().unwrap().upgrade().unwrap().stop();
        begun.send(()).unwrap();
        finish.lock().unwrap().recv_timeout(BOUND).unwrap();
    })?);
    assert!(stop.set(Arc::downgrade(&listener)).is_ok());

    std::thread::scope(|threads| {
        let writer = threads.spawn(|| source.commit(1, vec![job(1, 4), job(2, 5)]));
        entered.recv_timeout(BOUND).unwrap();
        assert!(!listener.is_active());
        let mut done = pin!(listener.finished());
        let mut cx = Context::from_waker(Waker::noop());
        assert!(done.as_mut().poll(&mut cx).is_pending());
        let (send, entries) = channel();
        let next = high.on(Entered, move |j| send.send(j.id).unwrap())?;
        release.send(()).unwrap();
        writer.join().unwrap()?;
        assert_eq!(done.as_mut().poll(&mut cx), Poll::Ready(Ok(())));
        assert_eq!(next.initial()?, [job(1, 4), job(2, 5)]);
        assert!(entries.try_recv().is_err());
        source.commit(2, vec![job(3, 6)])?;
        assert_eq!(entries.try_recv(), Ok(3));
        Ok(())
    })
}

#[test]
fn overflow_stops_the_slow_listener_while_its_peer_keeps_up() -> Result<(), WatchError> {
    const BOUND: Duration = Duration::from_secs(10);
    let source = Source::ordered(|j: &Job| j.id, 0, vec![job(1, 4)]);
    let high = source.watch(|j| j.priority > 3);
    let (begun, entered) = channel();
    let (release, finish) = channel();
    let finish = Mutex::new(finish);
    let slow = high.on(Modified, move |j| {
        assert_eq!(j.priority, 5);
        begun.send(()).unwrap();
        finish.lock().unwrap().recv_timeout(BOUND).unwrap();
    })?;
    let (send, received) = channel();
    let fast = high.on(Modified, move |j| send.send(j.priority).unwrap())?;
    std::thread::scope(|threads| {
        let first = threads.spawn(|| source.commit(1, vec![job(1, 5)]));
        entered.recv_timeout(BOUND).unwrap();
        // One admitted callback and 65 commits for its 64 pending slots.
        for revision in 2..=66 {
            source.commit(revision, vec![job(1, 4 + revision as i32)])?;
        }
        release.send(()).unwrap();
        first.join().unwrap()?;
        Ok::<_, WatchError>(())
    })?;
    assert_eq!(slow.error(), Some(WatchError::Full));
    assert_eq!(
        received.try_iter().collect::<Vec<_>>(),
        (5..=70).collect::<Vec<_>>()
    );
    assert_eq!(fast.revision()?, 66);

    let resumed = high.on(Modified, |_| panic!("a fresh baseline is silent"))?;
    assert_eq!(resumed.initial()?, [job(1, 70)]);
    Ok(())
}
