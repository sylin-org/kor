#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Record};
use kor_data_relational::Database;
use p1_branches::{Account, Directory, branches};
use std::sync::Arc;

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
struct Card {
    #[unique("account")]
    id: i64,
    #[unique("account")]
    email: String,
}

async fn contract(db: Database) -> Test {
    let table = Arc::new(db.named_table::<Card>("scoped_cards")?);
    let app = App::builder()
        .store_shared(table.clone())
        .with(branches::<Card>())
        .build()?;
    app.scope(table.ensure_managed()).await??;
    let directory = Directory::new([("Sam", "East"), ("Sam", "West")]);
    let east = directory.membership("Sam", "East").unwrap();
    let west = directory.membership("Sam", "West").unwrap();
    let first = Card {
        id: 1,
        email: "jo@example.org".into(),
    };
    app.scope(first.save())
        .with(Account("A".into()))
        .with(east)
        .await??;
    app.scope(async {
        let reused_id = Card {
            id: 1,
            email: "sam@example.org".into(),
        };
        let reused_email = Card {
            id: 2,
            email: first.email.clone(),
        };
        assert!(
            matches!(reused_id.save().await, Err(e) if matches!(e.reason, Error::Conflict)),
            "lost unique key"
        );
        assert!(
            matches!(reused_email.upsert().await, Err(e) if matches!(e.reason, Error::Conflict))
        );
        Test::Ok(())
    })
    .with(Account("A".into()))
    .with(west.clone())
    .await??;
    app.scope(first.save())
        .with(Account("B".into()))
        .with(west)
        .await??;
    Ok(())
}
