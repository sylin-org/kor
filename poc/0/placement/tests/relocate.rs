#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]
#![cfg(feature = "storage")]

use futures_executor::block_on;
use kor::App;
use kor_data::{Error as SaveError, Manage, Pending, Record, on_enter};
use kor_data_relational::{Column, Database, Error, Session, Table, Value};
use kor_storage::{Library, Version};
use linqr::{Queryable, Uuid};
use p2_placement::{Document, DocumentId};
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::time::Instant;
use std::{env, fs, thread};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
const TABLE: &str = "relocation_docs";
const READY: DocumentId = DocumentId(Uuid::from_u128(1));
const DRAFT: DocumentId = DocumentId(Uuid::from_u128(2));
const CONTENT: [(DocumentId, &[u8]); 2] = [(READY, b"ready\x00\xff"), (DRAFT, b"draft\xff\x00")];

#[test]
fn relocation_preserves_observations_and_work() -> Test {
    if let Some(root) = env::var_os("KOR_RELOCATION_ROOT") {
        let root = PathBuf::from(root);
        let db = match env::var("KOR_RELOCATION_ENGINE")?.as_str() {
            #[cfg(feature = "sqlite")]
            "sqlite" => p1_relational::sqlite(&root),
            #[cfg(feature = "postgres")]
            "postgres" => p1_relational::postgres(),
            _ => panic!("unknown database"),
        };
        return block_on(run(db, &root, &env::var("KOR_RELOCATION_PHASE")?));
    }
    #[cfg(feature = "sqlite")]
    restart("sqlite")?;
    #[cfg(feature = "postgres")]
    restart("postgres")?;
    Ok(())
}

fn restart(engine: &str) -> Test {
    let home = p1_relational::scratch()?;
    for (phase, exit) in [
        ("create", 0),
        ("before-files", 44),
        ("recover-before-files", 0),
        ("partial-files", 46),
        ("recover-before-files", 0),
        ("compete", 0),
        ("recover-edit", 0),
        ("after-files", 45),
        ("recover-files", 0),
        ("before-inline", 44),
        ("recover-files", 0),
        ("partial-inline", 46),
        ("recover-files", 0),
        ("after-inline", 45),
        ("recover-inline", 0),
        ("round-trip", 0),
    ] {
        let status = Command::new(env::current_exe()?)
            .args([
                "--exact",
                "relocation_preserves_observations_and_work",
                "--nocapture",
            ])
            .env("KOR_RELOCATION_ROOT", home.path())
            .env("KOR_RELOCATION_ENGINE", engine)
            .env("KOR_RELOCATION_PHASE", phase)
            .status()?;
        assert_eq!(status.code(), Some(exit), "{engine} {phase}");
    }
    home.close()?;
    Ok(())
}

fn documents(db: &Database) -> Result<Table<Document>, Error> {
    db.named_table::<Document>(TABLE)?
        .with(on_enter("publish", Document::rule(|d| d.title == "Ready")))
}

fn host(table: Table<Document>) -> Test<App> {
    Ok(App::builder().store(table).build()?)
}

async fn run(db: Database, root: &Path, phase: &str) -> Test {
    let files = kor_storage_file::open(root.join("files")).await?;
    let version_log = root.join("versions");
    let fault = match phase {
        "before-files" | "before-inline" => Some(Fault::Before),
        "partial-files" | "partial-inline" => Some(Fault::Partial),
        "after-files" | "after-inline" => Some(Fault::After),
        "compete" => Some(Fault::Edit(db.clone(), files.clone())),
        _ => None,
    };
    let db = if let Some(fault) = fault {
        db.wrap_sessions(move |real| Switch {
            real,
            fault: fault.clone(),
            switched: false,
            started: None,
        })
    } else {
        db
    };
    let inline = documents(&db)?;
    let external = documents(&db)?.external(|d| d.content, files.clone())?;
    match phase {
        "create" => {
            inline.ensure().await?;
            // An unsupported partition must never maintain the base table.
            let app = host(documents(&db)?)?;
            app.scope(kor_data::partition("archive").scope(async {
                assert_eq!(inline.relocate_to(&external).await, Err(Error::Unsupported));
                assert_eq!(external.reclaim().await, Err(Error::Unsupported));
                assert!(matches!(inline.outbox(), Err(Error::Unsupported)));
                Test::Ok(())
            }))
            .await???;
            let mut versions = Vec::new();
            for (id, bytes) in CONTENT {
                let row = Document {
                    id,
                    title: if id == READY { "Ready" } else { "Draft" }.into(),
                    content: bytes.into(),
                };
                let saved = app.scope(row.save()).await??;
                versions.extend(saved.content.version().to_bytes());
            }
            fs::write(version_log, versions)?;
        }
        "compete" => {
            // A title-only edit changes neither the reference nor its bytes.
            assert_eq!(inline.relocate_to(&external).await?, 2);
        }
        "before-files" | "partial-files" | "after-files" => {
            inline.relocate_to(&external).await?;
            panic!("the storage switch was not interrupted");
        }
        "before-inline" | "partial-inline" | "after-inline" => {
            external.relocate_to(&inline).await?;
            panic!("the inline switch was not interrupted");
        }
        "recover-edit" => {
            let reopened = documents(&db)?.external(|d| d.content, files.clone())?;
            check(&db, reopened, &version_log, true).await?;
            assert_eq!(external.relocate_to(&inline).await?, 2);
            cleanup(&inline, &files).await?;
            check(&db, inline, &version_log, true).await?;
        }
        "recover-before-files" | "recover-inline" => {
            assert_eq!(external.ensure().await, Err(Error::Incompatible));
            cleanup(&inline, &files).await?;
            check(&db, inline, &version_log, phase != "recover-before-files").await?;
        }
        "recover-files" => {
            assert_eq!(inline.ensure().await, Err(Error::Incompatible));
            assert_eq!(
                external.reclaim_from(&files).await,
                Err(Error::Incompatible)
            );
            assert_eq!(external.reclaim().await?, 0);
            check(&db, external, &version_log, true).await?;
        }
        "round-trip" => {
            let no_work = db
                .named_table::<Document>(TABLE)?
                .external(|d| d.content, files.clone())?;
            assert_eq!(inline.relocate_to(&no_work).await, Err(Error::Incompatible));
            assert_eq!(inline.reclaim_from(&files).await?, 0);
            assert_eq!(inline.relocate_to(&external).await?, 2);
            let app = host(documents(&db)?.external(|d| d.content, files.clone())?)?;
            let observed = app.scope(Document::get(READY).require()).await??;
            assert_eq!(external.relocate_to(&inline).await?, 2);
            cleanup(&inline, &files).await?;
            match observed.content.open().await {
                Ok(bytes) => assert_eq!(&*bytes, CONTENT[0].1),
                Err(SaveError::RouteChanged) => (),
                Err(e) => return Err(e.into()),
            }
            check(&db, inline, &version_log, true).await?;
        }
        _ => panic!("unknown phase {phase}"),
    }
    Ok(())
}

async fn cleanup(active: &Table<Document>, previous: &Library) -> Test {
    assert_eq!(active.reclaim_from(previous).await?, 2);
    assert_eq!(active.reclaim_from(previous).await?, 0);
    Ok(())
}

async fn check(db: &Database, table: Table<Document>, version_log: &Path, edited: bool) -> Test {
    table.ensure().await?;
    let rows = db
        .run(|s| {
            s.query(
                "SELECT __kor_revision FROM relocation_docs ORDER BY id",
                &[],
            )
        })
        .await?;
    assert_eq!(
        rows,
        [
            vec![Value::I64(1)],
            vec![Value::I64(if edited { 2 } else { 1 })]
        ]
    );
    assert_eq!(
        table.outbox()?.pending().await?,
        [Pending {
            key: READY,
            revision: 1,
            name: "publish".into(),
        }]
    );
    let app = host(table)?;
    let mut versions = Vec::new();
    for (id, bytes) in CONTENT {
        let row = app.scope(Document::get(id).require()).await??;
        let title = if id == READY {
            "Ready"
        } else if edited {
            "Revised"
        } else {
            "Draft"
        };
        assert_eq!(row.title, title);
        assert_eq!(&*row.content.open().await?, bytes);
        versions.extend(row.content.version().to_bytes());
    }
    assert_eq!(versions, fs::read(version_log)?);
    Ok(())
}

// At the boundary immediately before the write transaction, read the two
// prepared versions through Storage. An independent host then changes only a
// title. Comparing content versions alone cannot catch this intervening save.
async fn competing_edit(db: Database, files: Library) -> Test {
    let rows = db
        .run(|s| {
            s.query(
                "SELECT namespace FROM __kor_writers WHERE model='relocation_docs'",
                &[],
            )
        })
        .await?;
    let owner = match &rows[0][0] {
        Value::Uuid(n) => *n,
        Value::Bytes(bytes) => u128::from_be_bytes(bytes.as_slice().try_into()?),
        _ => panic!("missing document namespace"),
    };
    let prepared = files.access(owner).await?;
    let app = host(documents(&db)?)?;
    for (id, bytes) in CONTENT {
        let mut row = app.scope(Document::get(id).require()).await??;
        let version = Version(row.content.version().as_u128());
        assert_eq!(prepared.read(version).await?, bytes);
        if id == DRAFT {
            row.title = "Revised".into();
            app.scope(row.save()).await??;
        }
    }
    Ok(())
}

#[derive(Clone)]
enum Fault {
    Before,
    Partial,
    After,
    Edit(Database, Library),
}

struct Switch {
    real: Box<dyn Session>,
    fault: Fault,
    switched: bool,
    started: Option<Instant>,
}

impl Switch {
    fn report(&self) {
        let elapsed = self.started.expect("missing switch transaction").elapsed();
        eprintln!("Switch transaction elapsed {elapsed:?}");
    }
}

impl Session for Switch {
    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error> {
        let begin = matches!(
            sql,
            "BEGIN IMMEDIATE" | "BEGIN ISOLATION LEVEL READ COMMITTED"
        );
        if begin && let Fault::Edit(db, library) = self.fault.clone() {
            // Join before beginning the real switch. No timing assumptions.
            thread::spawn(move || block_on(competing_edit(db, library)).unwrap())
                .join()
                .unwrap();
        }
        let switch = sql.starts_with("UPDATE __kor_writers SET required=")
            && matches!(params.get(1), Some(Value::Text(name)) if name == TABLE);
        if switch && matches!(self.fault, Fault::Before) {
            self.report();
            process::exit(44);
        }
        let changed = self.real.execute(sql, params)?;
        if begin {
            self.started = Some(Instant::now());
        }
        if switch {
            assert_eq!(changed, 1);
            self.switched = true;
        }
        // At this point the registry and only one version have changed.
        // A restart must find both versions under the original binding.
        if self.switched
            && matches!(self.fault, Fault::Partial)
            && sql.starts_with(r#"UPDATE "__kor_content_relocation_docs" SET library="#)
        {
            assert_eq!(changed, 1);
            self.report();
            process::exit(46);
        }
        if self.switched && sql == "COMMIT" && matches!(self.fault, Fault::After) {
            self.report();
            process::exit(45);
        }
        Ok(changed)
    }

    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
        self.real.query(sql, params)
    }
    fn columns(&mut self, table: &str) -> Result<Vec<Column>, Error> {
        self.real.columns(table)
    }
    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, Error> {
        self.real.unique_keys(table)
    }
}
