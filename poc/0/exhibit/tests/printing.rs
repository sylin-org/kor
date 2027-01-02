#![forbid(unsafe_code)]
//! A gallery asks for a finished print. No stage publishes a release.

#[path = "printing/steps.rs"]
mod steps;

use futures_executor::block_on;
use kor::{App, LinqSource, Scope, entity};
use kor_ai_ollama::ollama;
use kor_data::{Error, Manage, Record, Refused};
use kor_media::{
    GenericImageView, Image, RgbaImage,
    library::{Artwork, Picture},
    thumbnail,
};
use p7_poster::{Poster, RenderError};
use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use steps::{Design, PrintPage, Render};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
type Print = Artwork;

// The campaign's gallery preference is a host choice. Store only the design input.
#[entity]
struct Brief {
    id: i64,
    headline: String,
    subject: String,
}

const TITLE: &str = "Market print";
const SUPPLIED: &[&str] = &["read", "render", "encode print", "save"];
const GENERATED: &[&str] = &[
    "read",
    "draw",
    "encode original",
    "render",
    "encode print",
    "save",
];

#[derive(Clone, Default)]
struct Trace(Arc<Mutex<Vec<(&'static str, Duration)>>>);

async fn timed<F: Future>(step: &'static str, future: F) -> F::Output {
    let start = Instant::now();
    let result = future.await;
    let elapsed = start.elapsed();
    Scope::get::<Trace>()
        .unwrap()
        .0
        .lock()
        .unwrap()
        .push((step, elapsed));
    result
}

impl Trace {
    fn expect(&self, steps: &[&str]) {
        let events = std::mem::take(&mut *self.0.lock().unwrap());
        eprintln!("{events:?}");
        assert_eq!(events.iter().map(|e| e.0).collect::<Vec<_>>(), steps);
    }
}

fn upload() -> Check<Picture> {
    let pixels = RgbaImage::from_raw(20, 14, [80, 40, 200, 255].repeat(280)).unwrap();
    Ok(Picture::encode("Violet", &pixels.into())?)
}

async fn open(home: &Path, trace: &Trace, writable: bool) -> Check<App> {
    let db = p1_relational::sqlite(home);
    let briefs = db.table::<Brief>()?;
    let posters = db.table::<Poster>()?;
    let works = db.table::<Artwork>()?;
    let app = App::builder().context(trace.clone());
    if writable {
        briefs.ensure().await?;
        posters.ensure().await?;
        works.ensure().await?;
        Ok(app.store(briefs).store(posters).store(works).build()?)
    } else {
        Ok(app
            .read_from(briefs)
            .read_from(posters)
            .read_from(works)
            .build()?)
    }
}

async fn seed(app: &App, headline: &str) -> Check {
    app.scope(
        Brief {
            id: 1,
            headline: headline.to_owned(),
            subject: "a red circle".into(),
        }
        .save(),
    )
    .await??;
    Ok(())
}

async fn verify(home: &Path, prints: &[Print]) -> Check {
    let trace = Trace::default();
    let reader = open(home, &trace, false).await?;
    reader
        .scope(async {
            assert_eq!(Brief::records().all().await?.len(), 1);
            assert!(Poster::records().all().await?.is_empty());
            let works = Artwork::records().all().await?;
            assert_eq!(works.len(), prints.len());
            for saved in prints {
                let stored = works.iter().find(|w| w.id == saved.id).unwrap();
                assert_eq!(stored.image.title, TITLE);
                let page = stored.image.open().await?;
                assert_eq!(page.dimensions(), (864, 1080));
                assert_eq!(page, saved.image.open().await?);
            }
            Check::Ok(())
        })
        .await?
}

#[test]
fn supplied_prints() -> Check {
    let home = p1_relational::scratch()?;
    block_on(async {
        let trace = Trace::default();
        let input = upload()?;
        let build = || {
            Brief::get(1)
                .require()
                .poster(input.clone())
                .render()
                .save_print(TITLE)
        };
        drop(build());
        let pending = build();
        let app = open(home.path(), &trace, true).await?;
        seed(&app, "Night Market").await?;
        trace.expect(&[]);

        let plain = app
            .scope(async {
                let brief = timed("read", Brief::get(1).require()).await?;
                let poster = brief.poster(input.clone());
                let page = timed("render", poster.render()).await?;
                steps::save_print(&page, TITLE).await
            })
            .await??;
        trace.expect(SUPPLIED);
        let named = app.scope(steps::print(1, input.clone(), TITLE)).await??;
        trace.expect(SUPPLIED);
        let chain = app.scope(pending).await??;
        trace.expect(SUPPLIED);
        assert_ne!(chain.id, named.id);
        let page = plain.image.open().await?;
        assert_eq!(page, chain.image.open().await?);
        assert_eq!(page, named.image.open().await?);
        drop(app);
        verify(home.path(), &[plain, named, chain]).await
    })?;
    Ok(home.close()?)
}

#[test]
fn preview_under_the_polling_host_then_reuse_one_page() -> Check {
    let first = p1_relational::scratch()?;
    let second = p1_relational::scratch()?;
    block_on(async {
        let (a, b) = (Trace::default(), Trace::default());
        let east = open(first.path(), &a, true).await?;
        let west = open(second.path(), &b, true).await?;
        seed(&east, "").await?;
        seed(&west, "Night Market").await?;
        let picture = upload()?;
        let preview = || Brief::get(1).require().poster(picture.clone()).render();
        let pending = east.run(preview)?;
        a.expect(&[]);
        let page = west.scope(pending).await??;
        b.expect(&["read", "render"]);
        let large = thumbnail(&page, 320)?;
        let small = thumbnail(&page, 64)?;
        assert_eq!(large.dimensions(), (256, 320));
        assert_eq!(small.dimensions(), (51, 64));
        b.expect(&[]);
        assert_eq!(thumbnail(&west.scope(preview()).await??, 320)?, large);
        assert_eq!(thumbnail(&west.scope(preview()).await??, 64)?, small);
        b.expect(&["read", "render", "read", "render"]);
        let failed = east
            .scope(
                Brief::get(1)
                    .require()
                    .poster(upload()?)
                    .render()
                    .save_print(TITLE),
            )
            .await?
            .err()
            .unwrap();
        assert!(matches!(
            failed.downcast_ref::<RenderError>(),
            Some(RenderError::EmptyTitle)
        ));
        a.expect(&["read", "render"]);
        let missing = west
            .scope(
                Brief::get(2)
                    .require()
                    .poster(upload()?)
                    .render()
                    .save_print(TITLE),
            )
            .await?
            .err()
            .unwrap();
        assert!(matches!(
            missing.downcast_ref::<Error>(),
            Some(Error::NotFound)
        ));
        b.expect(&["read"]);
        verify(first.path(), &[]).await?;
        verify(second.path(), &[]).await
    })?;
    first.close()?;
    Ok(second.close()?)
}

#[test]
fn encode_failure_skips_the_save() -> Check {
    let home = p1_relational::scratch()?;
    block_on(async {
        let trace = Trace::default();
        let app = open(home.path(), &trace, true).await?;
        seed(&app, "Market").await?;
        // PNG cannot represent floating-point samples.
        let bad = async { Check::Ok(Image::new_rgb32f(8, 8)) };
        let err = app.scope(bad.save_print(TITLE)).await?.err().unwrap();
        assert!(err.is::<kor_media::ImageError>());
        trace.expect(&["encode print"]);
        verify(home.path(), &[]).await
    })?;
    Ok(home.close()?)
}

#[test]
#[ignore = "needs an installed model on the loopback Ollama service"]
fn local_artist() -> Check {
    let home = p1_relational::scratch()?;
    let model = std::env::var("KOR_TEST_ARTIST").unwrap_or_else(|_| "qwen3:4b-instruct".into());
    let port = std::env::var("KOR_TEST_OLLAMA_PORT")
        .unwrap_or_else(|_| "11434".into())
        .parse()?;
    let artist = ollama(model).at_port(port);
    block_on(async {
        let trace = Trace::default();
        let app = open(home.path(), &trace, true).await?;
        seed(&app, "Night Market").await?;
        let build = || {
            Brief::get(1)
                .require()
                .generate_poster(&artist)
                .render()
                .save_print(TITLE)
        };
        drop(build());
        trace.expect(&[]);
        let missing = ollama("kor-test-absent-model").at_port(port);
        let failed = app
            .scope(
                Brief::get(1)
                    .require()
                    .generate_poster(&missing)
                    .render()
                    .save_print(TITLE),
            )
            .await?
            .err()
            .unwrap();
        assert!(failed.is::<kor_ai::Error>());
        trace.expect(&["read", "draw"]);
        verify(home.path(), &[]).await?;

        let plain = app
            .scope(async {
                let brief = timed("read", Brief::get(1).require()).await?;
                let poster = brief.generate_poster(&artist).await?;
                let page = timed("render", poster.render()).await?;
                steps::save_print(&page, TITLE).await
            })
            .await??;
        trace.expect(GENERATED);
        let named = app
            .scope(steps::generate_print(1, &artist, TITLE))
            .await??;
        trace.expect(GENERATED);
        let chain = app.scope(build()).await??;
        trace.expect(GENERATED);

        let reader = open(home.path(), &trace, false).await?;
        let failure = reader.scope(build()).await?.err().unwrap();
        trace.expect(GENERATED);
        let refused = failure.downcast::<Refused<Artwork>>()?;
        assert!(matches!(refused.reason, Error::ReadOnly));
        let id = refused.proposal.id;
        assert!(reader.scope(Artwork::get(id)).await??.is_none());
        let retry = app.scope(refused.proposal.insert()).await??;
        assert_eq!(retry.id, id);
        trace.expect(&[]);
        drop(reader);
        drop(app);
        verify(home.path(), &[plain, named, chain, retry]).await
    })?;
    Ok(home.close()?)
}

#[test]
fn borrow_a_layout_and_retry_only_the_refused_write() -> Check {
    let home = p1_relational::scratch()?;
    block_on(async {
        let trace = Trace::default();
        let app = open(home.path(), &trace, true).await?;
        seed(&app, "").await?;
        let reader = open(home.path(), &trace, false).await?;
        let mut poster = reader
            .scope(Brief::get(1).require().poster(upload()?))
            .await??;
        let id = poster.id;
        // The opaque future here belongs to Poster. Its error survives the extension.
        let failed = reader
            .scope(poster.render().save_print(TITLE))
            .await?
            .err()
            .unwrap();
        assert!(matches!(
            failed.downcast_ref::<RenderError>(),
            Some(RenderError::EmptyTitle)
        ));
        trace.expect(&["read"]);
        poster.title = "Night Market".into();
        let title = TITLE.to_owned();
        let failed = reader
            .scope(poster.render().save_print(&title))
            .await?
            .err()
            .unwrap();
        trace.expect(&["encode print", "save"]);
        assert_eq!(poster.id, id);
        let refusal = failed.downcast::<Refused<Artwork>>()?;
        assert!(matches!(refusal.reason, Error::ReadOnly));
        let key = refusal.proposal.id;
        let bytes = refusal.proposal.image.bytes.open().await?;
        assert!(reader.scope(Artwork::get(key)).await??.is_none());
        let kept = app.scope(refusal.proposal.insert()).await??;
        assert_eq!(kept.id, key);
        assert_eq!(kept.image.bytes.open().await?, bytes);
        trace.expect(&[]);
        drop(reader);
        drop(app);
        verify(home.path(), &[kept]).await
    })?;
    Ok(home.close()?)
}
