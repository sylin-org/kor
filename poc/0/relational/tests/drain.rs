#![forbid(unsafe_code)]
#![cfg(all(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::App;
use kor_data::{Error as SaveError, Manage, Record};
use kor_data_relational::{Column, Database, Dialect, Error, Session, Value};
use p1_domain::{Todo, TodoId};
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
const TABLE: &str = "drain_todos";
const WAIT: Duration = Duration::from_secs(20);

#[test]
fn sqlite_finishes_the_last_edit_before_moving_to_postgres() -> Test {
    let dir = p1_relational::scratch()?;
    let pg = block_on(p1_relational::isolated_postgres("drain_pg"))?;
    block_on(drain(p1_relational::sqlite(dir.path()), pg))?;
    dir.close()?;
    Ok(())
}

#[test]
fn postgres_finishes_the_last_edit_before_moving_to_sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    let pg = block_on(p1_relational::isolated_postgres("drain_file"))?;
    block_on(drain(pg, p1_relational::sqlite(dir.path())))?;
    dir.close()?;
    Ok(())
}

fn host(db: &Database) -> Test<App> {
    Ok(App::builder()
        .store(db.named_table::<Todo>(TABLE)?)
        .build()?)
}

async fn drain(source: Database, destination: Database) -> Test {
    source.named_table::<Todo>(TABLE)?.ensure().await?;
    let old = host(&source)?;
    let (updated, ready) = mpsc::channel();
    let writer = host(&source.clone().wrap_sessions(move |real| Observed {
        real,
        point: Checkpoint::Edit(updated.clone()),
    }))?;
    let id = TodoId::fresh();
    let mut row = writer
        .scope(
            Todo {
                id,
                title: "Original".into(),
                done: false,
            }
            .save(),
        )
        .await??;
    let edit = std::thread::spawn(move || {
        row.title = "Last edit".into();
        row.done = true;
        block_on(writer.scope(row.save())).unwrap().unwrap();
        (writer, row)
    });

    // The edit has reached the database but remains uncommitted.
    let release = ready.recv_timeout(WAIT)?;
    assert_eq!(old.scope(Todo::get(id).require()).await??.title, "Original");
    let statement = match source.dialect() {
        Dialect::SqliteHeadless => "BEGIN IMMEDIATE",
        Dialect::Postgres => "UPDATE __kor_writers SET required=",
        _ => unreachable!(),
    };
    let source = source.wrap_sessions(move |real| Observed {
        real,
        point: Checkpoint::Retire(statement, release.clone()),
    });
    let transfer = source
        .handoff_to(&destination)
        .include(source.named_table::<Todo>(TABLE)?)?
        .transfer()
        .await;
    let (writer, mut edited) = edit.join().unwrap();
    transfer?;

    let moved = host(&destination)?.scope(Todo::get(id).require()).await??;
    assert_eq!(moved.title, "Last edit");
    assert!(moved.done);
    edited.title = "Too late".into();
    assert!(matches!(
        writer.scope(edited.save()).await?.err().unwrap().reason,
        SaveError::Incompatible
    ));
    let mut reread = old.scope(Todo::get(id).require()).await??;
    reread.done = false;
    assert!(matches!(
        old.scope(reread.save()).await?.err().unwrap().reason,
        SaveError::Incompatible
    ));
    Ok(())
}

enum Checkpoint {
    Edit(Sender<Sender<()>>),
    Retire(&'static str, Sender<()>),
}

struct Observed {
    real: Box<dyn Session>,
    point: Checkpoint,
}

impl Session for Observed {
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
        self.real.query(sql, params)
    }

    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error> {
        // The catalog snapshot and target setup must finish while the edit is
        // uncommitted. Let the engine serialize retirement against the writer.
        if let Checkpoint::Retire(statement, release) = &self.point
            && sql.starts_with(statement)
        {
            release.send(()).unwrap();
        }
        let count = self.real.execute(sql, params)?;
        if let Checkpoint::Edit(updated) = &self.point
            && sql.starts_with(r#"INSERT INTO "drain_todos" "#)
            && params.contains(&Value::Text("Last edit".into()))
        {
            let (release, wait) = mpsc::channel();
            updated.send(release).unwrap();
            wait.recv_timeout(WAIT).unwrap();
        }
        Ok(count)
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, Error> {
        self.real.columns(table)
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, Error> {
        self.real.unique_keys(table)
    }
}
