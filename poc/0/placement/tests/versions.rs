#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, RetryIds, prelude::*};
use kor_data::{Blob, Error, Manage, Record};
use kor_data_relational::{Database, Table};
use p2_placement::{Document, DocumentId};

type Test = Result<(), Box<dyn std::error::Error>>;

#[test]
fn equal_version_numbers_are_not_proof_of_identity_or_success() -> Test {
    let home = p1_relational::scratch()?;
    block_on(async {
        #[cfg(feature = "sqlite")]
        exercise(
            p1_relational::sqlite(home.path()),
            &home.path().join("files"),
        )
        .await?;
        #[cfg(feature = "postgres")]
        exercise(
            p1_relational::isolated_postgres("placement_versions").await?,
            &home.path().join("pg_files"),
        )
        .await?;
        Ok(())
    })
}

async fn exercise(db: Database, _root: &std::path::Path) -> Test {
    let inline = db.named_table::<Document>("versions")?;
    collision(&db, inline).await?;
    #[cfg(feature = "storage")]
    collision(&db, p2_placement::archive(&db, _root).await?).await?;
    let result = db.handoff_to(&db).include(p2_placement::documents(&db)?);
    assert!(matches!(
        result,
        Err(kor_data_relational::Error::Unsupported)
    ));
    Ok(())
}

async fn collision(db: &Database, table: Table<Document>) -> Test {
    table.ensure().await?;
    let app = App::builder().store(table).build()?;
    let ids = RetryIds::default();
    let first = app
        .scope(async { Blob::from(&b"same"[..]) })
        .with(ids.attempt())
        .await?;
    let changed = app
        .scope(async { Blob::from(&b"diff"[..]) })
        .with(ids.attempt())
        .await?;
    assert_eq!(first.version(), changed.version());
    let loaded = app
        .scope(async {
            let mut saved = new!(Document {
                title: "original".into(),
                content: first.clone()
            })
            .save()
            .await?;
            let again = Document {
                id: saved.id,
                title: "same create".into(),
                content: first,
            };
            let duplicate = again.insert().await.err().unwrap();
            assert!(matches!(duplicate.reason, Error::Conflict));

            saved.content = changed;
            saved.title = "invalid".into();
            let refused = saved.save().await.err().unwrap();
            assert!(matches!(refused.reason, Error::Conflict));
            assert_eq!(&*saved.content.open().await?, b"diff");
            let observed = Document::get(saved.id).require().await?;
            assert_eq!(observed.title, "original");
            assert_eq!(&*observed.content.open().await?, b"same");

            let other = new!(Document {
                title: "shared".into(),
                content: observed.content.clone()
            })
            .save()
            .await?;
            assert_eq!(
                &*Document::get(other.id)
                    .require()
                    .await?
                    .content
                    .open()
                    .await?,
                b"same"
            );
            Ok::<_, Box<dyn std::error::Error>>(observed.content)
        })
        .await??;
    let destination = db.named_table::<Document>("copy_target")?;
    destination.ensure().await?;
    let other = App::builder().store(destination).build()?;
    let refused = other
        .scope(async {
            Document {
                id: DocumentId::fresh(),
                title: "copy".into(),
                content: loaded,
            }
            .save()
            .await
        })
        .await?
        .err()
        .unwrap();
    assert!(matches!(refused.reason, Error::RouteChanged));
    assert_eq!(&*refused.proposal.content.open().await?, b"same");
    Ok(())
}
