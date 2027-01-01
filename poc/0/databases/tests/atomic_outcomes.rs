#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{
    Database, Error, Manage, Outcome, Record, Store, WriteOutcome, WriteStatus,
    WriteStatus::{Cancelled, Failed, RolledBack, Succeeded, Unknown},
    WriteUnit::{self, Transaction},
    Writes, atomic, manage, rollback,
};
use kor_data_relational::{Column, Error as SqlError, Session, Value};
use kor_data_sqlite::sqlite;
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc,
    },
    task::Poll,
};

type Test = Result<(), Box<dyn std::error::Error>>;

#[entity]
struct Seat {
    id: i64,
}

async fn reserve(first: i64, second: i64) -> Result<(), Error> {
    Seat { id: first }.insert().await?;
    Seat { id: second }.insert().await?;
    Ok(())
}

async fn reserved(file: &Path, expected: &[i64]) -> Test {
    let rows = sqlite(file)
        .run(|s| {
            // Wait for a cancelled writer to release its session before checking.
            s.execute("BEGIN IMMEDIATE", &[])?;
            let rows = s.query("SELECT id FROM seats ORDER BY id", &[])?;
            s.rollback()?;
            Ok(rows)
        })
        .await?;
    assert_eq!(
        rows,
        expected
            .iter()
            .map(|&id| vec![Value::I64(id)])
            .collect::<Vec<_>>()
    );
    Ok(())
}

fn expected(unit: WriteUnit, status: WriteStatus) -> WriteOutcome {
    WriteOutcome {
        unit,
        status,
        confirmed: usize::from(status == Succeeded),
        uncertain: usize::from(status == Unknown),
    }
}

#[test]
fn the_caller_chooses_which_writes_commit_together() -> Test {
    const MAIN: Store = Store::named("main");
    const OTHER: Store = Store::named("other");
    let dir = p1_relational::scratch()?;
    let file = dir.path().join("main.sqlite");
    let other = dir.path().join("other.sqlite");
    let config = |path: &Path| Database::new("sqlite", path.to_string_lossy()).create_if_missing();
    let app = kor::app!(using = [manage::<Seat>().prefer(MAIN)])?
        .with(config(&file).named(MAIN))
        .with(config(&other).named(OTHER))
        .build()?;
    let writes = Writes::default();
    let (send, received) = mpsc::channel();
    let _listener = writes
        .watch(|_| true)
        .subscribe(move |e| send.send(*e).unwrap())?;
    let reports = || received.try_iter().collect::<Vec<_>>();
    block_on(
        app.scope(async {
            reserve(1, 2).await?;
            let saved = expected(WriteUnit::Record, Succeeded);
            assert_eq!(reports(), [saved, saved]);
            reserved(&file, &[1, 2]).await?;

            assert!(matches!(atomic(reserve(3, 2)).await, Err(Error::Conflict)));
            assert_eq!(reports(), [expected(Transaction, RolledBack)]);
            reserved(&file, &[1, 2]).await?;

            assert!(matches!(reserve(3, 2).await, Err(Error::Conflict)));
            assert_eq!(reports(), [saved, expected(WriteUnit::Record, Failed)]);
            reserved(&file, &[1, 2, 3]).await?;

            assert_eq!(atomic(reserve(4, 5)).await?, Outcome::Committed(()));
            assert_eq!(reports(), [expected(Transaction, Succeeded)]);
            reserved(&file, &[1, 2, 3, 4, 5]).await?;

            let handled = atomic(async {
                assert!(matches!(reserve(6, 2).await, Err(Error::Conflict)));
                Seat { id: 7 }.insert().await?;
                Ok(())
            })
            .await?;
            assert_eq!(handled, Outcome::Committed(()));
            assert_eq!(reports(), [expected(Transaction, Succeeded)]);
            let kept = &[1, 2, 3, 4, 5, 6, 7];
            reserved(&file, kept).await?;

            let declined: Outcome<()> = atomic(async {
                reserve(8, 9).await?;
                rollback("Declined")
            })
            .await?;
            assert_eq!(declined, Outcome::RolledBack("Declined".into()));
            assert_eq!(reports(), [expected(Transaction, RolledBack)]);
            reserved(&file, kept).await?;

            let split = atomic(async {
                Seat { id: 8 }.insert().await?;
                Seat { id: 9 }.insert().with(OTHER).await?;
                Ok(())
            })
            .await;
            assert!(matches!(split, Err(Error::SplitTransaction)));
            assert_eq!(reports(), [expected(Transaction, RolledBack)]);
            assert!(!other.exists());
            reserved(&file, kept).await?;

            let staged = AtomicBool::new(false);
            let mut pending = atomic(async {
                reserve(8, 9).await?;
                staged.store(true, Relaxed);
                std::future::pending::<Result<(), Error>>().await
            })
            .into_future();
            std::future::poll_fn(|cx| {
                assert!(pending.as_mut().poll(cx).is_pending());
                if staged.load(Relaxed) {
                    Poll::Ready(())
                } else {
                    Poll::Pending
                }
            })
            .await;
            assert!(reports().is_empty());
            drop(pending);
            assert_eq!(reports(), [expected(Transaction, Cancelled)]);
            Seat { id: 1 }
                .move_to(kor_data::partition("archive"))
                .await?;
            assert_eq!(reports(), [saved]);
            assert!(Seat::find(1).await?.is_none());
            let archived = kor_data::with(kor_data::partition("archive"), Seat::require(1)).await?;
            assert_eq!(archived.id, 1);
            // A second attempt from the original partition is refused.
            assert!(
                Seat { id: 1 }
                    .move_to(kor_data::partition("archive"))
                    .await
                    .is_err()
            );
            assert_eq!(reports(), [expected(WriteUnit::Record, Failed)]);
            Seat { id: 1 }.insert().await?;
            assert_eq!(reports(), [saved]);
            reserved(&file, kept).await
        })
        .with(writes),
    )??;
    dir.close()?;
    Ok(())
}

#[cfg(panic = "unwind")]
#[test]
fn a_broken_listener_detaches_without_interrupting_the_caller() -> Test {
    let dir = p1_relational::scratch()?;
    let file = dir.path().join("seats.sqlite");
    let app = kor::app!(using = [manage::<Seat>()])?
        .with(Database::new("sqlite", file.to_string_lossy()).create_if_missing())
        .build()?;
    let writes = Writes::default();
    block_on(
        app.scope(async {
            let source = kor::Scope::get::<Writes>()?;
            let broken = source
                .watch(|_| true)
                .subscribe(|_| panic!("listener failed"))?;
            assert_eq!(atomic(reserve(1, 2)).await?, Outcome::Committed(()));
            assert!(!broken.is_active());
            reserve(3, 4).await?;
            assert_eq!(source.missed(), 1);
            Test::Ok(())
        })
        .with(writes),
    )??;
    block_on(reserved(&file, &[1, 2, 3, 4]))?;
    dir.close()?;
    Ok(())
}

struct LoseReply {
    real: Box<dyn Session>,
    statement: &'static str,
}

impl Session for LoseReply {
    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, SqlError> {
        let rows = self.real.execute(sql, params)?;
        if sql == self.statement {
            return Err(SqlError::Unavailable);
        }
        Ok(rows)
    }

    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, SqlError> {
        self.real.query(sql, params)
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, SqlError> {
        self.real.columns(table)
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, SqlError> {
        self.real.unique_keys(table)
    }
}

#[test]
fn a_lost_reply_leaves_one_transaction_in_doubt() -> Test {
    for statement in ["COMMIT", "ROLLBACK"] {
        let dir = p1_relational::scratch()?;
        let file = dir.path().join("seats.sqlite");
        let db = sqlite(&file);
        block_on(db.table::<Seat>()?.ensure())?;
        let db = db.wrap_sessions(move |real| LoseReply { real, statement });
        let app = App::builder().store(db.table::<Seat>()?).build()?;
        let writes = Writes::default();
        let (send, received) = mpsc::channel();
        let _listener = writes
            .watch(|_| true)
            .subscribe(move |e| send.send(*e).unwrap())?;
        let second = if statement == "COMMIT" { 2 } else { 1 };
        let error = block_on(app.scope(atomic(reserve(1, second))).with(writes))?.unwrap_err();
        assert_eq!(
            received.try_iter().collect::<Vec<_>>(),
            [expected(Transaction, Unknown)]
        );
        if statement == "COMMIT" {
            assert!(matches!(error, Error::UnknownCommit));
            block_on(reserved(&file, &[1, 2]))?;
        } else {
            let Error::RollbackFailed { cause, rollback } = error else {
                panic!("missing rollback failure: {error:?}");
            };
            assert!(matches!(*cause, Error::Conflict));
            assert!(matches!(*rollback, Error::Provider(source)
                if source.downcast_ref::<SqlError>() == Some(&SqlError::Unavailable)));
            block_on(reserved(&file, &[]))?;
        }
        dir.close()?;
    }
    Ok(())
}
