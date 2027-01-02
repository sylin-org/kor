#![forbid(unsafe_code)]
#![cfg(feature = "sqlite")]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Outcome, Record, Retention, provider::Rows, transaction};
use linqr::entity::ColumnDef;
use linqr::guard::{AccessDecision, ColumnUsage, Guard, GuardContributor, GuardedError, Permit};
use linqr::{ScopeExt, Under};

type Test = Result<(), Box<dyn std::error::Error>>;

#[entity]
struct Task {
    id: i64,
    hidden: bool,
    done: bool,
}

#[test]
fn one_transaction_sees_its_own_changes_and_one_window_across_chunks() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(async {
        let table = p1_relational::sqlite(dir.path()).table::<Task>()?;
        table.ensure().await?;
        let app = App::builder().store(table).build()?;
        let outcome = app
            .scope(transaction(async {
                for id in [1, 2, 3, 16_501, 32_999, 33_000] {
                    Task {
                        id,
                        hidden: id == 1,
                        done: id == 2,
                    }
                    .save()
                    .await?;
                }
                let eligible = || {
                    Task::records()
                        .seal(&Task::rule(|t| !t.hidden))
                        .query(|t| !t.done)
                        .order_by(|t| t.id)
                        .skip(1)
                        .take(2)
                };
                let empty: [i64; 0] = [];
                assert!(
                    Task::get(empty)
                        .mapped()
                        .within(eligible())
                        .await?
                        .is_empty()
                );
                let rows = Task::get([32_999, 1, 3, 16_501, 2, 32_999])
                    .mapped()
                    .within(eligible())
                    .await?;
                assert_eq!(
                    rows.entries()
                        .iter()
                        .map(|row| row.value.as_ref().map(Task::key))
                        .collect::<Vec<_>>(),
                    [Some(32_999), None, None, Some(16_501), None]
                );
                let rows = Task::get((1i64..=33_000).rev())
                    .mapped()
                    .within(eligible())
                    .await?;
                assert_eq!(rows.len(), 33_000);
                assert_eq!(
                    rows.into_values().map(|t| t.key()).collect::<Vec<_>>(),
                    [32_999, 16_501]
                );
                Ok(())
            }))
            .await??;
        assert_eq!(outcome, Outcome::Committed(()));
        let permit = Permit::from(Task::rule(|t| !t.hidden));
        app.scope(async {
            let rows = Task::get([1, 2, 3])
                .mapped()
                .within(
                    Task::records()
                        .under(&permit)
                        .query(|t| !t.done)
                        .order_by(|t| t.id)
                        .take(1),
                )
                .await?;
            assert_eq!(
                rows.entries()
                    .iter()
                    .map(|row| row.value.as_ref().map(Task::key))
                    .collect::<Vec<_>>(),
                [None, None, Some(3)]
            );
            // Filtering by the winner first would let 3 into this window.
            let rows = Task::get([3])
                .mapped()
                .within(Task::records().order_by(|t| t.id).take(1))
                .await?;
            assert!(rows.get(3).is_none());
            assert!(matches!(
                Task::get([] as [i64; 0])
                    .mapped()
                    .within(Retention::select(Task::records(), Rows::Archived).take(None))
                    .await,
                Err(Error::RetentionRequired)
            ));
            Test::Ok(())
        })
        .await?
    })?;
    dir.close()?;
    Ok(())
}

struct Deny(&'static str, ColumnUsage);
impl GuardContributor<()> for Deny {
    fn check_column(&self, column: &ColumnDef, usage: ColumnUsage, _: &()) -> AccessDecision {
        if column.path == [self.0] && usage == self.1 {
            AccessDecision::Deny("unavailable".into())
        } else {
            AccessDecision::Permit
        }
    }
}

#[test]
fn empty_and_nonempty_requests_check_bound_predicates_keys_and_whole_rows_before_io() {
    for (field, usage) in [
        ("done", ColumnUsage::Filter),
        ("id", ColumnUsage::Filter),
        ("hidden", ColumnUsage::Project),
    ] {
        let guard = Guard::new().with(Deny(field, usage));
        let grant = guard.on::<Task>(&());
        for keys in [vec![], vec![1i64]] {
            let query = Task::records().under(&grant).query(|t| !t.done);
            let result = block_on(Task::get(keys).mapped().within(query));
            assert!(
                matches!(result, Err(GuardedError::Denied(d)) if d.field == field && d.usage == usage)
            );
        }
    }
}

#[test]
fn a_suspended_lookup_cannot_deliver_in_another_store_or_after_revocation() -> Test {
    use kor_data::provider::{Mapped, Observation, Read, Selection};
    use linqr::BoxFuture;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::task::Poll;

    // Force a suspension at exactly the boundary between dispatch and
    // delivery. Even the absence of a record is a protected observation.
    struct Paused;
    impl Mapped<Task> for Paused {}
    impl Read for Paused {
        fn read(&self, _: Selection<'_>) -> BoxFuture<'static, Result<Vec<Observation>, Error>> {
            let mut pending = true;
            Box::pin(std::future::poll_fn(move |cx| {
                if std::mem::take(&mut pending) {
                    cx.waker().wake_by_ref();
                    Poll::Pending
                } else {
                    Poll::Ready(Ok(Vec::new()))
                }
            }))
        }
    }
    async fn start<F: Future>(f: F) -> std::pin::Pin<Box<F>> {
        let mut pending = Box::pin(f);
        std::future::poll_fn(|cx| {
            assert!(pending.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        pending
    }
    struct Session;
    impl GuardContributor<AtomicBool> for Session {
        fn check_column(
            &self,
            _: &ColumnDef,
            _: ColumnUsage,
            active: &AtomicBool,
        ) -> AccessDecision {
            if active.load(Relaxed) {
                AccessDecision::Permit
            } else {
                AccessDecision::Deny("signed out".into())
            }
        }
    }

    let original = App::builder().read_from(Paused).build()?;
    let other = App::builder().read_from(Paused).build()?;
    block_on(original.scope(async {
        let pending = start(Task::get([1]).mapped().within(Task::query(|t| !t.done))).await;
        assert!(matches!(
            other.scope(pending).await?,
            Err(Error::RouteChanged)
        ));

        let active = AtomicBool::new(true);
        let permit = Guard::new().with(Session).on::<Task>(&active);
        let query = Task::records().under(&permit).query(|t| !t.done);
        let pending = start(Task::get([1]).mapped().within(query)).await;
        active.store(false, Relaxed);
        assert!(matches!(pending.await, Err(GuardedError::Denied(_))));
        Test::Ok(())
    }))?
}
