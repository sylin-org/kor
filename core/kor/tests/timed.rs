#![forbid(unsafe_code)]
#![cfg(feature = "watch")]

use kor::watch::Change::Entered;
use kor::{Access, App, RunError, Source, WatchClock, WatchError};
use std::sync::mpsc;
use std::time::Duration;

#[derive(linqr::Queryable, Clone, PartialEq)]
struct Job {
    id: i32,
    delay: i32,
}

const SECOND: Duration = Duration::from_secs(1);
type Test = Result<(), Box<dyn std::error::Error>>;

#[test]
fn a_timed_answer_keeps_the_latest_projection_and_resets_only_absent_keys() -> Test {
    let row = |id, delay| Job { id, delay };
    let source = Source::ordered(|j: &Job| j.id, 7, vec![row(1, 1), row(2, 1)]);
    let late = source
        .watch(|j| j.delay > 0)
        .select(|j| (j.id, j.delay))
        .for_at_least(10 * SECOND);
    let clock = WatchClock::new();
    let app = App::builder().context(clock.clone()).build()?;
    clock.advance_to(100 * SECOND)?;
    let (send, events) = mpsc::channel();
    let report = |kind| {
        let send = send.clone();
        move |job: &(i32, i32)| send.send((kind, *job)).unwrap()
    };
    app.run(|| -> Test {
        late.when(report("late")).otherwise(report("clear"));
        let cursor = late.on(Entered, |_| {})?;
        assert!(cursor.initial()?.is_empty());
        clock.advance_to(109 * SECOND)?;
        source.commit(8, vec![row(1, 0), row(2, 2)])?;
        source.commit(9, vec![row(1, 3), row(2, 3)])?;
        assert!(events.try_recv().is_err());
        clock.advance_to(110 * SECOND)?;
        assert_eq!(events.try_recv()?, ("late", (2, 3)));
        assert_eq!(cursor.revision()?, 9);
        assert_eq!(cursor.current()?, [(2, 3)]);
        assert_eq!(
            clock.advance_to(109 * SECOND),
            Err(WatchError::ClockRegression)
        );
        clock.advance_to(119 * SECOND)?;
        assert_eq!(events.try_recv()?, ("late", (1, 3)));
        clock.advance_to(119 * SECOND)?;
        source.commit(10, vec![row(2, 4)])?;
        assert_eq!(events.try_recv()?, ("clear", (1, 3)));
        assert!(events.try_recv().is_err());
        Ok(())
    })??;
    clock.advance_to(140 * SECOND)?;
    assert!(events.try_recv().is_err());
    Ok(())
}

#[test]
fn a_missing_clock_refuses_before_reading_and_revocation_or_a_gap_ends_the_episode() -> Test {
    let no_clock = App::builder().build()?;
    let idle = Source::new(|j: &Job| j.id, || panic!("unauthorized read"));
    assert!(matches!(
        no_clock.run(|| {
            idle.watch(|_| true).for_at_least(SECOND).when(|_| {});
        }),
        Err(RunError::Observation {
            source: WatchError::MissingClock,
            ..
        })
    ));
    let clock = WatchClock::new();
    let app = App::builder().context(clock.clone()).build()?;
    let source = Source::ordered(|j: &Job| j.id, 0, vec![Job { id: 1, delay: 1 }]);
    let late = source.watch(|_| true).for_at_least(SECOND);
    let grant = Access::new();
    app.run(|| -> Test {
        let first = late.allowed_by(&grant).on(Entered, |_| panic!("revoked"))?;
        let other = late.on(Entered, |_| panic!("lost continuity"))?;
        grant.revoke();
        assert!(matches!(
            source.commit(2, vec![]),
            Err(WatchError::Gap { .. })
        ));
        clock.advance_to(SECOND)?;
        assert_eq!(first.error(), Some(WatchError::Revoked));
        assert!(matches!(other.error(), Some(WatchError::Gap { .. })));
        Ok(())
    })??;
    Ok(())
}
