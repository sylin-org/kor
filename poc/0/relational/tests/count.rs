#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::prelude::*;
use kor_data::{Manage, Record};
use kor_data_relational::{Column, Database, Error, Session, Value};
use linqr::Under;
use p1_records::{Account, accounts};
use std::sync::mpsc;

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
struct Item {
    id: i64,
    available: bool,
    notes: String,
}

async fn contract(db: Database) -> Test {
    let (send, reads) = mpsc::channel();
    let db = db.wrap_sessions(move |session| Observed(session, send.clone()));
    let table = db.named_table::<Item>("counted_items")?;
    let table = std::sync::Arc::new(table);
    let app = accounts::<Item>().store_shared(table.clone()).build()?;
    app.scope(table.ensure()).await??;
    for (account, quantity) in [("east", 5), ("west", 2)] {
        app.scope(async {
            for id in 1..=quantity {
                Item {
                    id,
                    available: id != 2,
                    notes: "private".into(),
                }
                .save()
                .await?;
            }
            Test::Ok(())
        })
        .with(Account(account))
        .await??;
    }
    reads.try_iter().for_each(drop);

    // Resolve scope at execution, even for a saved question or a pending call.
    let available = Item::rule(|item| item.available);
    let total = Item::query(|item| item.available).count();
    let question = available.count();
    assert_eq!(app.scope(total).with(Account("east")).await??, 4);
    assert_eq!(
        app.scope(Item::records().ask(&question))
            .with(Account("west"))
            .await??,
        1
    );
    assert_eq!(app.scope(Item::records().count()).await??, 0);
    app.scope(async {
        let (count, _) = Item::records()
            .under(&available)
            .order_by(|item| item.id)
            .skip(2)
            .take(3)
            .measure()
            .count()
            .await?;
        assert_eq!(count, 2);
        assert_eq!(
            Item::records()
                .select(|item| item.available)
                .distinct()
                .count()
                .await?,
            2
        );
        Test::Ok(())
    })
    .with(Account("east"))
    .await??;
    assert_eq!(reads.try_iter().collect::<Vec<_>>(), [4, 1, 0, 2, 2]);
    Ok(())
}

// Inspect the actual result of every data statement. Counting in memory
// after an ordinary SELECT would expose the wrong shape here.
struct Observed(Box<dyn Session>, mpsc::Sender<i64>);

impl Session for Observed {
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
        let rows = self.0.query(sql, params)?;
        if sql.starts_with("WITH ") && sql.contains("counted_items") {
            assert!(sql.contains("COUNT("), "{sql}");
            assert!(!sql.contains(r#""notes""#), "{sql}");
            let [row] = rows.as_slice() else {
                panic!("expected a single count")
            };
            let [Value::I64(n)] = row.as_slice() else {
                panic!("expected one integer")
            };
            self.1.send(*n).unwrap();
        }
        Ok(rows)
    }

    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error> {
        self.0.execute(sql, params)
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, Error> {
        self.0.columns(table)
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, Error> {
        self.0.unique_keys(table)
    }
}
