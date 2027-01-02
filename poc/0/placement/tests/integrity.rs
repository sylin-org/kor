#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]
#![cfg(feature = "storage")]

use futures_executor::block_on;
use kor::{App, RetryIds};
use kor_data::{Blob, Error as DataError, Manage, Record};
use kor_data_relational::{Database, Error, Value};
use p2_placement::{Document, DocumentId};
use std::{fs, path::Path};

type Test = Result<(), Box<dyn std::error::Error>>;
const ORIGINAL: &[u8; 8] = b"original";
const ALTERED: &[u8; 8] = b"modified";

#[derive(Clone, Copy)]
enum Fault {
    Missing,
    Replaced,
}

#[test]
fn a_missing_file_does_not_let_a_retry_redirect_a_live_version() -> Test {
    block_on(exercise(Fault::Missing))
}

#[test]
fn equal_length_replacement_cannot_be_read_or_moved_inline() -> Test {
    block_on(exercise(Fault::Replaced))
}

async fn exercise(fault: Fault) -> Test {
    let dir = p1_relational::scratch()?;
    #[cfg(feature = "sqlite")]
    verify(
        p1_relational::sqlite(dir.path()),
        &dir.path().join("sqlite"),
        fault,
    )
    .await?;
    #[cfg(feature = "postgres")]
    {
        let name = match fault {
            Fault::Missing => "missing_bytes",
            Fault::Replaced => "altered_bytes",
        };
        let db = p1_relational::isolated_postgres(name).await?;
        verify(db, &dir.path().join("postgres"), fault).await?;
    }
    dir.close()?;
    Ok(())
}

async fn verify(db: Database, root: &Path, fault: Fault) -> Test {
    let library = kor_storage_file::open(root).await?;
    let external = || {
        db.named_table::<Document>("integrity_docs")?
            .external(|d| d.content, library.clone())
    };
    let table = external()?;
    table.ensure().await?;
    let app = App::builder().store(external()?).build()?;
    let ids = RetryIds::default();
    let content = app
        .scope(async { Blob::from(ORIGINAL.as_slice()) })
        .with(ids.attempt())
        .await?;
    let version = content.version().as_u128();
    let id = DocumentId::fresh();
    let document = Document {
        id,
        title: "Original".into(),
        content,
    };
    app.scope(document.save()).await??;
    let observed = app.scope(Document::get(id).require()).await??;
    assert_eq!(&*observed.content.open().await?, ORIGINAL);

    // Bypass the library only to fault the exact version in this private directory.
    let rows = db
        .run(|s| {
            s.query(
                "SELECT namespace FROM __kor_writers WHERE model='integrity_docs'",
                &[],
            )
        })
        .await?;
    let namespace = match &rows[0][0] {
        Value::Uuid(n) => *n,
        Value::Bytes(bytes) => u128::from_be_bytes(bytes.as_slice().try_into()?),
        _ => panic!("missing document namespace"),
    };
    let path = root
        .join(format!(".kor-{namespace:032x}"))
        .join(format!("{version:032x}"));
    assert_eq!(fs::read(&path)?, ORIGINAL);
    match fault {
        Fault::Missing => {
            fs::remove_file(&path)?;
            assert!(observed.content.open().await.is_err());
            // Replay only the version. A fresh owner rules out a primary key conflict.
            let content = app
                .scope(async { Blob::from(ALTERED.as_slice()) })
                .with(ids.attempt())
                .await?;
            assert_eq!(content.version().as_u128(), version);
            let other = DocumentId::fresh();
            let retry = Document {
                id: other,
                title: "Retry".into(),
                content,
            };
            let result = app.scope(retry.save()).await?;
            assert!(
                matches!(result, Err(ref e) if matches!(e.reason, DataError::Conflict)),
                "retry result {:?}, original now opens as {:?}",
                result.as_ref().map(|_| ()).map_err(|e| &e.reason),
                observed.content.open().await
            );
            assert!(app.scope(Document::get(other)).await??.is_none());
        }
        Fault::Replaced => fs::write(&path, ALTERED)?,
    }

    let fresh = app.scope(Document::get(id).require()).await??;
    let old_read = observed.content.open().await;
    let new_read = fresh.content.open().await;
    let inline = db.named_table::<Document>("integrity_docs")?;
    if let Fault::Replaced = fault {
        let moved = table.relocate_to(&inline).await;
        assert_eq!(
            moved,
            Err(Error::Mismatch),
            "old {old_read:?}, fresh {new_read:?}"
        );
    }
    assert!(old_read.is_err() && new_read.is_err());

    fs::write(&path, ORIGINAL)?;
    assert_eq!(&*observed.content.open().await?, ORIGINAL);
    assert_eq!(&*fresh.content.open().await?, ORIGINAL);
    assert_eq!(table.relocate_to(&inline).await?, 1);
    let app = App::builder().store(inline).build()?;
    let restored = app.scope(Document::get(id).require()).await??;
    assert_eq!(&*restored.content.open().await?, ORIGINAL);
    Ok(())
}
