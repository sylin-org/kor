#![forbid(unsafe_code)]
//! Run with `python -B scripts/measure_recipe.py` from the repository root.

#[path = "../tests/observe/mod.rs"]
mod observe;

use futures_executor::block_on;
use kor::{App, LinqSource};
use kor_data::{Manage, Record};
use kor_media::library::{Artwork, Picture};
use kor_media::{GenericImageView, Image, ImageError, RgbaImage, png, thumbnail};
use std::{env, fs, io::Write, path::Path, sync::Arc};

struct Views {
    preview: Image,
    sample: Image,
}

fn recipe(
    original: &Image,
    analyze: impl FnOnce(&Image) -> Result<Image, ImageError>,
) -> Result<Views, ImageError> {
    Ok(Views {
        preview: thumbnail(original, 320)?,
        sample: analyze(original)?,
    })
}

fn overview(original: &Image) -> Result<Image, ImageError> {
    thumbnail(original, 64)
}

fn detail(original: &Image) -> Result<Image, ImageError> {
    let (w, h) = original.dimensions();
    Ok(original.crop_imm(w.saturating_sub(32) / 2, h.saturating_sub(32) / 2, 32, 32))
}

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;

// The caller can use both results, save just the preview or stop here.
fn inspect(bytes: &[u8], action: &str, counts: &mut Counts) -> Check<Views> {
    counts.decodes += 1;
    let original = png::decode(bytes)?;
    assert_eq!(original.dimensions(), (2048, 1024));
    let analyze = if action == "replace" {
        detail
    } else {
        overview
    };
    let views = recipe(&original, |source| {
        assert!(std::ptr::eq(source, &original));
        analyze(source)
    })?;
    assert_eq!(views.preview.dimensions(), (320, 160));
    let expected = if action == "replace" {
        assert_eq!(
            views.sample.get_pixel(16, 16),
            original.get_pixel(original.width() / 2, original.height() / 2)
        );
        (32, 32)
    } else {
        (64, 32)
    };
    assert_eq!(views.sample.dimensions(), expected);
    counts.input = bytes.len();
    counts.original = original.as_bytes().len();
    counts.preview = views.preview.as_bytes().len();
    counts.sample = views.sample.as_bytes().len();
    Ok(views)
}

async fn keep(preview: &Image) -> Check<usize> {
    let picture = Picture::encode("Thumbnail", preview)?;
    let encoded = picture.bytes.pending().unwrap();
    let saved = picture.save().await?;
    // Saving the fresh picture shares its encoded allocation with the proposal.
    assert!(Arc::ptr_eq(&encoded, &saved.image.bytes.pending().unwrap()));
    Ok(encoded.len())
}

#[derive(Default)]
struct Counts {
    opens: usize,
    decodes: usize,
    input: usize,
    original: usize,
    preview: usize,
    sample: usize,
    saved: usize,
}

fn main() -> Check {
    let mut args = env::args_os().skip(1);
    let root = args.next().ok_or("Expected a private directory")?;
    let action = args.next().ok_or("Expected an action")?;
    block_on(run(
        Path::new(&root),
        action.to_str().ok_or("Invalid action")?,
    ))
}

async fn run(root: &Path, action: &str) -> Check {
    let mut counts = Counts::default();
    let input = root.join("input.png");
    if action == "borrowed" {
        let supplied = fs::read(input)?;
        inspect(&supplied, action, &mut counts)?;
    } else {
        let (db, reads) = observe::payloads(&p1_relational::sqlite(root));
        let works = db.table::<Artwork>()?;
        #[cfg(feature = "storage")]
        let works = works.external(
            |a| a.image.bytes,
            kor_storage_file::open(root.join("files")).await?,
        )?;
        works.ensure().await?;
        let app = App::builder().store(works).build()?;
        if action == "prepare" {
            return app.scope(prepare(&input)).await?;
        }
        if action == "verify" {
            return app.scope(verify(&input)).await?;
        }
        assert!(matches!(action, "stop" | "replace" | "keep"));
        let work = app
            .scope(Artwork::query(|a| a.image.title == "Original").first())
            .await??
            .unwrap();
        reads.expect(0);
        counts.opens += 1;
        let bytes = work.image.bytes.open().await?;
        let views = inspect(&bytes, action, &mut counts)?;
        if action == "keep" {
            counts.saved = app.scope(keep(&views.preview)).await??;
        }
        let titles = app
            .scope(Artwork::records().select(|a| a.image.title).all())
            .await??;
        assert_eq!(titles.len(), 1 + usize::from(action == "keep"));
        reads.expect(1);
    }
    assert_eq!(counts.decodes, 1);
    println!(
        "managed_opens={} decodes={} input={} original={} preview={} sample={} saved={}",
        counts.opens,
        counts.decodes,
        counts.input,
        counts.original,
        counts.preview,
        counts.sample,
        counts.saved
    );
    Ok(())
}

// Both fixture creation and the independent restart check run outside the measurement.
async fn prepare(input: &Path) -> Check {
    let mut rgba = RgbaImage::new(2048, 1024);
    for (x, y, pixel) in rgba.enumerate_pixels_mut() {
        pixel.0 = [x as u8, y as u8, (x ^ y) as u8, 255];
    }
    let picture = Picture::encode("Original", &rgba.into())?;
    fs::File::create_new(input)?.write_all(&picture.bytes.pending().unwrap())?;
    picture.save().await?;
    Ok(())
}

async fn verify(input: &Path) -> Check {
    let preview = Artwork::query(|a| a.image.title == "Thumbnail")
        .first()
        .await?
        .unwrap();
    let expected = thumbnail(&png::decode(&fs::read(input)?)?, 320)?;
    assert_eq!(preview.image.open().await?.as_bytes(), expected.as_bytes());
    Ok(())
}
