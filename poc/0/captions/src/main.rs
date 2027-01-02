#![forbid(unsafe_code)]
//! Generate two illustrations, describe only their pixels and search the
//! captions. The application chooses how to draw, what to index and who may read.

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_ai::{Answer, Embed, Error as Inference, Vector};
use kor_ai_ollama::ollama;
use kor_data::{Manage, Record};
use kor_data_pgvector::pgvector;
use kor_data_vector::Space;
use kor_media::library::{Artwork, ArtworkId, Picture};
use kor_media::{png, thumbnail};
use linqr::{Under, guard::Permit};
use schemars::JsonSchema;
use serde::Deserialize;
use std::env;
use std::time::Instant;

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[derive(JsonSchema, Deserialize)]
#[serde(deny_unknown_fields)]
struct Label {
    shape: String,
    color: String,
    background: String,
}

#[entity]
struct Caption {
    id: ArtworkId,
    text: String,
    background: String,
    vision: String,
    embedding: String,
}

fn main() -> Test {
    block_on(run())
}

async fn run() -> Test {
    let port: u16 = env::var("KOR_TEST_OLLAMA_PORT")
        .unwrap_or_else(|_| "11434".into())
        .parse()?;
    let vision = ollama("qwen3-vl:2b-instruct").at_port(port);
    let text = ollama("all-minilm:latest").at_port(port);
    println!(
        "Using loopback Ollama, {}, {}",
        vision.model(),
        text.model()
    );
    let db = p1_relational::postgres();
    let files = db.table::<Artwork>()?;
    let captions = db.table::<Caption>()?;
    let search =
        Space::<Artwork, 384, _>::new("labels_minilm", pgvector(env::var("KOR_TEST_POSTGRES")?))?;
    files.ensure().await?;
    captions.ensure().await?;
    search.ensure().await?;
    let app = App::builder().store(files).store(captions).build()?;

    // A real refusal and an intentionally incompatible index dimension.
    let missing = ollama("kor-no-such-local-model:0").at_port(port);
    assert!(matches!(
        missing.embed::<384>("blue sky").await,
        Err(Inference::Refused)
    ));
    assert!(matches!(
        text.embed::<8>("blue sky").await,
        Err(Inference::InvalidOutput)
    ));
    println!("Refused an unavailable model and a mismatched embedding dimension");

    let mut expected = Vec::new();
    for request in ["a vivid red circle", "a solid blue triangle"] {
        let started = Instant::now();
        let original = p6_illustrator::draw(&vision, request).await?;
        let center = original.as_rgba8().unwrap().get_pixel(256, 256).0;
        println!("Requested {request}, drew an icon with center {center:?}");
        let encoded = png::encode(&original)?;
        let views = p4_assets::recipe(&png::decode(&encoded)?, |source| thumbnail(source, 224))?;
        assert_eq!(views.preview.width(), 320);
        let work = app
            .scope(Picture::from_png("Study", encoded.clone())?.save())
            .await??;
        let committed = Instant::now();

        // A second call gets no title, original request or drawing specification.
        let label: Label = vision
            .describe(
                &png::encode(&views.sample)?,
                "Identify this icon. Use one ordinary English word for each field.",
            )
            .await?;
        let caption = Caption {
            id: work.id,
            text: format!("{} {}", label.color.trim(), label.shape.trim()),
            background: label.background,
            vision: vision.model().to_owned(),
            embedding: text.model().to_owned(),
        };
        println!(
            "Synthetic fixture {} indexed as {:?}",
            expected.len() + 1,
            caption.text
        );
        assert!(!label.color.trim().is_empty() && !label.shape.trim().is_empty());
        let saved_text = caption.text.clone();
        let point: Vector<384> = text.embed(&saved_text).await?;
        app.scope(caption.save()).await??;
        assert!(
            app.scope(search.nearest(point, &[work.id], 1))
                .await??
                .is_empty()
        );
        app.scope(search.put(work.id, point)).await??;
        let visible = app.scope(search.nearest(point, &[work.id], 1)).await??;
        assert_eq!(visible, [(work.id, 0.0)]);
        println!(
            "Indexed illustration {} after {} ms, including {} ms from save to visible",
            expected.len() + 1,
            started.elapsed().as_millis(),
            committed.elapsed().as_millis()
        );
        expected.push((work.id, encoded, saved_text));
    }
    // Reopen through a different host. Only the selected description fields
    // were embedded. Query wording is independent of the generated text.
    let host = App::builder()
        .read_from(db.table::<Artwork>()?)
        .read_from(db.table::<Caption>()?)
        .build()?;
    host.scope(async {
        let permit = Permit::from(Artwork::rule(|a| a.image.title == "Study"));
        let ids = Artwork::records()
            .under(&permit)
            .select(|a| a.id)
            .all()
            .await?;
        assert_eq!(ids.len(), 2);
        for (question, (id, original, saved_text)) in
            ["a round red mark", "a three-sided blue icon"]
                .into_iter()
                .zip(expected)
        {
            // Report relevance independently. A well-formed answer may be wrong.
            let hits = search.nearest(text.embed(question).await?, &ids, 1).await?;
            assert_eq!(hits.len(), 1);
            let rank = if hits[0].0 == id { "match" } else { "miss" };
            println!(
                "First result for {question} was a {rank}, distance {:.6}",
                hits[0].1
            );

            // Require an actual round trip using the text we chose to index.
            let found = search
                .nearest(text.embed(&saved_text).await?, &ids, 1)
                .await?;
            assert_eq!(found.len(), 1);
            assert_eq!(
                found[0].0, id,
                "the indexed captions must distinguish both pictures"
            );
            let work = Artwork::records()
                .under(&permit)
                .find(found[0].0)
                .await?
                .ok_or("permission changed")?;
            assert_eq!(&*work.image.bytes.open().await?, original);
            let label = Caption::get(work.id).require().await?;
            assert_eq!(label.vision, vision.model());
            assert_eq!(label.embedding, text.model());
            assert_eq!(label.text, saved_text);
            println!(
                "Reopened original by indexed text, distance {:.6}",
                found[0].1
            );
        }
        Test::Ok(())
    })
    .await?
}
