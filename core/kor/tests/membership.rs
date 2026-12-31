#![forbid(unsafe_code)]
#![cfg(feature = "watch")]

use kor::{Access, App, RunError, Source, WatchClock, WatchError};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, mpsc};
use std::time::Duration;

type Test = Result<(), Box<dyn std::error::Error>>;

#[cfg_attr(feature = "entity", kor::entity)]
#[cfg_attr(not(feature = "entity"), derive(linqr::Queryable))]
struct Ticket {
    id: i64,
    note: String,
}

fn ticket(id: i64, note: &str) -> Ticket {
    Ticket {
        id,
        note: note.into(),
    }
}

#[test]
fn moving_a_key_is_silent_and_departure_uses_its_last_matching_value() -> Test {
    let app = App::builder().build()?;
    let tickets = Source::ordered(|t: &Ticket| t.id, 0, vec![ticket(1, "initial")]);
    let (send, events) = mpsc::channel();
    let report = |kind| {
        let send = send.clone();
        move |t: &Ticket| send.send((kind, t.id, t.note.clone())).unwrap()
    };
    app.run(|| -> Test {
        tickets
            .watch(|t| t.id > 0)
            .when(report("in"))
            .otherwise(report("out"));
        tickets.commit(1, vec![ticket(1, "original"), ticket(2, "new")])?;
        assert_eq!(events.try_recv()?, ("in", 2, "new".into()));
        tickets.commit(2, vec![ticket(2, "second"), ticket(1, "first")])?;
        tickets.commit(3, vec![ticket(2, "edited"), ticket(1, "first")])?;
        assert!(events.try_recv().is_err());
        tickets.commit(4, vec![ticket(1, "first"), ticket(3, "third")])?;
        assert_eq!(events.try_recv()?, ("out", 2, "edited".into()));
        assert_eq!(events.try_recv()?, ("in", 3, "third".into()));
        assert!(events.try_recv().is_err());
        Ok(())
    })??;
    Ok(())
}

#[test]
fn a_commit_inside_an_entry_waits_for_the_current_batch() -> Test {
    let app = App::builder().build()?;
    let tickets = Source::ordered(|t: &Ticket| t.id, 0, vec![]);
    let (send, events) = mpsc::channel();
    app.run(|| -> Test {
        let nested = tickets.clone();
        let (enter, exit) = (send.clone(), send.clone());
        tickets
            .watch(|_| true)
            .when(move |t| {
                enter.send(t.note.clone()).unwrap();
                if t.id == 1 {
                    nested.commit(2, vec![ticket(2, "edited")]).unwrap();
                }
            })
            .otherwise(move |t| exit.send(format!("left {}", t.note)).unwrap());
        tickets.commit(1, vec![ticket(1, "first"), ticket(2, "second")])?;
        tickets.commit(3, vec![])?;
        assert_eq!(
            events.try_iter().collect::<Vec<_>>(),
            ["first", "second", "left first", "left edited"]
        );
        Ok(())
    })??;
    Ok(())
}

#[test]
fn a_tick_and_departure_reuse_the_last_projection() -> Test {
    struct Label(String, usize);
    let clock = WatchClock::new();
    let app = App::builder().context(clock.clone()).build()?;
    let tickets = Source::ordered(|t: &Ticket| t.id, 0, vec![ticket(1, "initial")]);
    let (send, events) = mpsc::channel();
    let report = |kind| {
        let send = send.clone();
        move |label: &Label| send.send((kind, label.0.clone(), label.1)).unwrap()
    };
    app.run(|| -> Test {
        let count = AtomicUsize::new(0);
        tickets
            .watch(|_| true)
            .for_at_least(Duration::from_secs(1))
            .select(move |t| Label(t.note.clone(), count.fetch_add(1, SeqCst)))
            .when(report("in"))
            .otherwise(report("out"));
        tickets.commit(1, vec![ticket(1, "ready")])?;
        clock.advance_to(Duration::from_secs(1))?;
        assert_eq!(events.try_recv()?, ("in", "ready".into(), 1));
        tickets.commit(2, vec![ticket(1, "latest")])?;
        clock.advance_to(Duration::from_secs(2))?;
        tickets.commit(3, vec![])?;
        assert_eq!(events.try_recv()?, ("out", "latest".into(), 2));
        assert!(events.try_recv().is_err());
        Ok(())
    })??;
    Ok(())
}

#[test]
fn revocation_during_projection_stops_both_branches() -> Test {
    let app = App::builder().build()?;
    let tickets = Source::ordered(|t: &Ticket| t.id, 0, vec![ticket(1, "old")]);
    let calls = Arc::new(AtomicUsize::new(0));
    let result = app.run(|| {
        let access = Access::new();
        let seen = calls.clone();
        tickets
            .watch(|_| true)
            .allowed_by(&access)
            .select(move |t| {
                seen.fetch_add(1, SeqCst);
                if t.id == 2 {
                    access.revoke();
                }
                t.id
            })
            .when(|_| panic!("revoked entry"))
            .otherwise(|_| panic!("revoked departure"));
        tickets
            .commit(1, vec![ticket(2, "revoke"), ticket(3, "hidden")])
            .unwrap();
    });
    assert!(matches!(
        result,
        Err(RunError::Observation {
            source: WatchError::Revoked,
            ..
        })
    ));
    assert_eq!(calls.load(SeqCst), 2);
    Ok(())
}
