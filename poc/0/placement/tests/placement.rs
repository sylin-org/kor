#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

mod observe;

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Record, Tenant, transaction};
use kor_data_relational::{Database, Table};
use linqr::FirstRow;
use observe::Reads;
use p2_placement::{Document, DocumentId};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

type Test = Result<(), Box<dyn std::error::Error>>;
const ORIGINAL: &[u8] = b"original\0\xff";
const REPLACEMENT: &[u8] = b"replaced\xff\0";
const TENANT: Tenant = Tenant(19);

#[test]
fn restart() -> Test {
    if let Some(root) = env::var_os("KOR_PLACEMENT_DIR") {
        let root = PathBuf::from(root);
        let phase = env::var("KOR_PLACEMENT_PHASE")?;
        #[cfg(feature = "sqlite")]
        block_on(run(
            &phase,
            p1_relational::sqlite(&root).with_legacy_tenants(),
            &root.join("sqlite"),
        ))?;
        #[cfg(feature = "postgres")]
        block_on(run(
            &phase,
            p1_relational::postgres().with_legacy_tenants(),
            &root.join("postgres"),
        ))?;
        fs::write(root.join(phase), [])?;
        return Ok(());
    }

    let dir = p1_relational::scratch()?;
    for phase in ["create", "rename", "replace", "verify"] {
        let status = Command::new(env::current_exe()?)
            .args(["--exact", "restart", "--nocapture"])
            .env("KOR_PLACEMENT_DIR", dir.path())
            .env("KOR_PLACEMENT_PHASE", phase)
            .status()?;
        assert!(status.success(), "{phase} exited with {status}");
        assert!(dir.path().join(phase).is_file());
    }
    dir.close()?;
    Ok(())
}

async fn run(phase: &str, db: Database, _directory: &Path) -> Test {
    let reads = Reads::default();
    let inline = reads.database(&db).named_table::<Document>("inline_docs")?;
    exercise(phase, inline, &reads).await?;
    if phase == "verify" {
        scoped_copy(&db).await?;
    }

    #[cfg(feature = "storage")]
    {
        let mut activity = Reads::default();
        let files = activity.files(_directory).await?;
        let table = activity
            .database(&db)
            .named_table::<Document>("file_docs")?
            .external(|d| d.content, files.clone())?;
        exercise(phase, table, &activity).await?;
        if phase == "verify" {
            let external = db
                .named_table::<Document>("file_docs")?
                .external(|d| d.content, files.clone())?;
            let app = App::builder().store(external).build()?;
            let row = app
                .scope(Document::records().first())
                .with(TENANT)
                .await??
                .unwrap();
            let refused = app
                .scope(transaction(async {
                    row.save().await?;
                    Ok(())
                }))
                .with(TENANT)
                .await?;
            assert!(matches!(refused, Err(Error::SplitTransaction)));
            let other = kor_storage_file::open(_directory.join("other")).await?;
            wrong_binding(
                db.named_table::<Document>("file_docs")?
                    .external(|d| d.content, other)?,
            )
            .await?;
            wrong_binding(db.named_table::<Document>("file_docs")?).await?;
            wrong_binding(
                db.named_table::<Document>("inline_docs")?
                    .external(|d| d.content, files)?,
            )
            .await?;
        }
    }
    Ok(())
}

async fn exercise(phase: &str, table: Table<Document>, reads: &Reads) -> Test {
    if phase == "create" {
        table.ensure().await?;
    }
    let app = App::builder().store(table).build()?;
    app.scope(async {
        match phase {
            "create" => {
                let draft = new!(Document {
                    title: "Draft".into(),
                    content: ORIGINAL.into()
                });
                let requested = kor_data::Destination::<Document>::named("missing");
                let Err(refused) = requested.scope(draft.save()).await? else {
                    panic!("a named save silently used fixed placement")
                };
                assert!(matches!(
                    refused.reason,
                    Error::MissingDestination("missing")
                ));
                assert!(Document::find(refused.proposal.id).await?.is_none());
                let backup = kor_data::Destination::named("backup");
                let copy = kor_data::copy_blob!(refused.proposal, content, preferring backup);
                let Err(refused) = requested.scope(copy).await? else {
                    panic!("a named copy silently used fixed placement")
                };
                assert_eq!(
                    refused.proposal.content.destination(),
                    Some("missing"),
                    "the caller's choice must win over the contributor"
                );
                let saved = kor_data::copy_blob!(refused.proposal, content)
                    .await?
                    .save()
                    .await?;
                let duplicate = Document {
                    id: saved.id,
                    title: "Collision".into(),
                    content: REPLACEMENT.into(),
                };
                let refused = duplicate.insert().await.err().unwrap();
                assert!(matches!(refused.reason, Error::Conflict));
                assert_eq!(&*refused.proposal.content.open().await?, REPLACEMENT);
            }
            "rename" => {
                let titles: Vec<String> = Document::query(|d| d.title == "Draft")
                    .select(|d| d.title)
                    .all()
                    .await?;
                assert_eq!(titles, ["Draft"]);
                reads.expect(0);
                let draft = Document::query(|d| d.title == "Draft")
                    .first()
                    .await?
                    .unwrap();
                reads.expect(0);
                let refused = draft.delete().await.unwrap_err();
                assert!(matches!(refused.reason, Error::Incompatible));
                reads.expect(0);
                let mut draft = refused.proposal;
                draft.title = "Filed".into();
                draft.save().await?;
                reads.expect(0);
                assert_eq!(&*draft.content.open().await?, ORIGINAL);
                reads.expect(1);
            }
            "replace" => {
                let row = Document::query(|d| d.title == "Filed")
                    .first()
                    .await?
                    .unwrap();
                let mut rows = Document::find_many([row.id, DocumentId::fresh(), row.id]).await?;
                let [Some(first), None, Some(second)] = rows.as_mut_slice() else {
                    panic!("expected two independent values and one missing key");
                };
                reads.expect(0);
                first.content = b"proposal".as_slice().into();
                first.save().await?;
                let saved = Document::require(row.id).await?;
                assert_eq!(saved.content.version(), first.content.version());
                assert_eq!(second.content.version(), row.content.version());
                // A later save replaces the row. Both earlier versions remain readable.
                second.content = REPLACEMENT.into();
                second.save().await?;
                assert_eq!(&*saved.content.open().await?, b"proposal");
                assert_eq!(&*row.content.open().await?, ORIGINAL);
            }
            "verify" => {
                let rows = Document::records().all().await?;
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].title, "Filed");
                reads.expect(0);
                assert_eq!(&*rows[0].content.open().await?, REPLACEMENT);
                reads.expect(1);
            }
            _ => panic!("unknown phase {phase}"),
        }
        Test::Ok(())
    })
    .with(TENANT)
    .await?
}

#[cfg(feature = "storage")]
async fn wrong_binding(table: Table<Document>) -> Test {
    assert!(table.ensure().await.is_err());
    let app = App::builder().store(table).build()?;
    app.scope(async {
        let mut row = Document::query(|d| d.title == "Filed")
            .first()
            .await?
            .unwrap();
        assert!(matches!(row.content.open().await, Err(Error::RouteChanged)));
        row.title = "Wrong binding".into();
        assert!(row.save().await.is_err());
        Test::Ok(())
    })
    .with(TENANT)
    .await?
}

// A destination that cannot preserve the requested scope must refuse
// before the new copy opens the source's immutable bytes.
async fn scoped_copy(db: &Database) -> Test {
    struct Region;
    let reads = Reads::default();
    let original = reads.database(db).named_table::<Document>("inline_docs")?;
    let source = App::builder().store(original).build()?;
    let row = source
        .scope(Document::records().first())
        .with(TENANT)
        .await??
        .unwrap();
    let saved = source
        .scope(transaction(async {
            row.save().await?;
            Ok(())
        }))
        .with(TENANT)
        .await??;
    assert_eq!(saved, kor_data::Outcome::Committed(()));
    reads.expect(0);
    // A record store called "archive" does not declare a blob placement
    // by the same name. Changing the catalog cannot reinterpret that request.
    let archive = kor_data::Store::named("archive");
    let named = App::builder()
        .stores(kor_data::Stores::new().at(
            archive.clone(),
            std::sync::Arc::new(db.named_table::<Document>("inline_docs")?),
        ))
        .build()?;
    let destination = kor_data::Destination::<Document>::named("archive");
    let rejected = named
        .scope(
            row.content
                .copy_for::<Document>(|d| d.content, Some(&destination)),
        )
        .with(archive)
        .await?;
    assert!(matches!(rejected, Err(f) if matches!(f.reason,Error::MissingDestination("archive"))));
    reads.expect(0);
    let refused = named
        .scope(row.content.copy_for::<Document>(|d| d.content, None))
        .with(kor_data::Store::named("missing"))
        .await?;
    assert!(matches!(refused, Err(f) if matches!(f.reason,Error::UnknownStore(_))));
    reads.expect(0);
    let destination = App::builder()
        .with(kor_data::Container::<Document>::discriminator(
            "region",
            || {
                kor::Scope::get::<Region>()?;
                Ok("North".into())
            },
        ))
        .store(db.named_table::<Document>("region_docs")?)
        .build()?;
    let copy = row.content.copy_for::<Document>(|d| d.content, None);
    let result = destination.scope(copy).with(Region).await?;
    reads.expect(0);
    assert!(result.is_err(), "accepted a scoped blob destination");
    Ok(())
}
