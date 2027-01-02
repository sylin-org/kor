#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

// Place an actual commit between the first data statement and its reply.
// The observer delegates every operation to the chosen adapter.
use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Manage, Record};
use kor_data_relational::{Column, Database, Error, Session, Value};
use linqr::{Under, guard::Permit};
use std::num::NonZeroUsize;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
    mpsc,
};
use std::time::Duration;

type Test = Result<(), Box<dyn std::error::Error>>;
const WAIT: Duration = Duration::from_secs(20);

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    let db = p1_relational::sqlite(dir.path());
    // Let another connection commit while a reader holds the old snapshot.
    let mode = block_on(db.run(|s| s.query("PRAGMA journal_mode=WAL", &[])))?;
    assert_eq!(mode, [vec![Value::Text("wal".into())]]);
    block_on(contract(db))?;
    dir.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(contract(p1_relational::postgres()))
}

#[entity]
struct Price {
    id: i64,
    amount: i64,
}

struct Observed {
    real: Box<dyn Session>,
    count: Arc<AtomicUsize>,
    read: mpsc::Sender<mpsc::Sender<()>>,
}

impl Session for Observed {
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
        let answer = self.real.query(sql, params)?;
        if self.count.fetch_add(1, Ordering::SeqCst) == 0 {
            let (resume, committed) = mpsc::channel();
            self.read.send(resume).unwrap();
            committed.recv_timeout(WAIT).unwrap();
        }
        Ok(answer)
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, Error> {
        self.real.columns(table)
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, Error> {
        self.real.unique_keys(table)
    }

    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error> {
        self.real.execute(sql, params)
    }
}

async fn contract(db: Database) -> Test {
    for (name, limit, expected) in [
        ("prices_one", None, 1),
        ("prices_pair", NonZeroUsize::new(2), 2),
        ("prices_single", Some(NonZeroUsize::MIN), 3),
    ] {
        let table = db.named_table::<Price>(name)?;
        table.ensure().await?;
        let writer = App::builder().store(table).build()?;
        writer
            .scope(async {
                Price { id: 1, amount: 10 }.save().await?;
                Price { id: 2, amount: 20 }.save().await?;
                Test::Ok(())
            })
            .await??;
        let mut reader = db.clone();
        if let Some(limit) = limit {
            reader = reader.keys_per_query(limit);
        }
        let (read, ready) = mpsc::channel();
        let count = Arc::new(AtomicUsize::new(0));
        let opened = Arc::new(AtomicUsize::new(0));
        let probe = reader.wrap_sessions({
            let count = count.clone();
            let opened = opened.clone();
            move |real| {
                opened.fetch_add(1, Ordering::SeqCst);
                Observed {
                    real,
                    count: count.clone(),
                    read: read.clone(),
                }
            }
        });
        let reader = App::builder()
            .read_from(probe.named_table::<Price>(name)?)
            .build()?;
        let grant = Permit::from(Price::rule(|p| p.id > 0));
        let lookup = Price::get([2, 1, 2, 3]).mapped().within(
            Price::records()
                .under(&grant)
                .query(|p| p.amount > 0)
                .order_by(|p| p.id)
                .take(3),
        );
        assert_eq!(opened.load(Ordering::SeqCst), 0);
        let editing = std::thread::spawn(move || {
            let resume = ready.recv_timeout(WAIT).unwrap();
            block_on(writer.scope(async {
                let mut price = Price::get(2).require().await.unwrap();
                price.amount = 25;
                price.save().await.unwrap();
                Price { id: 3, amount: 30 }.save().await.unwrap();
            }))
            .unwrap();
            resume.send(()).unwrap();
            writer
        });
        let rows = reader.scope(lookup).await??;
        let writer = editing.join().unwrap();
        let amounts: Vec<_> = rows
            .entries()
            .iter()
            .map(|row| row.value.as_ref().map(|p| p.amount))
            .collect();
        assert_eq!(amounts, [Some(20), Some(10), None]);
        assert_eq!(opened.load(Ordering::SeqCst), 1);
        assert_eq!(count.load(Ordering::SeqCst), expected);
        assert_eq!(writer.scope(Price::get(2).require()).await??.amount, 25);
        assert_eq!(writer.scope(Price::get(3).require()).await??.amount, 30);
        if limit.is_none() {
            let next = writer.scope(Price::get((1..=130).rev()).mapped()).await??;
            assert_eq!(next.len(), 130);
            assert_eq!(next.get(2).unwrap().amount, 25);
            assert_eq!(next.into_values().count(), 3);
        }
    }
    Ok(())
}
