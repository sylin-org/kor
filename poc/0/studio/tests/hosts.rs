#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor_media::Image;
use p7_poster::{Picture, Poster};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

const HEADLINE: &str = "Market day";

fn original() -> Test<Picture> {
    Ok(Picture::encode("Fruit", &Image::new_rgb8(5, 3))?)
}

// Plain Rust needs only a picture. No KoR launch, storage or AI call.
async fn proof(picture: Picture) -> Test<Image> {
    Ok(Poster::new(HEADLINE, picture).render().await?)
}

#[test]
fn a_proof_needs_no_writer() -> Test {
    let page = block_on(proof(original()?))?;
    assert_eq!((page.width(), page.height()), (864, 1080));
    Ok(())
}

#[cfg(feature = "originals")]
#[path = "hosts/choice.rs"]
mod choice;

#[cfg(any(feature = "sqlite", feature = "postgres"))]
#[path = "hosts/catalog.rs"]
mod catalog;
