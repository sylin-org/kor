#![forbid(unsafe_code)]

use kor::prelude::*;
use kor_data::{Database, Record, Store, manage};
use p1_domain::Todo;
#[cfg(feature = "semantic")]
use search::Similar;

type ResultOf<T = ()> = Result<T, Box<dyn std::error::Error>>;
const HOME: Store = Store::named("home");

fn main() -> ResultOf {
    let dir = p1_relational::scratch()?;
    let path = dir.path().join("tasks.sqlite");
    let app = kor::app!(using = [manage::<Todo>().prefer(HOME)])?.with(
        Database::new("sqlite", path.to_string_lossy())
            .named(HOME)
            .create_if_missing(),
    );
    #[cfg(feature = "semantic")]
    let app = {
        let port = std::env::var("KOR_TEST_OLLAMA_PORT")
            .unwrap_or_else(|_| "11434".into())
            .parse()?;
        let model = ollama::ollama("all-minilm:latest").at_port(port);
        let engine = search::using::<384>(model).memoize(16);
        #[cfg(feature = "indexed")]
        let engine = engine.versioned(std::env::var("KOR_TEST_EMBEDDING_PROFILE")?);
        search::install::<Todo>(app)
            .with(search::text::<Todo>(|t| t.title))
            .with(engine)
    };
    #[cfg(feature = "indexed")]
    let app = app.with(search::index::indexed::<Todo, 384>(
        HOME,
        pgvector::pgvector(std::env::var("KOR_TEST_POSTGRES")?),
    ));
    futures_executor::block_on(app.build()?.scope(run()))??;
    dir.close()?;
    Ok(())
}

async fn run() -> ResultOf {
    for (label, done) in [
        ("Water the garden", false),
        ("Reserve a flight to Lisbon", false),
        ("Repair the kitchen sink", false),
        ("Air travel", true),
    ] {
        new!(Todo {
            title: label.into(),
            done: done
        })
        .save()
        .await?;
    }
    let open = Todo::query(|t| !t.done);
    #[cfg(feature = "semantic")]
    let results = open.similar_to("Air travel").take(1).await?;
    #[cfg(not(feature = "semantic"))]
    let results = open.all().await?;
    for todo in &results {
        println!("{}", todo.title);
    }
    Ok(())
}
