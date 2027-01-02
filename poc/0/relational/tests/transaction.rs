#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, Scope, prelude::*};
use kor_data::{Error, Manage, Outcome, Record, rollback, transaction};
use kor_data_relational::{Column, Database, Error as SqlError, Session, Value};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::task::Poll;

type Test = Result<(), Box<dyn std::error::Error>>;

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(contract(p1_relational::sqlite(dir.path())))?;
    dir.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(contract(p1_relational::postgres()))
}

#[entity]
struct Order {
    id: i64,
    flagged: bool,
}
#[entity]
struct Audit {
    id: i64,
    note: String,
}
fn order(id: i64) -> Order {
    Order { id, flagged: false }
}
fn audit(id: i64) -> Audit {
    Audit {
        id,
        note: "Shipped".into(),
    }
}

#[derive(Clone, Default)]
struct Trace(Arc<Mutex<Vec<&'static str>>>);
impl Trace {
    fn mark(&self, what: &'static str) {
        self.0.lock().unwrap().push(what);
    }
    fn take(&self) -> Vec<&'static str> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

// Observe native completion alongside the application callbacks. Losing a
// reply here leaves a real, committed row in the database.
struct Observer {
    real: Box<dyn Session>,
    trace: Trace,
    lose_reply: Arc<AtomicBool>,
    lose_rollback: Arc<AtomicBool>,
}

impl Session for Observer {
    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, SqlError> {
        let rows = self.real.execute(sql, params)?;
        if sql == "COMMIT" {
            self.trace.mark("commit");
            if self.lose_reply.swap(false, Ordering::SeqCst) {
                return Err(SqlError::Driver("lost commit reply"));
            }
        } else if sql == "ROLLBACK" {
            self.trace.mark("rollback");
            if self.lose_rollback.swap(false, Ordering::SeqCst) {
                return Err(SqlError::Driver("lost rollback reply"));
            }
        }
        Ok(rows)
    }
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, SqlError> {
        // Let the reader test hold a response behind its first poll.
        drop(self.trace.0.lock().unwrap());
        self.real.query(sql, params)
    }
    fn columns(&mut self, table: &str) -> Result<Vec<Column>, SqlError> {
        self.real.columns(table)
    }
    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, SqlError> {
        self.real.unique_keys(table)
    }
}

async fn contract(db: Database) -> Test {
    let trace = Trace::default();
    let lose_reply = Arc::new(AtomicBool::new(false));
    let lose_rollback = Arc::new(AtomicBool::new(false));
    let db = db.wrap_sessions({
        let trace = trace.clone();
        let lose_reply = lose_reply.clone();
        let lose_rollback = lose_rollback.clone();
        move |real| Observer {
            real,
            trace: trace.clone(),
            lose_reply: lose_reply.clone(),
            lose_rollback: lose_rollback.clone(),
        }
    });
    let orders = db.named_table::<Order>("tx_orders")?;
    let audits = db.named_table::<Audit>("tx_audits")?;
    orders.ensure().await?;
    audits.ensure().await?;
    let app = App::builder().store(orders).store(audits).build()?;
    app.scope(transaction(async {
        audit(1).insert().await?;
        Ok(())
    }))
    .await??;
    app.scope(async {
        // Capture the proposed fields without holding a borrow across I/O.
        let mut entry = audit(9);
        let writing = entry.save();
        entry.note = "Corrected".into();
        let mut saved = writing.await?;
        assert_eq!(saved.note, "Shipped");
        saved.note = "Edited".into();
        assert_eq!(entry.note, "Corrected");
        let rejected = transaction(async {
            entry.upsert().await?;
            audit(1).insert().await?;
            Ok(())
        }).await;
        assert!(matches!(rejected, Err(Error::Conflict)));
        assert_eq!(Audit::get(entry.id).require().await?.note, "Shipped");
        entry.upsert().await?;
        assert_eq!(Audit::get(entry.id).require().await?.note, "Corrected");
        trace.take();

        let committed = transaction(async {
            let mut purchase = order(1).save().await?;
            if let Err(refused) = audit(1).insert().await {
                assert!(matches!(refused.reason, Error::Conflict));
                purchase.flagged = true;
            }
            purchase.save().await?;
            assert!(Order::get(1).require().await?.flagged);
            Ok(purchase)
        })
        .on_error(|_| trace.mark("error"))
        .on_commit(|| trace.mark("saved"))
        .on_rollback(|| trace.mark("undone"))
        .finally(|| trace.mark("finally"))
        .await?;
        assert_eq!(trace.take(), ["commit", "saved", "finally"]);
        let Outcome::Committed(mut purchase) = committed else {
            panic!("lost order")
        };
        assert!(Order::get(1).require().await?.flagged);

        trace.take();
        let failed = transaction(async {
            purchase.flagged = false;
            purchase.save().await?;
            purchase.save().await?;
            audit(1).insert().await?;
            Ok(())
        })
        .on_error(|error| {
            assert!(matches!(error, Error::Conflict));
            trace.mark("error");
        })
        .on_commit(|| trace.mark("saved"))
        .on_rollback(|| trace.mark("undone"))
        .finally(|| trace.mark("finally"))
        .await;
        assert!(matches!(failed, Err(Error::Conflict)));
        assert_eq!(trace.take(), ["error", "rollback", "undone", "finally"]);
        assert!(Order::get(1).require().await?.flagged);
        // The edit survives rollback as ordinary data and can be saved again.
        purchase.save().await?;
        assert!(!Order::get(1).require().await?.flagged);

        trace.take();
        let mut draft = order(2);
        let mut discarded = None;
        let refused: Outcome<()> = transaction(async {
            discarded = Some(draft.save().await?);
            rollback("Awaiting approval")
        })
        .on_error(|_| trace.mark("error"))
        .on_commit(|| trace.mark("saved"))
        .on_rollback(|| trace.mark("undone"))
        .finally(|| trace.mark("finally"))
        .await?;
        assert_eq!(refused, Outcome::RolledBack("Awaiting approval".into()));
        assert_eq!(trace.take(), ["rollback", "undone", "finally"]);
        assert!(Order::get(2).await?.is_none());
        draft.flagged = true;
        draft.save().await?;
        assert!(Order::get(draft.id).require().await?.flagged);
        // A value returned by the rolled-back body has no private transaction state.
        let discarded = discarded.unwrap();
        assert!(!discarded.flagged);
        let conflict = discarded.insert().await.err().unwrap();
        assert!(matches!(conflict.reason, Error::Conflict));
        assert!(Order::get(draft.id).require().await?.flagged);
        discarded.save().await?;
        assert!(!Order::get(draft.id).require().await?.flagged);

        let mut late = None;
        transaction(async {
            late = Some(Scope::current().map_err(Error::Scope)?);
            assert!(matches!(
                transaction(async { Ok(()) }).await,
                Err(Error::NestedTransaction)
            ));
            Ok(())
        })
        .await?;
        let refused = late.unwrap().carry(order(3).save()).await?;
        assert!(matches!(refused, Err(e) if matches!(e.reason, Error::TransactionAborted)));
        assert!(Order::get(3).await?.is_none());

        trace.take();
        lose_rollback.store(true, Ordering::SeqCst);
        let result = transaction(async {
            order(6).save().await?;
            audit(1).insert().await?;
            Ok(())
        })
        .on_error(|_| trace.mark("error"))
        .on_rollback(|| trace.mark("undone"))
        .finally(|| trace.mark("finally"))
        .await;
        assert!(matches!(result, Err(Error::RollbackFailed { cause, .. }) if matches!(*cause, Error::Conflict)));
        assert_eq!(trace.take(), ["error", "rollback", "finally"]);
        assert!(Order::get(6).await?.is_none());

        let mut delayed = Box::pin(Order::get(7).into_future());
        let stopped: Outcome<()> = transaction(async {
            order(7).save().await?;
            std::future::poll_fn(|cx| {
                let _gate = trace.0.lock().unwrap();
                assert!(delayed.as_mut().poll(cx).is_pending());
                Poll::Ready(())
            })
            .await;
            // This later read on the same worker ensures the reply is queued.
            Order::get(7).require().await?;
            rollback("Closed")
        })
        .await?;
        assert!(matches!(stopped, Outcome::RolledBack(_)));
        assert!(
            matches!(delayed.await, Err(Error::TransactionAborted)),
            "accepted a reply after rollback"
        );
        assert!(Order::get(7).await?.is_none());

        trace.take();
        lose_reply.store(true, Ordering::SeqCst);
        let uncertain_draft = order(3);
        let mut uncertain = None;
        let lost = transaction(async {
            uncertain = Some(uncertain_draft.save().await?);
            Ok(())
        })
        .on_error(|_| trace.mark("error"))
        .on_commit(|| trace.mark("saved"))
        .on_rollback(|| trace.mark("undone"))
        .finally(|| trace.mark("finally"))
        .await;
        assert!(matches!(lost, Err(Error::UnknownCommit)));
        assert_eq!(trace.take(), ["commit", "error", "finally"]);
        // Reconcile by the original ID before considering any retry.
        let committed = Order::get(uncertain_draft.id).require().await?;
        let submitted = uncertain.unwrap();
        assert_eq!((committed.id, committed.flagged), (submitted.id, submitted.flagged));
        let duplicate = submitted.insert().await.err().unwrap();
        assert!(matches!(duplicate.reason, Error::Conflict));

        trace.take();
        let interrupted = order(4);
        let reached = AtomicBool::new(false);
        {
            let mut pending = transaction(async {
                interrupted.save().await?;
                reached.store(true, Ordering::SeqCst);
                std::future::pending::<Result<(), Error>>().await
            })
            .finally(|| trace.mark("finally"))
            .into_future();
            std::future::poll_fn(|cx| {
                assert!(pending.as_mut().poll(cx).is_pending());
                if reached.load(Ordering::SeqCst) {
                    Poll::Ready(())
                } else {
                    Poll::Pending
                }
            })
            .await;
        }
        assert!(Order::get(4).await?.is_none());
        interrupted.save().await?;
        assert_eq!(
            trace
                .take()
                .iter()
                .filter(|event| **event == "finally")
                .count(),
            1
        );
        Test::Ok(())
    })
    .await?
}

#[cfg(all(feature = "sqlite", panic = "unwind"))]
#[test]
fn callback_panics_cannot_undo_commit_or_skip_cleanup() -> Test {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    let dir = p1_relational::scratch()?;
    let table = p1_relational::sqlite(dir.path()).named_table::<Order>("callback_orders")?;
    block_on(table.ensure())?;
    let app = App::builder().store(table).build()?;
    let trace = Trace::default();

    let unused = transaction(async { Ok(()) }).finally(|| trace.mark("unused"));
    drop(unused);
    assert!(trace.take().is_empty());

    let committed = transaction(async {
        order(1).save().await?;
        Ok(())
    })
    .on_commit(|| panic!("notification failed"))
    .finally(|| trace.mark("cleanup"));
    assert!(catch_unwind(AssertUnwindSafe(|| block_on(app.scope(committed)))).is_err());
    assert_eq!(trace.take(), ["cleanup"]);
    assert!(block_on(app.scope(Order::get(1)))??.is_some());

    let failed = transaction(async {
        order(2).save().await?;
        order(1).insert().await?;
        Ok(())
    })
    .on_error(|_| panic!("logging failed"))
    .finally(|| trace.mark("cleanup"));
    assert!(catch_unwind(AssertUnwindSafe(|| block_on(app.scope(failed)))).is_err());
    assert_eq!(trace.take(), ["cleanup"]);
    // A second writer cannot proceed until the previous session rolled back.
    block_on(app.scope(order(2).insert()))??;
    dir.close()?;
    Ok(())
}
