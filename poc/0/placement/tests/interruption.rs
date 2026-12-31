#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]
#![cfg(feature = "storage")]

use futures_executor::block_on;
use kor::App;
use kor_data::{Error as SaveError, Manage, Record};
use kor_data_relational::{Column, Database, Error, Session, Table, Value};
use p2_placement::{Document, DocumentId};
use std::env;
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::time::Instant;

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
const ORIGINAL: &[u8] = b"original\x00\xff";
const REPLACEMENT: &[u8] = b"proposed\xff\x00";
const COMMITTED: &[u8] = b"committed\x00";
const UNCONFIRMED: &[u8] = b"no reply\xff";

#[test]
fn interrupted_publication() -> Test {
    if let Some(root) = env::var_os("KOR_INTERRUPTION_ROOT") {
        let root = PathBuf::from(root);
        let engine = env::var("KOR_INTERRUPTION_ENGINE")?;
        let db = match engine.as_str() {
            #[cfg(feature = "sqlite")]
            "sqlite" => p1_relational::sqlite(&root),
            #[cfg(feature = "postgres")]
            "postgres" => p1_relational::postgres(),
            _ => panic!("unknown database"),
        };
        let phase = env::var("KOR_INTERRUPTION_PHASE")?;
        return block_on(run(db, &root.join("files"), &phase));
    }

    #[cfg(feature = "sqlite")]
    restart("sqlite")?;
    #[cfg(feature = "postgres")]
    restart("postgres")?;
    Ok(())
}

fn restart(engine: &str) -> Test {
    let home = p1_relational::scratch()?;
    for (phase, expected) in [
        ("create", 0),
        ("prepared", 41),
        ("recover-preparation", 0),
        ("inline", 42),
        ("recover-inline", 0),
        ("committed", 43),
        ("recover-commit", 0),
        ("lost-reply", 0),
        ("verify", 0),
    ] {
        let status = Command::new(env::current_exe()?)
            .args(["--exact", "interrupted_publication", "--nocapture"])
            .env("KOR_INTERRUPTION_ROOT", home.path())
            .env("KOR_INTERRUPTION_ENGINE", engine)
            .env("KOR_INTERRUPTION_PHASE", phase)
            .status()?;
        assert_eq!(status.code(), Some(expected), "{engine} {phase}");
    }
    home.close()?;
    Ok(())
}

fn id(n: u128) -> DocumentId {
    DocumentId(linqr::Uuid::from_u128(n))
}

fn draft(n: u128, title: &str, bytes: &[u8]) -> Document {
    Document {
        id: id(n),
        title: title.into(),
        content: bytes.into(),
    }
}

fn host(table: Table<Document>) -> Test<App> {
    Ok(App::builder().store(table).build()?)
}

async fn archive(db: &Database, directory: &Path) -> Test<Table<Document>> {
    Ok(db
        .named_table::<Document>("interrupt_docs")?
        .external(|d| d.content, kor_storage_file::open(directory).await?)?)
}

async fn check(app: &App, n: u128, title: &str, bytes: &[u8]) -> Test {
    let row = app.scope(Document::require(id(n))).await??;
    assert_eq!(row.title, title);
    assert_eq!(&*row.content.open().await?, bytes);
    Ok(())
}

async fn run(db: Database, directory: &Path, phase: &str) -> Test {
    let db = match phase {
        "prepared" => interrupt(db, Fault::Prepared),
        "inline" => interrupt(db, Fault::Inline),
        "committed" => interrupt(db, Fault::Committed),
        "lost-reply" => interrupt(db, Fault::LostReply),
        _ => db,
    };
    let inline = db.named_table::<Document>("rollback_docs")?;
    let external = || archive(&db, directory);
    match phase {
        "create" => {
            for table in [inline, external().await?] {
                table.ensure().await?;
                host(table)?
                    .scope(draft(1, "Original", ORIGINAL).save())
                    .await??;
            }
        }
        "prepared" | "inline" => {
            let app = host(if phase == "inline" {
                inline
            } else {
                external().await?
            })?;
            let mut row = app.scope(Document::require(id(1))).await??;
            row.title = "Uncommitted".into();
            row.content = REPLACEMENT.into();
            app.scope(row.save()).await??;
            panic!("the save returned past the interruption point");
        }
        "committed" => {
            host(external().await?)?
                .scope(draft(2, "Published", COMMITTED).save())
                .await??;
            panic!("the commit reply reached the caller");
        }
        "lost-reply" => {
            let app = host(external().await?)?;
            let result = app
                .scope(draft(3, "Unconfirmed", UNCONFIRMED).save())
                .await?;
            let refused = result.err().expect("commit reply was lost");
            assert!(matches!(refused.reason, SaveError::UnknownCommit));
            assert_eq!(&*refused.proposal.content.open().await?, UNCONFIRMED);
            let retry = app
                .scope(refused.proposal.save())
                .await?
                .err()
                .expect("duplicate key");
            assert!(matches!(retry.reason, SaveError::Conflict));
        }
        "recover-inline" => {
            check(&host(inline)?, 1, "Original", ORIGINAL).await?;
            // A surviving companion row would leak the uncommitted version.
            let rows = db
                .run(|s| s.query("SELECT payload FROM __kor_content_rollback_docs", &[]))
                .await?;
            assert_eq!(rows, [vec![Value::Bytes(ORIGINAL.to_vec())]]);
        }
        "recover-preparation" | "recover-commit" | "verify" => {
            let external = external().await?;
            let removed = external.reclaim().await?;
            assert_eq!(removed, usize::from(phase == "recover-preparation"));
            assert_eq!(external.reclaim().await?, 0);
            let app = host(external)?;
            check(&app, 1, "Original", ORIGINAL).await?;
            if phase != "recover-preparation" {
                check(&app, 2, "Published", COMMITTED).await?;
            }
            if phase == "verify" {
                check(&app, 3, "Unconfirmed", UNCONFIRMED).await?;
            }
        }
        _ => panic!("unknown phase {phase}"),
    }
    Ok(())
}

#[derive(Clone, Copy, Debug)]
enum Fault {
    Prepared,
    Inline,
    Committed,
    LostReply,
}

fn interrupt(db: Database, fault: Fault) -> Database {
    db.wrap_sessions(move |real| Interrupted {
        real,
        fault,
        began: None,
        owner_written: false,
    })
}

struct Interrupted {
    real: Box<dyn Session>,
    fault: Fault,
    began: Option<Instant>,
    owner_written: bool,
}

impl Interrupted {
    fn report(&self) {
        let duration = self.began.expect("no write transaction").elapsed();
        eprintln!("{:?}: {duration:?} since BEGIN returned", self.fault);
    }
}

impl Session for Interrupted {
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
        // Provisioning and reference inventory use their own transactions.
        // Arm COMMIT faults only after the actual document write returned a stamp.
        let owner = match self.fault {
            Fault::Prepared => r#"UPDATE "interrupt_docs" AS _old "#,
            Fault::Inline => r#"UPDATE "rollback_docs" AS _old "#,
            Fault::Committed | Fault::LostReply => r#"INSERT INTO "interrupt_docs" AS _old "#,
        };
        if !sql.starts_with(owner) || !sql.ends_with(r#" RETURNING "__kor_revision""#) {
            return self.real.query(sql, params);
        }
        if matches!(self.fault, Fault::Prepared) {
            self.report();
            process::exit(41);
        }
        let rows = self.real.query(sql, params)?;
        let revision = if matches!(self.fault, Fault::Inline) {
            2
        } else {
            1
        };
        assert_eq!(rows, [vec![Value::I64(revision)]]);
        self.owner_written = true;
        Ok(rows)
    }

    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error> {
        let changed = self.real.execute(sql, params)?;
        if sql.starts_with("BEGIN ") {
            self.began = Some(Instant::now());
        }
        if !self.owner_written {
            return Ok(changed);
        }
        if matches!(self.fault, Fault::Inline)
            && sql.starts_with(r#"INSERT INTO "__kor_content_rollback_docs" "#)
        {
            assert_eq!(changed, 1);
            assert_eq!(params.last(), Some(&Value::Bytes(REPLACEMENT.to_vec())));
            self.report();
            process::exit(42);
        }
        if sql == "COMMIT" {
            self.report();
            match self.fault {
                Fault::Committed => process::exit(43),
                Fault::LostReply => return Err(Error::Driver("lost reply after commit")),
                _ => panic!("the transaction committed before its interruption"),
            }
        }
        Ok(changed)
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, Error> {
        self.real.columns(table)
    }
    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, Error> {
        self.real.unique_keys(table)
    }
}
