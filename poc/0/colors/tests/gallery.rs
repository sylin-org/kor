#![forbid(unsafe_code)]

#[cfg(feature = "vector")]
#[path = "gallery/vector.rs"]
mod vector;

use futures_executor::block_on;
use kor::App;
use kor_data::{Manage, Record};
use kor_data_relational::{Database, Value};
use kor_media::RgbaImage;
use kor_media::library::{Artwork, ArtworkId, Picture};
use linqr::Uuid;

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
const CATALOG: &str = "paintings";

#[test]
fn gallery() -> Test {
    block_on(async {
        let db = p1_relational::postgres();
        // The vector comparison reuses an artwork ID across legacy tenants.
        #[cfg(feature = "vector")]
        let db = db.with_legacy_tenants();
        extension(&db, false).await?;
        records(&db, 1).await?;
        extension(&db, false).await?;

        #[cfg(feature = "vector")]
        vector::search(&db).await?;

        records(&db, 2).await?;
        extension(&db, cfg!(feature = "vector")).await
    })
}

async fn extension(db: &Database, expected: bool) -> Test {
    let rows = db
        .run(|s| {
            s.query(
                "SELECT EXISTS (SELECT FROM pg_catalog.pg_extension WHERE extname='vector')",
                &[],
            )
        })
        .await?;
    assert_eq!(rows, [vec![Value::Bool(expected)]]);
    Ok(())
}

fn artwork(id: u128, title: &str, red: usize) -> Test<Artwork> {
    Ok(Artwork {
        id: ArtworkId(Uuid::from_u128(id)),
        image: picture(title, red)?,
    })
}

fn picture(title: &str, red: usize) -> Test<Picture> {
    let mut pixels = RgbaImage::new(4, 4);
    for (index, pixel) in pixels.pixels_mut().enumerate() {
        pixel.0 = if index < red {
            [255, 0, 0, 255]
        } else {
            [0, 0, 255, 255]
        };
    }
    Ok(Picture::encode(title, &pixels.into())?)
}

async fn records(db: &Database, n: u128) -> Test {
    let files = || db.named_table::<Artwork>(CATALOG);
    files()?.ensure().await?;
    let app = App::builder().store(files()?).build()?;
    let original = artwork(n, "Study", 8)?;
    let id = original.id;
    let pixels = original.image.open().await?;
    app.scope(original.save()).await??;
    drop(app);
    let reader = App::builder().store(files()?).build()?;
    let restored = reader.scope(Artwork::require(id)).await??;
    assert_eq!(restored.image.open().await?.as_bytes(), pixels.as_bytes());
    Ok(())
}
