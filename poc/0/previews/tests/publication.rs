#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

#[path = "../../relational/tests/support/mod.rs"]
mod support;

use kor::App;
use kor_data::{
    Error as SaveError, Manage, Outcome, Pending, Record, Tenant, rollback, transaction,
};
use kor_data_relational::{Column, Database, Error, Outbox, Session, Value};
use kor_media::{GenericImageView, RgbaImage, png};
use p6_attachments::Attachment;
use p6_previews::{prepare, work};
use std::env;
use std::path::Path;
use std::process::{self, Command};
use support::Test;

const TENANT: Tenant = Tenant(41);
const ID: i64 = 7;
const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const LOST: i32 = 71;
const ROLLED_BACK: i32 = 72;

fn screenshot(color: [u8; 4]) -> Vec<u8> {
    let pixels = RgbaImage::from_raw(640, 320, color.repeat(640 * 320)).unwrap();
    png::encode(&pixels.into()).unwrap()
}

#[test]
fn child() -> Test {
    support::run(participant)
}

async fn participant(db: Database, dir: &Path, role: &str) -> Test {
    let db = db.with_legacy_tenants();
    let fault = env::var("KOR_PREVIEW_FAULT").ok();
    let db = match fault.as_deref() {
        Some("create" | "publish" | "replace") => db.wrap_sessions(Interrupt),
        _ => db,
    };
    let files = db
        .named_table::<Attachment>("preview_files")?
        .with(work())?;
    if role == "create" && fault.is_none() {
        files.ensure().await?;
    }
    let queue = files.outbox()?;
    let app = App::builder().store(files).build()?;
    app.scope(async {
        if let Some(phase) = fault {
            return interrupt(&phase).await;
        }
        match role {
            "create" => exercise_failures(&db, &queue).await?,
            "observe" => {
                support::winner(dir)?;
                check_result(&queue).await?;
            }
            _ => {
                // Each worker sees the same revision before either may publish.
                let job = pending(&queue, 4).await?;
                let prepared = prepare(job.key).await?.unwrap();
                support::ready(dir, role)?;
                let won = match prepared.publish().await {
                    Ok(()) => true,
                    Err(SaveError::Conflict) => false,
                    Err(e) => return Err(e.into()),
                };
                support::report(dir, role, won)?;
            }
        }
        Test::Ok(())
    })
    .with(TENANT)
    .await?
}

async fn pending(queue: &Outbox<Attachment>, revision: i64) -> Result<Pending<i64>, Error> {
    let [job]: [_; 1] = queue.pending().await?.try_into().unwrap();
    assert_eq!(
        job,
        Pending {
            tenant: TENANT,
            name: "preview".into(),
            key: ID,
            revision,
        }
    );
    Ok(job)
}

async fn exercise_failures(db: &Database, queue: &Outbox<Attachment>) -> Test {
    // The new process inherits this worker's database, home and tenant.
    let crash = |phase: &str, code| -> Test {
        let status = Command::new(env::current_exe()?)
            .args(["--exact", "child", "--nocapture"])
            .env("KOR_PREVIEW_FAULT", phase)
            .status()?;
        assert_eq!(status.code(), Some(code), "{phase}");
        Ok(())
    };
    crash("create", ROLLED_BACK)?;
    assert!(Attachment::find(ID).await?.is_none());
    assert!(queue.pending().await?.is_empty());
    assert_blobs(db, 0).await?;

    let original = Attachment::new(ID, "screen.png", screenshot(RED));
    original.save().await?;
    // A matching ID and image number in a different table cannot authorize publication.
    let copy = db.named_table::<Attachment>("other_files")?.with(work())?;
    copy.ensure().await?;
    let other = App::builder().store(copy).build()?;
    other.scope(original.save()).with(TENANT).await??;
    let preview = prepare(ID).await?.unwrap();
    let refused = other.scope(preview.publish()).with(TENANT).await?;
    assert!(matches!(refused, Err(SaveError::RouteChanged)));
    assert!(
        !other
            .scope(Attachment::require(ID))
            .with(TENANT)
            .await??
            .ready
    );
    // In a caller transaction the image, permission and request roll back together.
    let cancelled: Outcome<()> = transaction(async {
        let mut edit = Attachment::require(ID).await?;
        edit.allowed = false;
        edit.replace(screenshot(BLUE));
        edit.save().await?;
        let staged = Attachment::require(ID).await?;
        assert!(!staged.allowed);
        assert_eq!(staged.content.version(), edit.content.version());
        rollback("cancel replacement")
    })
    .await?;
    assert_eq!(cancelled, Outcome::RolledBack("cancel replacement".into()));
    pending(queue, 1).await?;
    assert_eq!(
        Attachment::require(ID).await?.content.version(),
        original.content.version()
    );
    assert_blobs(db, 2).await?;

    for (phase, code) in [
        ("render", LOST),
        ("publish", ROLLED_BACK),
        ("replace", ROLLED_BACK),
    ] {
        crash(phase, code)?;
        pending(queue, 1).await?;
        let old = Attachment::require(ID).await?;
        assert_eq!(&*old.content.open().await?, screenshot(RED));
        assert!(!old.ready && old.preview.open().await?.is_empty());
        assert_blobs(db, 2).await?;
    }

    let stale = prepare(ID).await?.unwrap();
    let mut edit = Attachment::require(ID).await?;
    edit.replace(screenshot(BLUE));
    edit.save().await?;
    assert!(matches!(stale.publish().await, Err(SaveError::Conflict)));
    pending(queue, 2).await?;

    let prohibited = prepare(ID).await?.unwrap();
    edit.allowed = false;
    edit.save().await?;
    assert!(queue.pending().await?.is_empty());
    assert!(prepare(ID).await?.is_none());
    assert!(matches!(
        prohibited.publish().await,
        Err(SaveError::Conflict)
    ));
    edit.allowed = true;
    edit.save().await?;
    pending(queue, 4).await?;
    Ok(())
}

async fn assert_blobs(db: &Database, count: i64) -> Test {
    let rows = db
        .run(|s| s.query("SELECT count(*) FROM __kor_content_preview_files", &[]))
        .await?;
    assert_eq!(rows, [vec![Value::I64(count)]]);
    Ok(())
}

async fn check_result(queue: &Outbox<Attachment>) -> Test {
    assert!(queue.pending().await?.is_empty());
    assert!(prepare(ID).await?.is_none());
    let mut file = Attachment::require(ID).await?;
    assert!(file.ready);
    assert_eq!(&*file.content.open().await?, screenshot(BLUE));
    let preview = png::decode(&file.preview.open().await?)?;
    assert_eq!(preview.dimensions(), (320, 160));
    assert_eq!(preview.as_bytes(), BLUE.repeat(320 * 160));

    // Replacing an already published image clears the thumbnail in the same edit.
    file.replace(screenshot(RED));
    file.save().await?;
    pending(queue, 6).await?;
    let mut current = Attachment::require(ID).await?;
    assert!(!current.ready && current.preview.open().await?.is_empty());

    // Publishing a prepared image must preserve a note added while it rendered.
    let prepared = prepare(ID).await?.unwrap();
    current.note = "New note".into();
    current.save().await?;
    pending(queue, 7).await?;
    prepared.publish().await?;
    assert!(queue.pending().await?.is_empty());
    let mut file = Attachment::require(ID).await?;
    assert_eq!(file.note, "New note");
    assert!(file.ready);

    // A failed decode must leave the obligation intact for a later repair.
    file.replace(b"broken");
    file.save().await?;
    assert!(
        matches!(prepare(ID).await, Err(SaveError::Provider(e)) if e.is::<kor_media::ImageError>())
    );
    pending(queue, 9).await?;
    Ok(())
}

async fn interrupt(phase: &str) -> Test {
    match phase {
        "create" => {
            Attachment::new(ID, "screen.png", screenshot(RED))
                .save()
                .await?;
        }
        "render" => {
            let _prepared = prepare(ID).await?.unwrap();
            process::exit(LOST);
        }
        "publish" => prepare(ID).await?.unwrap().publish().await?,
        "replace" => {
            let mut file = Attachment::require(ID).await?;
            file.replace(screenshot(BLUE));
            file.save().await?;
        }
        _ => unreachable!(),
    }
    panic!("expected a process exit in {phase}")
}

// Exit after the database changed both the owner and the request, before commit.
struct Interrupt(Box<dyn Session>);

impl Session for Interrupt {
    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error> {
        let changed = self.0.execute(sql, params)?;
        if sql.contains(r#""__kor_work_preview_files""#) {
            let expected = match env::var("KOR_PREVIEW_FAULT").unwrap().as_str() {
                "create" => "INSERT INTO ",
                "replace" => "UPDATE ",
                "publish" => "DELETE FROM ",
                _ => unreachable!(),
            };
            assert!(sql.starts_with(expected));
            assert_eq!(changed, 1);
            process::exit(ROLLED_BACK);
        }
        Ok(changed)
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
