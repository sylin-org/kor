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
    let input = original()?;
    let page = block_on(proof(input.clone()))?;
    #[cfg(feature = "originals")]
    let mut host = kor::app!(without = ["kor-marketing"])?.build()?;
    #[cfg(not(feature = "originals"))]
    let mut host = kor::app!()?.build()?;
    assert!(host.modules().is_empty());
    assert!(host.explain().edges().is_empty());
    block_on(host.launch(async |_| {
        #[cfg(feature = "originals")]
        let again = kor_marketing::Campaign::new(HEADLINE)
            .poster(input)
            .render()
            .await?;
        #[cfg(not(feature = "originals"))]
        let again = proof(input).await?;
        assert!(again.as_bytes() == page.as_bytes());
        Test::Ok(())
    }))
}

#[cfg(feature = "originals")]
#[test]
fn a_declared_operation_names_its_missing_writer() -> Test {
    use kor::App;
    for builder in [kor::app!()?, App::builder().with(kor_marketing::module())] {
        let Err(error) = builder.build() else {
            panic!("saving originals needs an artwork writer")
        };
        let message = error.to_string();
        for clue in ["render_and_save_original", "Writer", "Artwork", "Missing"] {
            assert!(message.contains(clue), "{message} omits {clue}");
        }
    }
    Ok(())
}

#[cfg(feature = "originals")]
#[path = "hosts/choice.rs"]
mod choice;

#[cfg(any(feature = "sqlite", feature = "postgres"))]
#[path = "hosts/catalog.rs"]
mod catalog;
