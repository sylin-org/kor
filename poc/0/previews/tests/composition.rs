#![forbid(unsafe_code)]

use futures_executor::block_on;
use image::{ImageFormat, codecs::webp::WebPEncoder};
use kor::{App, Module};
use kor_media::previews::{self, Encoder, Error, Preview, Previews, Rendered, limit};
use kor_media::{GenericImageView, Image, ImageError, png, thumbnail};
use linqr::LinqSource;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

type Test = Result<(), Box<dyn std::error::Error>>;

fn webp(image: &Image) -> Result<Vec<u8>, ImageError> {
    let mut bytes = Vec::new();
    image.write_with_encoder(WebPEncoder::new_lossless(&mut bytes))?;
    Ok(bytes)
}

const WEBP: Encoder = Encoder {
    format: "image/webp",
    encode: webp,
};

struct Display {
    size: u32,
    reads: Arc<AtomicUsize>,
}

impl Display {
    fn preview_size(&self) -> u32 {
        self.reads.fetch_add(1, Ordering::Relaxed);
        self.size
    }
}

// Messaging owns both requirements. They apply only to this attachment.
fn attachment(renderer: &Previews, image: &Image, request: Preview) -> Result<Rendered, Error> {
    renderer.render(image, request.max_side(512).require("image/png"))
}

// An export menu asks which encoders this renderer can actually use.
fn webp_available(renderer: &Previews) -> Result<bool, linqr::EvalError> {
    renderer
        .encoders()
        .query(|e| e.format == "image/webp")
        .count()
        .map(|count| count > 0)
}

#[test]
fn a_menu_and_messaging_inherit_the_same_catalog_but_only_messaging_requires_png() -> Test {
    let source = Image::from(image::RgbaImage::from_fn(1280, 10, |x, y| {
        image::Rgba([x as u8, y as u8, 52, 127])
    }));
    let png = ("png", png::ENCODER);
    let webp = ("webp", WEBP);
    for [(first, a), (second, b)] in [[png, webp], [webp, png]] {
        let reads = Arc::new(AtomicUsize::new(0));
        let app = App::builder()
            .with(previews::module())
            .with_named("display", limit(Display::preview_size))?
            .context(Display {
                size: 640,
                reads: reads.clone(),
            })
            .with_named(first, a)?
            .with_named(second, b)?
            .build()?;
        assert!(app.run(webp_available)??);
        assert_eq!(reads.load(Ordering::Relaxed), 0);
        let sent = app.run(|p: &Previews| attachment(p, &source, Preview::default()))??;
        assert_eq!(reads.load(Ordering::Relaxed), 1);
        let facts = app.capabilities();
        assert_eq!(facts[sent.decision.encoder.id].name.as_deref(), Some("png"));
        assert!(sent.decision.required);
        assert_eq!(sent.decision.requested, [512]);
        let &[(id, 640)] = sent.decision.limits.as_slice() else {
            panic!("missing display limit")
        };
        assert_eq!(facts[id].name.as_deref(), Some("display"));
        assert_eq!(sent.decision.max_side, 512);
        assert_eq!(sent.dimensions, (512, 4));
        assert_eq!(png::decode(&sent.bytes)?, thumbnail(&source, 512)?);
        let default = app.run(|p: &Previews| p.resolve(Preview::default()))??;
        assert_eq!(default.encoder, sent.decision.encoder);
        assert!(!default.required);
        assert_eq!(default.max_side, 640);

        let small =
            app.run(|p: &Previews| attachment(p, &source, Preview::default().max_side(256)))??;
        assert_eq!(small.dimensions, (256, 2));
        assert_eq!(small.decision.requested, [256, 512]);
        let explicit = Preview::default().require("image/webp");
        assert!(matches!(
            app.run(|p: &Previews| attachment(p, &source, explicit.clone()))?,
            Err(Error::Conflict(_, _))
        ));
        let ordinary = app.run(|p: &Previews| p.render(&source, explicit.clone()))??;
        assert_eq!(ordinary.dimensions, (640, 5));
        assert_eq!(ordinary.decision.encoder.format, "image/webp");
        assert_eq!(
            image::load_from_memory_with_format(&ordinary.bytes, ImageFormat::WebP)?,
            thumbnail(&source, 640)?
        );
    }
    Ok(())
}

#[test]
fn removing_offers_preserves_explicit_choices_and_direct_pixels() -> Test {
    let source = Image::new_rgba8(1280, 10);
    let png_only = App::builder()
        .with(previews::module())
        .with(png::ENCODER)
        .build()?;
    let local = App::builder()
        .with(previews::module())
        .with(Module::new().local(WEBP))
        .build()?;
    assert!(!local.run(webp_available)??);
    assert!(!png_only.run(webp_available)??);
    let normal = png_only.run(|p: &Previews| p.render(&source, Preview::default()))??;
    assert_eq!(normal.dimensions, (1024, 8));
    assert!(normal.decision.limits.is_empty());
    let bigger = png_only.run(|p: &Previews| p.resolve(Preview::default().max_side(1280)))??;
    assert_eq!(bigger.max_side, 1280);
    assert!(matches!(
        png_only.run(|p: &Previews| p.resolve(Preview::default().require("image/webp")))?,
        Err(Error::Unsupported(_))
    ));

    let webp_only = App::builder().with(previews::module()).with(WEBP).build()?;
    assert!(matches!(
        webp_only.run(|p: &Previews| attachment(p, &source, Preview::default()))?,
        Err(Error::Unsupported(_))
    ));
    assert_eq!(
        webp_only
            .run(|p: &Previews| p.resolve(Preview::default()))??
            .encoder
            .format,
        "image/webp"
    );
    assert_eq!(thumbnail(&source, 320)?.dimensions(), (320, 3));
    Ok(())
}

#[test]
fn one_binding_reads_current_facts_without_retaining_a_previous_display() -> Test {
    let reads = Arc::new(AtomicUsize::new(0));
    let display = |size| Display {
        size,
        reads: reads.clone(),
    };
    let app = App::builder()
        .with(previews::module())
        .with(WEBP)
        .with(limit(Display::preview_size))
        .context(display(640))
        .build()?;
    let call = app.bind(|p: &Previews| p.resolve(Preview::default()))?;
    let outer = call.run()?;
    let localized = block_on(app.scope(async { call.run() }).with("fr"))??;
    assert_eq!(localized, outer);
    let inner = block_on(app.scope(async { call.run() }).with(display(320)))??;
    assert_eq!(inner.max_side, 320);
    assert_eq!(call.run()?, outer);
    assert_eq!(outer.max_side, 640);
    assert_eq!(reads.load(Ordering::Relaxed), 4);
    Ok(())
}

#[test]
#[ignore = "measure resolution separately from image processing"]
fn repeated_resolution() -> Test {
    use std::{hint::black_box, time::Instant};
    let reads = Arc::new(AtomicUsize::new(0));
    let app = App::builder()
        .with(previews::module())
        .with(png::ENCODER)
        .with(WEBP)
        .with(limit(Display::preview_size))
        .context(Display {
            size: 640,
            reads: reads.clone(),
        })
        .build()?;
    let elapsed = app.run(|p: &Previews| -> Result<_, Error> {
        let start = Instant::now();
        for _ in 0..100_000 {
            black_box(p.resolve(black_box(Preview::default()))?);
        }
        Ok(start.elapsed())
    })??;
    assert_eq!(reads.load(Ordering::Relaxed), 100_000);
    println!("100,000 resolutions with one display read each took {elapsed:?}");
    Ok(())
}
