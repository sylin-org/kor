#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::App;
use kor_data::Manage;
use kor_data_relational::{Database, Dialect, Error, SchemaChange};
use kor_media::library::{Artwork, Gallery};
use std::path::Path;
use std::sync::Arc;

type Test = Result<(), Box<dyn std::error::Error>>;

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(approval(p1_relational::sqlite(dir.path()), dir.path()))?;
    dir.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(approval(p1_relational::postgres(), dir.path()))?;
    dir.close()?;
    Ok(())
}

async fn approval(db: Database, root: &Path) -> Test {
    let press = kor_storage_file::open(root.join("press")).await?;
    let proofs = kor_storage_file::open(root.join("proofs")).await?;
    let catalog = |library| {
        db.named_table::<Artwork>("approved_artworks")?.libraries(
            |a| a.image.bytes,
            [
                (Gallery::named("press"), library),
                (Gallery::named("proofs"), proofs.clone()),
            ],
        )
    };
    let approved = Arc::new(catalog(press)?);
    let app = App::builder()
        .with(p7_marketing::module())
        .store_shared(approved.clone())
        .build()?;
    let rules = app.run(kor_data::rules::<Artwork>)??;
    // SQLite starts without a file. PostgreSQL starts with an empty database.
    let missing = match db.dialect() {
        Dialect::SqliteHeadless => Error::Unavailable,
        Dialect::Postgres => Error::Schema,
        _ => unreachable!(),
    };
    assert_eq!(approved.verify_with(&rules).await, Err(missing));
    assert_eq!(approved.ensure_with(&rules).await?, SchemaChange::Created);

    // Same schema and gallery names. Only the physical press library differs.
    let changed = catalog(kor_storage_file::open(root.join("other")).await?)?;
    changed.verify().await?;
    assert_eq!(changed.verify_with(&rules).await, Err(Error::Incompatible));
    approved.verify_with(&rules).await?;
    Ok(())
}
