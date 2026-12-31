#![forbid(unsafe_code)]
#![cfg(all(feature = "storage", feature = "postgres"))]

use futures_executor::block_on;
use kor::App;
use kor_data::{Manage, Record};
use kor_data_relational::{Database, Error, Value};
use p2_placement::{Document, DocumentId};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

type Test = Result<(), Box<dyn std::error::Error>>;
const WAIT: Duration = Duration::from_secs(20);

#[test]
fn cleanup_sees_the_final_commit_after_a_writer_loses_its_file_guard() -> Test {
    let dir = p1_relational::scratch()?;
    let db = block_on(p1_relational::isolated_postgres("drain_blobs"))?.with_legacy_tenants();
    let library = block_on(kor_storage_file::open(dir.path()))?;
    let documents = || {
        db.named_table::<Document>("drain_docs")?
            .external(|d| d.content, library.clone())
    };
    let cleaner = documents()?;
    block_on(cleaner.ensure())?;
    let app = App::builder().store(documents()?).build()?;

    // The original, genuinely published version is eligible for removal
    // until the second owner's transaction becomes visible.
    let first = Document {
        id: DocumentId::fresh(),
        title: "First".into(),
        content: b"original".as_slice().into(),
    };
    let mut saved = block_on(app.scope(first.save()))??;
    let original = saved.content.version();
    saved.content = b"replacement".as_slice().into();
    block_on(app.scope(saved.save()))??;

    // Model the server side of a last write after its client has gone away.
    // PostgreSQL still owns the shared writer lock. No file guard remains.
    let second = DocumentId::fresh();
    let (ready, started) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let writer = db.clone();
    let writing = thread::spawn(move || {
        block_on(writer.transaction(move |s| {
            let rows = s.query(
                "SELECT pg_backend_pid()::bigint FROM __kor_writers WHERE model='drain_docs' FOR SHARE",
                &[],
            )?;
            let [Value::I64(pid)] = rows[0].as_slice() else { panic!("missing writer PID") };
            let inserted = s.execute(
                "INSERT INTO drain_docs (__kor_tenant, __kor_revision, id, title, content)
                 VALUES (0, 1, $1, 'Second', $2)",
                &[Value::Uuid(second.0.as_u128()), Value::Uuid(original.as_u128())],
            )?;
            assert_eq!(inserted, 1);
            ready.send(*pid).unwrap();
            wait.recv_timeout(WAIT).map_err(|_| Error::Busy)
        }))
    });
    let pid = started.recv_timeout(WAIT)?;
    let (done, finished) = mpsc::channel();
    let cleaning = thread::spawn(move || {
        let result = block_on(cleaner.reclaim());
        let _ = done.send(());
        result
    });
    let blocked = block_on(wait_for_lock(&db, pid, finished));
    release.send(())?;
    writing.join().unwrap()?;
    let removed = cleaning.join().unwrap()?;
    assert!(blocked?, "cleanup did not wait for the uncommitted writer");
    assert_eq!(removed, 0);

    let first = block_on(app.scope(Document::require(saved.id)))??;
    let survivor = block_on(app.scope(Document::require(second)))??;
    assert_eq!(&*block_on(first.content.open())?, b"replacement");
    assert_eq!(survivor.content.version(), original);
    assert_eq!(&*block_on(survivor.content.open())?, b"original");
    assert_eq!(block_on(documents()?.reclaim())?, 0);
    dir.close()?;
    Ok(())
}

async fn wait_for_lock(db: &Database, writer: i64, finished: Receiver<()>) -> Result<bool, Error> {
    // A third session observes the actual database wait. The deadline only
    // bounds a broken test. No delay or lack of progress counts as evidence.
    db.run(move |s| {
        let start = Instant::now();
        while start.elapsed() < WAIT && finished.try_recv().is_err() {
            let rows = s.query(
                "SELECT EXISTS (SELECT 1 FROM pg_catalog.pg_locks
                 WHERE NOT granted AND $1 = ANY(pg_catalog.pg_blocking_pids(pid)))",
                &[Value::I64(writer)],
            )?;
            if rows == [vec![Value::Bool(true)]] {
                return Ok(true);
            }
            thread::yield_now();
        }
        Ok(false)
    })
    .await
}
