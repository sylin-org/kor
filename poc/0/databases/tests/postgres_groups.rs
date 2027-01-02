#![forbid(unsafe_code)]
#![cfg(feature = "postgres")]

use futures_executor::block_on;
use kor::prelude::*;
use kor_data::{
    Database, Error, Manage, QueryChoice, Record, Store, WriteQuery, WriteStatus, WriteUnit,
    Writes, manage, records,
};
use kor_data_relational::Value;

type Test = Result<(), Box<dyn std::error::Error>>;
const FILE: Store = Store::named("file");
const SERVER: Store = Store::named("server");

#[entity]
#[linqr(note("relational", "table", "group_letters"))]
struct Letter {
    id: i64,
    title: String,
}

fn letter(id: i64) -> Letter {
    Letter {
        id,
        title: format!("new {id}"),
    }
}

#[test]
fn a_postgres_transaction_is_one_acknowledgement() -> Test {
    let dir = p1_relational::scratch()?;
    let path = dir.path().join("letters.sqlite");
    let address = std::env::var("KOR_TEST_POSTGRES")?;
    let native = kor_data_postgres::postgres(&address);
    let app = kor::app!(using = [manage::<Letter>()])?
        .with(
            Database::new("sqlite", path.to_string_lossy())
                .named(FILE)
                .create_if_missing(),
        )
        .with(
            Database::new("postgres", &address)
                .named(SERVER)
                .create_if_missing(),
        )
        .default_store(FILE)
        .build()?;
    block_on(app.scope(async {
        records((1..=37).map(letter)).insert().await?;
        Letter {
            id: 34,
            title: "keep".into(),
        }
        .save()
        .with(SERVER)
        .await?;
        let selection = || Letter::query(|r| r.id > 0).order_by(|r| r.id);
        let writes = Writes::default();
        let (send, reports) = std::sync::mpsc::channel();
        let _listener = writes
            .watch(|_| true)
            .subscribe(move |e| send.send(*e).unwrap())?;
        let conflict = app
            .scope(selection().insert().with(SERVER))
            .with(writes)
            .await?
            .unwrap_err();
        assert!(matches!(conflict.reason, Error::Conflict));
        assert_eq!((conflict.confirmed, conflict.uncertain), (32, 0));
        // The underlying group transactions are private to the provider.
        let report = reports.try_recv()?;
        assert_eq!(report.unit, WriteUnit::Batch);
        assert_eq!(report.status, WriteStatus::Failed);
        assert_eq!(report.confirmed, 32);
        assert_eq!(report.uncertain, 0);
        assert!(reports.try_recv().is_err());
        // Read native state through a different connection. Key 33 was
        // successful inside its group but never independently confirmed.
        let keys = native
            .run(|s| s.query("SELECT id FROM group_letters ORDER BY id", &[]))
            .await?;
        let expected = (1..=32)
            .chain([34])
            .map(|id| vec![Value::I64(id)])
            .collect::<Vec<_>>();
        assert_eq!(keys, expected);
        assert_eq!(
            SERVER.scope(Letter::get(34).require()).await??.title,
            "keep"
        );
        assert_eq!(selection().save().with(SERVER).await?, 37);
        assert_eq!(
            SERVER.scope(Letter::get(34).require()).await??.title,
            "new 34"
        );
        assert_eq!(Letter::all().await?.len(), 37);
        assert_eq!(Letter::all().with(SERVER).await?.len(), 37);
        Test::Ok(())
    }))?
}
