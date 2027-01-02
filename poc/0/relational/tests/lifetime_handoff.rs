#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::App;
use kor_data::{Error as SaveError, Manage, Record};
use kor_data_relational::{Column, Database, Error, SchemaChange, Session, Value};
use linqr::Queryable;
use p1_domain::Country;
use std::sync::{Mutex, mpsc};
use std::time::Duration;

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
const TABLE: &str = "moving_countries";
const WAIT: Duration = Duration::from_secs(20);

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let a = p1_relational::scratch()?;
    let b = p1_relational::scratch()?;
    block_on(transfer(
        p1_relational::sqlite(a.path()),
        p1_relational::sqlite(b.path()),
    ))?;
    a.close()?;
    b.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(async {
        let first = p1_relational::isolated_postgres("lifetime_export").await?;
        let last = p1_relational::isolated_postgres("lifetime_import").await?;
        #[cfg(feature = "sqlite")]
        {
            let a = p1_relational::scratch()?;
            let b = p1_relational::scratch()?;
            transfer(first, p1_relational::sqlite(a.path())).await?;
            transfer(p1_relational::sqlite(b.path()), last).await?;
            a.close()?;
            b.close()?;
        }
        #[cfg(not(feature = "sqlite"))]
        transfer(first, last).await?;
        Ok(())
    })
}

fn work() -> kor_data::Reaction<Country> {
    kor_data::while_matching("refresh", Country::rule(|c| c.code == "BR"))
}

fn country() -> Country {
    Country {
        code: "BR".into(),
        name: "Brasil".into(),
    }
}

async fn host(db: &Database, expected: SchemaChange) -> Test<App> {
    let table = db.named_table::<Country>(TABLE)?.with(work())?;
    assert_eq!(table.ensure().await?, expected);
    Ok(App::builder().store(table).build()?)
}

async fn revision(db: &Database) -> Test<i64> {
    let rows = db
        .run(|s| s.query("SELECT __kor_revision FROM moving_countries", &[]))
        .await?;
    assert_eq!(rows.len(), 1);
    let [Value::I64(n)] = rows[0].as_slice() else {
        panic!("expected one integer revision")
    };
    Ok(*n)
}

async fn transfer(source: Database, destination: Database) -> Test {
    let old = host(&source, SchemaChange::Created).await?;
    let mut row = old.scope(country().save()).await??;
    for n in 0..5 {
        row.name = format!("Version {n}");
        old.scope(row.save()).await??;
    }
    let high = revision(&source).await?;
    assert!(high > 1);

    // Pause the first destination open, after the initial source inventory.
    // The last delete must commit before retirement can begin.
    let (opened, ready) = mpsc::channel();
    let signal = Mutex::new(Some(opened));
    let observed = destination.clone().wrap_sessions(move |real| {
        if let Some(opened) = signal.lock().unwrap().take() {
            let (release, wait) = mpsc::channel();
            opened.send(release).unwrap();
            wait.recv_timeout(WAIT).unwrap();
        }
        Observed(real)
    });
    let plan = source
        .handoff_to(&observed)
        .include(source.named_table::<Country>(TABLE)?.with(work())?)?;
    let worker = std::thread::spawn(move || block_on(plan.transfer()));
    let release = ready.recv_timeout(WAIT)?;
    let deleted = old.scope(row.delete()).await;
    release.send(())?;
    let moved = worker.join().unwrap();
    deleted??;
    moved?;

    // No surviving row can tell the destination which revisions were used.
    let next = host(&destination, SchemaChange::Unchanged).await?;
    assert!(next.scope(Country::find("BR")).await??.is_none());
    let denied = old.scope(country().save()).await?.err().unwrap();
    assert!(matches!(denied.reason, SaveError::Incompatible));
    next.scope(country().upsert()).await??;
    assert!(
        revision(&destination).await? > high,
        "handoff reused a retired revision"
    );
    Ok(())
}

// Every statement runs on the actual destination connection.
struct Observed(Box<dyn Session>);

impl Session for Observed {
    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error> {
        self.0.execute(sql, params)
    }

    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
        self.0.query(sql, params)
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, Error> {
        self.0.columns(table)
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, Error> {
        self.0.unique_keys(table)
    }
}
