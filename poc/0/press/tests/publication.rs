#![forbid(unsafe_code)]

use base64::{Engine, engine::general_purpose::STANDARD};
use futures_executor::block_on;
use kor::App;
use kor_data::{Manage, Record};
use kor_media::library::{Artwork, Picture};
use kor_media::{GenericImageView, Image, RgbaImage, png, thumbnail};
use p7_marketing::{Campaign, Release};
use p7_press::{Figure, PressError, press_copy};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn sunrise() -> Test<Picture> {
    let mut scene = RgbaImage::new(100, 80);
    for (x, y, pixel) in scene.enumerate_pixels_mut() {
        pixel.0 = if y >= 55 {
            [24, 146, 167, 255]
        } else if x.abs_diff(50).pow(2) + y.abs_diff(30).pow(2) <= 16 * 16 {
            [252, 223, 92, 255]
        } else {
            [243, 163, 129, 255]
        };
    }
    Ok(Picture::encode("Dawn", &scene.into())?)
}

fn uploaded_png() -> Test<Vec<u8>> {
    let mut scan = RgbaImage::new(120, 80);
    for (x, y, pixel) in scan.enumerate_pixels_mut() {
        pixel.0 = if y > 10 + x.abs_diff(60) {
            [0, 72, 149, 255]
        } else {
            [255; 4]
        };
    }
    Ok(png::encode(&scan.into())?)
}

// Read the actual embedded PNG and both escaped text contexts.
fn check(figure: &Figure, release: &Release, escaped: &str) -> Test<Image> {
    assert_eq!(figure.artwork, release.work.id);
    let prefix = format!(
        r#"<figure><img width="432" height="540" alt="{escaped}" src="data:image/png;base64,"#
    );
    let encoded = figure
        .html
        .strip_prefix(&prefix)
        .and_then(|s| {
            s.strip_suffix(r#""><figcaption>Bay&#39;s Edge &amp; Fog</figcaption></figure>"#)
        })
        .expect("the caption and alt text should remain separate from the markup");
    let page = png::decode(&STANDARD.decode(encoded)?)?;
    assert_eq!(page.dimensions(), (432, 540));
    assert!(page.as_bytes() == thumbnail(&release.page, 540)?.as_bytes());
    Ok(page)
}

#[test]
fn publish_two_releases_without_a_running_host() -> Test {
    let home = p1_relational::scratch()?;
    let db = p1_relational::sqlite(home.path());
    let works = db.table::<Artwork>()?;
    block_on(works.ensure())?;
    let app = App::builder().store(works).build()?;
    let campaign = Campaign::new("Bay's Edge & Fog");
    let dawn = block_on(app.scope(campaign.render_and_save_original(sunrise()?)))??;
    let upload = Picture::from_png("Alpine pass", uploaded_png()?)?;
    let pass = block_on(app.scope(campaign.render_and_save_original(upload)))??;
    drop(app);

    assert!(matches!(
        press_copy(&dawn, " \t\n"),
        Err(PressError::EmptyDescription)
    ));
    let first = press_copy(&dawn, r#"Sol amarillo sobre el mar. "Bay's Edge & Fog"."#)?;
    let second = press_copy(&pass, "白い空に青い山。斜面は < と > の形。")?;
    let sea = check(
        &first,
        &dawn,
        "Sol amarillo sobre el mar. &quot;Bay&#39;s Edge &amp; Fog&quot;.",
    )?;
    let peak = check(&second, &pass, "白い空に青い山。斜面は &lt; と &gt; の形。")?;
    assert!(sea.as_bytes() != peak.as_bytes());
    assert_ne!(first.artwork, second.artwork);

    let reader = App::builder().store(db.table::<Artwork>()?).build()?;
    for (figure, name) in [(first, "Dawn"), (second, "Alpine pass")] {
        let original = block_on(reader.scope(Artwork::get(figure.artwork).require()))??;
        assert_eq!(original.image.title, name);
    }
    home.close()?;
    Ok(())
}
