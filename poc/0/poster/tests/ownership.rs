#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::App;
use kor_data::{Manage, Record};
use kor_media::library::Artwork;
use kor_media::{GenericImageView, RgbaImage};
use p7_poster::{Picture, Poster, RenderError};
use std::{path::Path, sync::Arc};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
const SKY: [u8; 4] = [247, 176, 71, 255];
const SEA: [u8; 4] = [19, 119, 135, 255];

fn artwork() -> Test<Picture> {
    let mut scene = RgbaImage::new(48, 48);
    for (_, y, pixel) in scene.enumerate_pixels_mut() {
        pixel.0 = if y < 24 { SKY } else { SEA };
    }
    Ok(Picture::encode("Estuary", &scene.into())?)
}

async fn gallery(path: &Path) -> Test<App> {
    let db = p1_relational::sqlite(path);
    let posters = db.table::<Poster>()?;
    let works = db.table::<Artwork>()?;
    posters.ensure().await?;
    works.ensure().await?;
    Ok(App::builder().store(posters).store(works).build()?)
}

#[test]
fn keeping_the_artwork_neither_moves_nor_writes_the_poster() -> Test {
    let home = p1_relational::scratch()?;
    block_on(exercise(home.path()))?;
    home.close()?;
    Ok(())
}

async fn exercise(path: &Path) -> Test {
    let poster = Poster::new("River", artwork()?);
    let id = poster.id;
    let version = poster.artwork.bytes.version();
    let bytes = poster.artwork.bytes.pending().unwrap();
    let original = poster.render().await?;
    assert_eq!(original.dimensions(), (864, 1080));
    assert_eq!(original.get_pixel(432, 160).0, SKY);
    assert_eq!(original.get_pixel(432, 650).0, SEA);

    let app = gallery(path).await?;
    let first = app.scope(poster.artwork.save()).await??;
    assert!(Arc::ptr_eq(&bytes, &first.image.bytes.pending().unwrap()));
    assert_ne!(first.image.bytes.version(), version);
    assert_eq!(poster.artwork.bytes.version(), version);
    assert!(poster.render().await?.as_bytes() == original.as_bytes());
    assert!(app.scope(Poster::get(id)).await??.is_none());
    app.scope(poster.save()).await??;
    drop(app);

    let app = gallery(path).await?;
    let mut edit = app.scope(Poster::get(id).require()).await??;
    assert!(edit.artwork.bytes.pending().is_none());
    // This host may create artwork, but has no authority to write a poster.
    let db = p1_relational::sqlite(path);
    let catalog = App::builder()
        .read_from(db.table::<Poster>()?)
        .store(db.table::<Artwork>()?)
        .build()?;
    let second = catalog.scope(edit.artwork.save()).await??;
    drop(catalog);
    assert_ne!(first.id, second.id);
    assert_ne!(second.image.bytes.version(), first.image.bytes.version());
    assert_ne!(second.image.bytes.version(), version);
    assert!(edit.render().await?.as_bytes() == original.as_bytes());

    let stored = app.scope(Poster::get(id).require()).await??;
    assert_eq!(stored.title, "River");
    assert_eq!(stored.artwork.bytes.version(), version);
    edit.title = "Diver".into();
    let revised = edit.render().await?;
    let split = 800 * 864 * 4;
    assert!(revised.as_bytes()[..split] == original.as_bytes()[..split]);
    assert!(revised.as_bytes()[split..] != original.as_bytes()[split..]);
    app.scope(edit.save()).await??;
    drop(app);

    let app = gallery(path).await?;
    let current = app.scope(Poster::get(id).require()).await??;
    assert_eq!(current.title, "Diver");
    assert_eq!(current.artwork.bytes.version(), version);
    assert!(current.render().await?.as_bytes() == revised.as_bytes());
    for work in [first, second] {
        let stored = app.scope(Artwork::get(work.id).require()).await??;
        assert_eq!(stored.image.title, "Estuary");
        assert_eq!(stored.image.bytes.version(), work.image.bytes.version());
        assert_eq!(stored.image.bytes.open().await?, bytes);
    }
    Ok(())
}

#[test]
fn wrap_a_long_headline_and_reject_unsupported_copy_before_opening_the_png() -> Test {
    let mut poster = Poster::new("North & South Exhibition 2027", artwork()?);
    let poster_image = block_on(poster.render())?;
    assert_eq!(poster_image.dimensions(), (864, 1080));
    // The N and E each start with ink. A full row of paper separates the lines.
    let ink = poster_image.get_pixel(48, 904);
    assert_eq!(poster_image.get_pixel(48, 976), ink);
    assert_ne!(poster_image.get_pixel(48, 968), ink);
    poster.artwork.bytes = b"bad PNG".as_slice().into();
    for title in [" ", "Wrong ☀", "ABCDEFGHIJKLMNOPQRSTUVWXYZ"] {
        poster.title = title.into();
        let error = block_on(poster.render()).unwrap_err();
        assert!(matches!(
            (title, error),
            (" ", RenderError::EmptyTitle)
                | ("Wrong ☀", RenderError::Unsupported('☀'))
                | ("ABCDEFGHIJKLMNOPQRSTUVWXYZ", RenderError::TitleTooLong)
        ));
    }
    poster.title = "North".into();
    assert!(matches!(
        block_on(poster.render()),
        Err(RenderError::Artwork(_))
    ));
    Ok(())
}
