#![forbid(unsafe_code)]
//! Use a contributor from before Poster existed to supply its artwork.

use futures_executor::block_on;
use kor::App;
use kor_ai_ollama::ollama;
use kor_data::{Manage, Record};
use kor_media::GenericImageView;
use kor_media::library::{Artwork, Picture};
use p6_illustrator::draw;
use p7_marketing::Campaign;
use p7_press::press_copy;
use std::env;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    block_on(exhibit())
}

async fn exhibit() -> Result<(), Box<dyn std::error::Error>> {
    let port = env::var("KOR_TEST_OLLAMA_PORT")
        .unwrap_or_else(|_| "11434".into())
        .parse()?;
    let model = env::var("KOR_TEST_ARTIST").unwrap_or_else(|_| "qwen3:4b-instruct".into());
    let artist = ollama(model).at_port(port);
    let icon = draw(&artist, "a vivid red circle").await?;
    let picture = Picture::encode("Signal", &icon)?;
    let campaign = Campaign::new("Shape & Color");

    let home = p1_relational::scratch()?;
    let db = p1_relational::sqlite(home.path());
    let works = db.table::<Artwork>()?;
    works.ensure().await?;
    let app = App::builder().store(works).build()?;
    let release = app
        .scope(campaign.render_and_save_original(picture))
        .await??;
    drop(app);

    let center = icon.get_pixel(256, 256);
    assert_eq!(release.page.get_pixel(432, 400), center);
    let figure = press_copy(&release, "A single colored shape on white paper")?;
    assert!(
        figure
            .html
            .contains("<figcaption>Shape &amp; Color</figcaption>")
    );
    let reader = App::builder().read_from(db.table::<Artwork>()?).build()?;
    let saved = reader
        .scope(Artwork::get(figure.artwork).require())
        .await??;
    assert!(saved.image.open().await?.as_bytes() == icon.as_bytes());
    println!(
        "Prepared {} bytes of HTML and reopened the original pixels",
        figure.html.len()
    );
    home.close()?;
    Ok(())
}
