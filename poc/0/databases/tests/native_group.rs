#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{App, Module, prelude::*};
use kor_data::{Database, Error, Record, Store, WriteQuery, manage, records};
use kor_data_relational::{Adapter, Column, Error as SqlError, Session, Value};
use kor_data_sqlite::sqlite;
use std::path::Path;

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
const HOME: Store = Store::named("home");
const COLD: Store = Store::named("cold");

#[entity]
struct Item {
    id: i64,
    value: i64,
}

// A SQLite primary key cannot supply duplicates. Model a source delivering
// a second version of key 1 after key 2, keeping the real destination.
struct Versions(Box<dyn Session>);

impl Session for Versions {
    fn scan(
        &mut self,
        sql: &str,
        params: &[Value],
        emit: &mut dyn FnMut(Vec<Value>) -> bool,
    ) -> Result<(), SqlError> {
        self.0.scan(sql, params, &mut |mut row| {
            if row[0] == Value::I64(3) {
                row[0] = Value::I64(1);
            }
            emit(row)
        })
    }

    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, SqlError> {
        self.0.execute(sql, params)
    }
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, SqlError> {
        self.0.query(sql, params)
    }
    fn columns(&mut self, name: &str) -> Result<Vec<Column>, SqlError> {
        self.0.columns(name)
    }
    fn unique_keys(&mut self, name: &str) -> Result<Vec<Vec<String>>, SqlError> {
        self.0.unique_keys(name)
    }
}

fn host(dir: &Path, independent: bool) -> Test<App> {
    let adapter = Adapter::new("versions", 1, |settings| {
        let db = sqlite(settings.address());
        Ok(if Path::new(settings.address()).ends_with(HOME.name()) {
            db.wrap_sessions(Versions)
        } else {
            db
        })
    })
    .locations("sqlite", |s| Some(s.address().to_owned()), |a, b| a != b);
    let adapter = if independent {
        adapter.read_ahead()
    } else {
        adapter
    };
    let mut model = manage::<Item>();
    model.accept(&adapter);
    let file = |name: Store| {
        Database::new("versions", dir.join(name.name()).to_string_lossy())
            .named(name)
            .create_if_missing()
    };
    let builder = App::builder()
        .with(Module::from(adapter))
        .with(kor_data::module())
        .with(file(HOME))
        .with(file(COLD));
    Ok(model.install(builder).build()?)
}

#[test]
fn repeated_keys_keep_their_order_and_an_exhausted_revision_refuses_the_group() -> Test {
    let dir = p1_relational::scratch()?;
    let db = sqlite(dir.path().join(COLD.name()));
    block_on(host(dir.path(), true)?.scope(async {
        records((1..=3).map(|id| Item { id, value: id }))
            .insert()
            .with(HOME)
            .await?;
        let source = || Item::records().order_by(|p| p.value).with(HOME);
        let error = source().insert().with(COLD).await.unwrap_err();
        assert!(matches!(error.reason, Error::Conflict));
        assert_eq!((error.confirmed, error.uncertain), (0, 0));
        assert!(Item::all().with(COLD).await?.is_empty());

        assert_eq!(source().save().with(COLD).await?, 3);
        let stored = || {
            db.run(|s| {
                s.query(
                    "SELECT id, value, __kor_revision FROM items ORDER BY id",
                    &[],
                )
            })
        };
        let expected = |stamp| {
            [
                vec![Value::I64(1), Value::I64(3), Value::I64(2)],
                vec![Value::I64(2), Value::I64(2), Value::I64(stamp)],
            ]
        };
        assert_eq!(stored().await?, expected(1));
        db.run(|s| {
            s.execute(
                "UPDATE items SET __kor_revision=?1 WHERE id=2",
                &[Value::I64(i64::MAX)],
            )
        })
        .await?;
        let error = source().save().with(COLD).await.unwrap_err();
        assert!(matches!(error.reason, Error::InvalidValue));
        assert_eq!((error.confirmed, error.uncertain), (0, 0));
        assert_eq!(stored().await?, expected(i64::MAX));
        Test::Ok(())
    }))?
}

#[test]
fn a_trigger_changing_the_contract_stops_the_next_write() -> Test {
    let dir = p1_relational::scratch()?;
    let db = sqlite(dir.path().join(COLD.name()));
    block_on(host(dir.path(), true)?.scope(async {
        records((1..=2).map(|id| Item { id, value: id }))
            .insert()
            .with(HOME)
            .await?;
        assert!(Item::all().with(COLD).await?.is_empty());
        db.run(|s| {
            s.execute(
                "CREATE TRIGGER change_rules AFTER INSERT ON items WHEN NEW.id=1
                 BEGIN UPDATE __kor_writers SET required=x'42' WHERE model='items'; END",
                &[],
            )
        })
        .await?;
        let error = Item::records()
            .order_by(|p| p.id)
            .with(HOME)
            .insert()
            .with(COLD)
            .await
            .unwrap_err();
        assert!(matches!(error.reason, Error::Incompatible));
        assert_eq!((error.confirmed, error.uncertain), (0, 0));
        assert!(Item::all().with(COLD).await?.is_empty());
        Test::Ok(())
    }))?
}
#[test]
fn an_unchanged_adapter_keeps_its_confirmation_boundary() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(host(dir.path(), false)?.scope(async {
        records((1..=3).map(|id| Item { id, value: id }))
            .insert()
            .with(HOME)
            .await?;
        // The source reports keys 1, 2, 1. Without the source's explicit
        // read-ahead capability each successful row must precede the next pull.
        let stopped = Item::records()
            .order_by(|p| p.value)
            .with(HOME)
            .insert()
            .with(COLD)
            .await
            .unwrap_err();
        assert!(matches!(stopped.reason, Error::Conflict));
        assert_eq!((stopped.confirmed, stopped.uncertain), (2, 0));
        assert_eq!(Item::all().with(COLD).await?.len(), 2);
        Test::Ok(())
    }))?
}
