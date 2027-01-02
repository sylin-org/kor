#![forbid(unsafe_code)]
#![cfg(feature = "vector")]

use futures_executor::block_on;
use kor::{App, linqr::ScopeExt, prelude::*};
use kor_ai::{Embed, Vector};
use kor_data::{Container, Database, Record, Store, manage, prefix};
use kor_data_pgvector::pgvector;
use kor_data_relational::Value;
use search::{Error, Similar, index::indexed, text, using};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering::Relaxed},
};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
const HOME: Store = Store::named("home");
const AWAY: Store = Store::named("away");

#[entity]
#[linqr(note("kor.data", "name", "news.story"))]
struct Story {
    id: i64,
    title: String,
    visible: bool,
    open: bool,
}

struct Edition(&'static str);

fn story(id: i64, title: &str) -> Story {
    Story {
        id,
        title: title.into(),
        visible: true,
        open: true,
    }
}

async fn answers() -> Result<Vec<i64>, Error> {
    let rows = Story::records()
        .seal(&Story::rule(|s| s.visible))
        .query(|s| s.open)
        .similar_to("journey")
        .take(2)
        .await?;
    Ok(rows.into_iter().map(|s| s.id).collect())
}

// The two versions disagree on purpose. Count only record embeddings.
#[derive(Clone, Default)]
struct Model(Arc<AtomicUsize>, bool);

#[derive(Default)]
struct FailSecond(AtomicUsize);
impl Embed for FailSecond {
    async fn embed<const N: usize>(&self, text: &str) -> Result<Vector<N>, kor_ai::Error> {
        if text != "journey" && self.0.fetch_add(1, Relaxed) == 1 {
            return Err(kor_ai::Error::Refused);
        }
        Ok(Vector::new([1.; N]))
    }
}
impl Model {
    fn work(&self) -> usize {
        self.0.swap(0, Relaxed)
    }
}

impl Embed for Model {
    async fn embed<const N: usize>(&self, text: &str) -> Result<Vector<N>, kor_ai::Error> {
        if text != "journey" {
            self.0.fetch_add(1, Relaxed);
        }
        let x = match (text, self.1) {
            ("journey" | "secret" | "closed", _) => 0.,
            ("pack", false) | ("books", true) => 1.,
            ("train", _) => 2.,
            ("books", false) | ("pack", true) => 3.,
            _ => return Err(kor_ai::Error::InvalidInput),
        };
        Ok(Vector::new([x; N]))
    }
}

fn stories() -> kor::AppBuilder {
    let postgres = kor_data_postgres::module();
    let mut stories = manage::<Story>();
    stories.accept(&postgres);
    stories.install(
        App::builder()
            .with(kor::Module::from(postgres))
            .with(kor_data::module()),
    )
}

fn host(config: &str, model: &Model) -> Test<App> {
    Ok(search::install::<Story>(stories())
        .with(
            Database::new("postgres", config)
                .named(HOME)
                .create_if_missing(),
        )
        .with(
            Database::new("postgres", format!("{config} dbname=away"))
                .named(AWAY)
                .create_if_missing(),
        )
        .with(prefix(|e: &Edition| Some(e.0)))
        .with(text::<Story>(|s| s.title))
        .with(using::<1>(model.clone()).versioned("v1"))
        .context(HOME)
        .context(Edition("east"))
        .build()?)
}

async fn populate() -> Test {
    for (id, title) in [
        (1, "pack"),
        (2, "train"),
        (3, "pack"),
        (4, "secret"),
        (5, "closed"),
    ] {
        let mut row = story(id, title);
        row.visible = id != 4;
        row.open = id != 5;
        row.save().await?;
    }
    Ok(())
}

#[test]
fn rank_current_inputs_on_postgres_and_reopen_the_index() -> Test {
    let config = std::env::var("KOR_TEST_POSTGRES")?;
    let db = p1_relational::postgres();
    let model = Model::default();
    let index = |store| indexed::<Story, 1>(store, pgvector(config.clone()));
    block_on(async {
        db.run(|s| s.execute("CREATE DATABASE away", &[])).await?;
        let app = host(&config, &model)?;
        app.scope(populate()).await??;
        assert_eq!(model.work(), 0);
        let reference = app.scope(answers()).await??;
        assert_eq!(reference, [1, 3]);
        assert_eq!(model.work(), 3);

        // Two distinct misses in this space. Regardless of digest order,
        // the first success must stay private when the second is refused.
        assert!(matches!(
            app.scope(answers())
                .with(index(HOME))
                .with(using::<1>(FailSecond::default()).versioned("refusal"))
                .await?,
            Err(Error::Embedding(kor_ai::Error::Refused))
        ));
        let count = db
            .run(|s| {
                s.query(
                    "SELECT count(*) FROM public.__kor_vector_semantic_1_east_story",
                    &[],
                )
            })
            .await?;
        assert_eq!(count, [vec![Value::I64(0)]]);

        assert_eq!(app.scope(answers()).with(index(HOME)).await??, reference);
        assert_eq!(model.work(), 2);
        let points = db
            .run(|s| {
                s.query(
                    "SELECT point::text FROM public.__kor_vector_semantic_1_east_story ORDER BY 1",
                    &[],
                )
            })
            .await?;
        assert_eq!(
            points,
            [
                vec![Value::Text("[1]".into())],
                vec![Value::Text("[2]".into())]
            ]
        );

        // A previously eligible point must not compete after a revocation.
        app.scope(async {
            story(4, "secret").save().await?;
            assert_eq!(answers().await?, [4, 1]);
            let mut row = story(4, "secret");
            row.visible = false;
            row.save().await?;
            assert_eq!(answers().await?, [1, 3]);
            Test::Ok(())
        })
        .with(index(HOME))
        .await??;
        assert_eq!(model.work(), 1);

        // Remove ranking and change source data. Reinstall with no in-memory state.
        drop(app);
        let plain = host(&config, &model)?;
        plain.scope(story(1, "books").save()).await??;
        drop(plain);
        let app = host(&config, &model)?;
        assert_eq!(app.scope(answers()).with(index(HOME)).await??, [3, 2]);
        assert_eq!(model.work(), 1);
        assert_eq!(app.scope(answers()).with(index(HOME)).await??, [3, 2]);
        assert_eq!(model.work(), 0);
        db.run(|s| {
            s.execute(
                "DELETE FROM public.__kor_vector_semantic_1_east_story WHERE point::text = '[1]'",
                &[],
            )
        })
        .await?;
        assert_eq!(app.scope(answers()).with(index(HOME)).await??, [3, 2]);
        assert_eq!(model.work(), 1);

        let replacement = Model(model.0.clone(), true);
        assert!(matches!(
            app.scope(answers())
                .with(index(HOME))
                .with(using::<1>(replacement.clone()))
                .await?,
            Err(Error::Index)
        ));
        assert_eq!(
            app.scope(answers())
                .with(index(HOME))
                .with(using::<1>(replacement).versioned("v2"))
                .await??,
            [1, 2]
        );
        assert_eq!(model.work(), 3);
        assert_eq!(app.scope(answers()).with(index(HOME)).await??, [3, 2]);
        assert_eq!(model.work(), 0);

        // One physical index service, overlapping text and keys. Exercise
        // both a different name in this store and the same name in another.
        app.scope(populate()).with(Edition("west")).await??;
        assert_eq!(
            app.scope(answers())
                .with(Edition("west"))
                .with(index(HOME))
                .await??,
            reference
        );
        assert_eq!(model.work(), 2);
        app.scope(populate()).with(AWAY).await??;
        assert!(matches!(
            app.scope(answers()).with(AWAY).with(index(HOME)).await?,
            Err(Error::Index)
        ));
        assert_eq!(
            app.scope(answers()).with(AWAY).with(index(AWAY)).await??,
            reference
        );
        assert_eq!(model.work(), 2);
        let counts = db
            .run(|s| {
                s.query(
                    "SELECT (SELECT count(*) FROM public.__kor_vector_semantic_1_east_story),
                (SELECT count(*) FROM public.__kor_vector_semantic_1_west_story)",
                    &[],
                )
            })
            .await?;
        assert_eq!(counts, [vec![Value::I64(9), Value::I64(2)]]);

        // Refuse a damaged installation even when the record inputs are unchanged.
        db.run(|s| s.execute(
            "ALTER TABLE public.__kor_vector_semantic_1_east_story ALTER COLUMN point DROP NOT NULL",
            &[],
        )).await?;
        assert!(matches!(
            app.scope(answers()).with(index(HOME)).await?,
            Err(Error::Index)
        ));
        assert_eq!(app.scope(answers()).await??, [3, 2]);
        Ok(())
    })
}

#[test]
fn a_row_discriminator_cannot_be_recovered_from_the_layout() -> Test {
    let config = std::env::var("KOR_TEST_POSTGRES")?;
    let app = search::install::<Story>(stories())
        .with(
            Database::new("postgres", config.clone())
                .named(HOME)
                .create_if_missing(),
        )
        .with(Container::<Story>::discriminator("account", || {
            Ok("private".into())
        }))
        .with(text::<Story>(|s| s.title))
        .with(using::<1>(Model::default()).versioned("v1"))
        .with(indexed::<Story, 1>(HOME, pgvector(config)))
        .build()?;
    block_on(app.scope(async {
        populate().await?;
        assert!(matches!(answers().await, Err(Error::Index)));
        Test::Ok(())
    }))?
}
