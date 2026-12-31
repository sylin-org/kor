#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]
#![cfg(feature = "storage")]

use futures_executor::block_on;
use kor::{App, RetryIds};
use kor_data::{Blob, Error as DataError, Manage, Record, Tenant};
use kor_data_relational::{Column, Database, Dialect, Error, Session, Table, Value};
use kor_storage::Version;
use p2_placement::{Document, DocumentId};
use std::path::Path;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
const TABLE: &str = "reclaim_docs";
const EAST: Tenant = Tenant(7);
const WEST: Tenant = Tenant(8);
const WAIT: Duration = Duration::from_secs(20);

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(exercise(
        p1_relational::sqlite(dir.path()).with_legacy_tenants(),
        &dir.path().join("files"),
    ))?;
    dir.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    let dir = p1_relational::scratch()?;
    let db = block_on(p1_relational::isolated_postgres("reclaim"))?.with_legacy_tenants();
    block_on(exercise(db, dir.path()))?;
    dir.close()?;
    Ok(())
}

async fn exercise(db: Database, files: &Path) -> Test {
    shared(&db, files).await?;
    isolation(&db, files).await?;
    publishing(&db, files).await
}

async fn table(db: &Database, files: &Path, name: &str) -> Test<Table<Document>> {
    let library = kor_storage_file::open(files).await?;
    let table = db
        .named_table::<Document>(name)?
        .external(|d| d.content, library)?;
    table.ensure().await?;
    Ok(table)
}

async fn host(db: &Database, files: &Path, name: &str) -> Test<App> {
    Ok(App::builder()
        .store(table(db, files, name).await?)
        .build()?)
}

fn document(content: Blob) -> Document {
    Document {
        id: DocumentId::fresh(),
        title: "Notes".into(),
        content,
    }
}

async fn attempt(app: &App, ids: &RetryIds, bytes: &[u8]) -> Test<Blob> {
    Ok(app
        .scope(async { Blob::from(bytes) })
        .with(ids.attempt())
        .await?)
}

async fn retired(blob: &Blob) {
    assert!(matches!(blob.open().await, Err(DataError::Unavailable)));
}

// P1 has no managed delete. Remove only the owner to exercise actual collection.
async fn remove(db: &Database, tenant: Tenant, id: DocumentId) -> Test {
    let key = id.0.as_u128();
    let (sql, id) = match db.dialect() {
        Dialect::Postgres => (
            "DELETE FROM reclaim_docs WHERE __kor_tenant=$1 AND id=$2",
            Value::Uuid(key),
        ),
        Dialect::SqliteHeadless => (
            "DELETE FROM reclaim_docs WHERE __kor_tenant=?1 AND id=?2",
            Value::Bytes(key.to_be_bytes().to_vec()),
        ),
        _ => unreachable!(),
    };
    let removed = db
        .transaction(move |s| s.execute(sql, &[Value::I64(tenant.0), id]))
        .await?;
    assert_eq!(removed, 1);
    Ok(())
}

async fn shared(db: &Database, files: &Path) -> Test {
    let app = host(db, files, TABLE).await?;
    let ids = RetryIds::default();
    let content = attempt(&app, &ids, b"first").await?;
    let first = app.scope(document(content).save()).with(EAST).await??.id;
    let observed = app.scope(Document::require(first)).with(EAST).await??;
    let second = app
        .scope(document(observed.content.clone()).save())
        .with(EAST)
        .await??
        .id;
    drop(app);

    let cleaner = table(db, files, TABLE).await?;
    remove(db, EAST, first).await?;
    assert_eq!(cleaner.reclaim().await?, 0);
    let reopened = host(db, files, TABLE).await?;
    let survivor = reopened
        .scope(Document::require(second))
        .with(EAST)
        .await??;
    assert_eq!(survivor.content.version(), observed.content.version());
    assert_eq!(&*survivor.content.open().await?, b"first");
    remove(db, EAST, second).await?;
    assert_eq!(cleaner.reclaim().await?, 1);
    assert_eq!(table(db, files, TABLE).await?.reclaim().await?, 0);
    retired(&observed.content).await;

    let replay = attempt(&reopened, &ids, b"other").await?;
    assert_eq!(replay.version(), observed.content.version());
    let refused = reopened
        .scope(document(replay).save())
        .with(EAST)
        .await?
        .err()
        .unwrap();
    assert!(matches!(refused.reason, DataError::Conflict));
    retired(&observed.content).await;
    retired(&survivor.content).await;
    // The candidate published before the rejected write is also reclaimable.
    assert_eq!(cleaner.reclaim().await?, 1);
    assert_eq!(cleaner.reclaim().await?, 0);
    Ok(())
}

async fn isolation(db: &Database, files: &Path) -> Test {
    let app = host(db, files, TABLE).await?;
    let archive = host(db, files, "archive_docs").await?;
    let ids = RetryIds::default();
    let shared = attempt(&app, &ids, b"shared").await?;
    let other = attempt(&archive, &ids, b"remote").await?;
    assert_eq!(shared.version(), other.version());
    let version = Version(shared.version().as_u128());
    let public = kor_storage_file::open(files).await?;
    public.publish(version, &b"public"[..]).await?;
    let archived = archive.scope(document(other).save()).with(EAST).await??.id;
    let id = DocumentId::fresh();
    for tenant in [EAST, WEST] {
        let row = Document {
            id,
            title: "Shared".into(),
            content: shared.clone(),
        };
        app.scope(row.save()).with(tenant).await??;
    }
    let east = app.scope(Document::require(id)).with(EAST).await??;
    drop(archive);
    let cleaner = table(db, files, TABLE).await?;
    remove(db, EAST, id).await?;
    assert_eq!(cleaner.reclaim().await?, 0);
    // The bytes are still live in WEST. EAST can no longer attach them.
    retired(&east.content).await;
    let stale = document(east.content.clone());
    let rejected = stale.id;
    let refused = app.scope(stale.save()).with(EAST).await?.err().unwrap();
    assert!(matches!(refused.reason, DataError::Incompatible));
    assert!(
        app.scope(Document::find(rejected))
            .with(EAST)
            .await??
            .is_none()
    );
    drop(app);
    let west = host(db, files, TABLE)
        .await?
        .scope(Document::require(id))
        .with(WEST)
        .await??;
    assert_eq!(&*west.content.open().await?, b"shared");
    remove(db, WEST, id).await?;
    assert_eq!(cleaner.reclaim().await?, 1);
    let other = host(db, files, "archive_docs")
        .await?
        .scope(Document::require(archived))
        .with(EAST)
        .await??;
    assert_eq!(&*other.content.open().await?, b"remote");
    assert_eq!(public.read(version).await?, b"public");
    Ok(())
}

async fn publishing(db: &Database, files: &Path) -> Test {
    let cleaner = table(db, files, TABLE).await?;
    let (pause, paused) = mpsc::channel();
    let writer = db.clone().wrap_sessions(move |real| Paused {
        real,
        pause: pause.clone(),
    });
    // The cleaner already provisioned this table. Stop the actual writer
    // before BEGIN so SQLite's lock cannot hide a missing storage guard.
    let table = writer
        .named_table::<Document>(TABLE)?
        .external(|d| d.content, kor_storage_file::open(files).await?)?;
    let app = App::builder().store(table).build()?;
    let save = std::thread::spawn(move || {
        let row = document(Blob::from(&b"pending"[..]));
        block_on(app.scope(row.save())).unwrap().unwrap().id
    });
    let resume = paused.recv_timeout(WAIT)?;
    let result = cleaner.reclaim().await;
    resume.send(())?;
    let id = save.join().unwrap();
    assert_eq!(result, Err(Error::Busy));
    assert_eq!(cleaner.reclaim().await?, 0);
    let row = host(db, files, TABLE)
        .await?
        .scope(Document::require(id))
        .await??;
    assert_eq!(&*row.content.open().await?, b"pending");
    Ok(())
}

struct Paused {
    real: Box<dyn Session>,
    pause: Sender<Sender<()>>,
}

impl Session for Paused {
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
        self.real.query(sql, params)
    }

    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error> {
        if sql.starts_with("BEGIN ") {
            let (resume, wait) = mpsc::channel();
            self.pause.send(resume).unwrap();
            wait.recv_timeout(WAIT).unwrap();
        }
        self.real.execute(sql, params)
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, Error> {
        self.real.columns(table)
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, Error> {
        self.real.unique_keys(table)
    }
}
