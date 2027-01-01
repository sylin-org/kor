#![forbid(unsafe_code)]

use futures_executor::block_on;
use image::{ImageFormat, codecs::webp::WebPEncoder};
use kor::{App, Module};
use kor_media::previews::{self, Encoder, Error, Preview, Previews, limit};
use kor_media::{GenericImageView, Image, ImageError, png, thumbnail};
use kor_storage::Version;
use linqr::LinqSource;
use std::io::{Cursor, ErrorKind};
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
fn attachment(request: Preview) -> Preview {
    request.max_side(512).require("image/png")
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
        let sent = app.run(|p: &Previews| p.render(&source, attachment(Preview::default())))??;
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

        let small = app.run(|p: &Previews| {
            p.render(&source, attachment(Preview::default().max_side(256)))
        })??;
        assert_eq!(small.dimensions, (256, 2));
        assert_eq!(small.decision.requested, [256, 512]);
        let explicit = Preview::default().require("image/webp");
        assert!(matches!(
            app.run(|p: &Previews| p.prepare(attachment(explicit.clone())))?,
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
        webp_only.run(|p: &Previews| p.prepare(attachment(Preview::default())))?,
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
fn menu_and_preparation_leave_the_codec_idle() -> Test {
    let app = App::builder()
        .with(previews::module())
        .with(Encoder {
            format: WEBP.format,
            encode: |_| panic!("a menu or a request should never encode pixels"),
        })
        .build()?;
    assert!(app.run(webp_available)??);
    let export = app.run(|p: &Previews| p.prepare(Preview::default()))??;
    assert_eq!(export.decision().encoder.format, WEBP.format);
    Ok(())
}

#[test]
fn only_the_rendering_audience_learns_the_encoded_size() -> Test {
    use kor_media::previews::{Encoded, Encodings};
    use std::sync::mpsc::channel;

    let source = Image::new_rgba8(128, 64);
    let inbox = Encodings::default();
    let (send, received) = channel();
    let all = inbox.watch(|e| e.width > 0);
    let _inbox_listener = all.subscribe(move |e| send.send(*e).unwrap())?;
    let broken = Encoder {
        format: "test/broken",
        encode: |_| Err(ImageError::IoError(std::io::Error::other("encoder failed"))),
    };
    let app = App::builder()
        .with(previews::module())
        .with(png::ENCODER)
        .with(WEBP)
        .with(broken)
        .context(inbox)
        .build()?;
    let plan = app.run(|p: &Previews| {
        let fail = Preview::default().require(broken.format);
        assert!(matches!(p.render(&source, fail), Err(Error::Image(_))));
        p.prepare(Preview::default().max_side(32).require(WEBP.format))
    })??;
    assert!(received.try_recv().is_err());

    let export = Encodings::default();
    let (send, exported) = channel();
    let small = export.watch(|e| e.width <= 32);
    let _export_listener = small.subscribe(move |e| send.send(*e).unwrap())?;
    let result = block_on(app.scope(async { plan.render(&source) }).with(export))??;
    let pixels = image::load_from_memory_with_format(&result.bytes, ImageFormat::WebP)?;
    assert_eq!(pixels, thumbnail(&source, 32)?);
    assert_eq!(
        exported.try_recv()?,
        Encoded {
            width: 32,
            height: 16,
            bytes: result.bytes.len(),
        }
    );
    assert!(received.try_recv().is_err());

    let message = app.run(|p: &Previews| p.render(&source, attachment(Preview::default())))??;
    assert_eq!(png::decode(&message.bytes)?, source);
    assert_eq!(
        received.try_recv()?,
        Encoded {
            width: 128,
            height: 64,
            bytes: message.bytes.len(),
        }
    );
    drop(app);
    assert_eq!(plan.render(&source)?.bytes, result.bytes);
    assert!(received.try_recv().is_err());
    assert!(exported.try_recv().is_err());
    Ok(())
}

#[test]
fn a_failed_size_monitor_leaves_the_png_and_other_listeners_intact() -> Test {
    use kor_media::previews::Encodings;
    use std::sync::mpsc::channel;

    let inbox = Encodings::default();
    let reports = inbox.watch(|e| e.bytes > 0);
    let app = App::builder()
        .with(previews::module())
        .with(png::ENCODER)
        .context(inbox)
        .build()?;
    let source = Image::new_rgba8(16, 8);
    let send = |p: &Previews| p.render(&source, attachment(Preview::default()));
    let (sizes, received) = channel();
    block_on(app.scope(async {
        reports.when(|_| panic!("monitor failed"));
        reports.when(move |e| sizes.send(e.bytes).unwrap());
        let first = app.run(send)??;
        assert_eq!(png::decode(&first.bytes)?, source);
        assert_eq!(app.run(send)??.bytes, first.bytes);
        assert_eq!(kor::Scope::get::<Encodings>()?.missed(), 1);
        assert_eq!(
            received.try_iter().collect::<Vec<_>>(),
            [first.bytes.len(); 2]
        );
        Test::Ok(())
    }))??;
    app.run(send)??;
    assert!(matches!(
        received.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Disconnected)
    ));
    Ok(())
}

#[test]
fn one_preparation_keeps_its_display_across_images_and_scopes() -> Test {
    let reads = Arc::new(AtomicUsize::new(0));
    let display = |size| Display {
        size,
        reads: reads.clone(),
    };
    let app = App::builder()
        .with(previews::module())
        .with(png::ENCODER)
        .with(WEBP)
        .with(limit(Display::preview_size))
        .context(display(640))
        .build()?;
    let request = attachment(Preview::default());
    let prepare = app.bind(|p: &Previews| p.prepare(request.clone()))?;
    let plan = block_on(app.scope(async { prepare.run() }).with(display(320)))??;
    assert_eq!(plan.decision().max_side, 320);
    let cover = Image::new_rgba8(1280, 16);
    let first = block_on(app.scope(async { plan.render(&cover) }).with("fr"))??;
    assert_eq!(first.decision, *plan.decision());
    assert_eq!(png::decode(&first.bytes)?, thumbnail(&cover, 320)?);
    assert_eq!(reads.load(Ordering::Relaxed), 1);
    assert_eq!(prepare.run()?.decision().max_side, 512);
    drop(prepare);
    drop(app);
    assert_eq!(Arc::strong_count(&reads), 1);
    let sketch = Image::new_rgba8(20, 640);
    let second = plan.render(&sketch)?;
    assert_eq!(second.decision, first.decision);
    assert_eq!(png::decode(&second.bytes)?, thumbnail(&sketch, 320)?);
    assert_eq!(reads.load(Ordering::Relaxed), 2);
    Ok(())
}

#[test]
fn resizing_encoding_and_publication_take_independent_choices() -> Test {
    let root = tempfile::tempdir()?;
    let source = Image::new_rgba8(1280, 20);
    let version = Version(7);
    let app = App::builder()
        .with(previews::module())
        .with(png::ENCODER)
        .with(WEBP)
        .build()?;
    let send = app.run(|p: &Previews| p.prepare(attachment(Preview::default())))??;
    block_on(async {
        let inbox = kor_storage_file::open(root.path().join("inbox")).await?;
        let cdn = kor_storage_file::open(root.path().join("cdn")).await?;
        let message = send.render(&source)?;
        inbox.publish(version, Cursor::new(message.bytes)).await?;

        let small = thumbnail(&source, 256)?;
        let export = webp(&small)?;
        let from_offers = app.run(|p: &Previews| {
            p.render(
                &source,
                Preview::default().max_side(256).require(WEBP.format),
            )
        })??;
        assert_eq!(from_offers.bytes, export);
        cdn.publish(version, Cursor::new(export)).await?;
        let refused = cdn.publish(version, Cursor::new(vec![])).await.unwrap_err();
        assert_eq!(refused.kind(), ErrorKind::AlreadyExists);

        drop(cdn);
        drop(app);
        let cdn = kor_storage_file::open(root.path().join("cdn")).await?;
        let bytes = cdn.read(version).await?;
        assert_eq!(
            image::load_from_memory_with_format(&bytes, ImageFormat::WebP)?,
            small
        );
        assert_eq!(
            png::decode(&inbox.read(version).await?)?,
            thumbnail(&source, 512)?
        );
        Ok(())
    })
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
#[ignore = "measure scope, resolution and rendering separately"]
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
    let start = Instant::now();
    for _ in 0..100_000 {
        drop(black_box(app.scope(async {})));
    }
    println!("100,000 unpolled scopes: {:?}", start.elapsed());
    app.run(|p: &Previews| -> Result<_, Error> {
        let start = Instant::now();
        let prepared = p.prepare(Preview::default())?;
        println!("First preparation: {:?}", start.elapsed());
        let decision = prepared.decision();
        let payload = decision.encoder.format.capacity()
            + decision.requested.capacity() * size_of::<u32>()
            + decision.limits.capacity() * size_of::<(usize, u32)>();
        println!(
            "One plan: {} inline + {payload} heap bytes",
            size_of_val(&prepared)
        );
        let start = Instant::now();
        for _ in 0..100_000 {
            black_box(p.resolve(black_box(Preview::default()))?);
        }
        println!("100,000 fresh resolutions: {:?}", start.elapsed());
        let start = Instant::now();
        for _ in 0..100_000 {
            black_box(black_box(&prepared).decision());
        }
        println!("100,000 borrowed decisions: {:?}", start.elapsed());
        let source = Image::new_rgba8(1280, 10);
        let start = Instant::now();
        black_box(prepared.render(&source)?);
        println!("First prepared PNG: {:?}", start.elapsed());
        for reuse in [false, true] {
            let start = Instant::now();
            for _ in 0..1_000 {
                black_box(if reuse {
                    prepared.render(&source)?
                } else {
                    p.render(&source, Preview::default())?
                });
            }
            println!("1,000 PNGs (reuse = {reuse}): {:?}", start.elapsed());
        }
        Ok(())
    })??;
    assert_eq!(reads.load(Ordering::Relaxed), 101_001);
    Ok(())
}
