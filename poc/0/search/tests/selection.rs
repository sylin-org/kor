#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{App, AppBuilder, Module, linqr::ScopeExt, prelude::*};
use kor_ai::{Embed, Vector};
use kor_data::{Database, Record, Store, WriteQuery, manage, partition, source};
use linqr::Uuid;
use p1_domain::{Todo, TodoId};
use rusqlite::{Connection, OpenFlags};
use search::Similar;
use std::{
    path::Path,
    sync::{Arc, Mutex},
};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
const EAST: Store = Store::named("east");
const WEST: Store = Store::named("west");

fn file(dir: &Path, store: Store) -> Database {
    Database::new("sqlite", dir.join(store.name()).to_string_lossy())
        .named(store)
        .create_if_missing()
}

fn plain() -> AppBuilder {
    let sqlite = kor_data_sqlite::module();
    let mut todos = manage::<Todo>();
    todos.accept(&sqlite);
    let builder = App::builder()
        .with(Module::from(sqlite))
        .with(kor_data::module());
    todos.install(builder)
}

fn todo(key: u128, title: &str) -> Todo {
    Todo {
        id: TodoId(Uuid::from_u128(key)),
        title: title.into(),
        done: false,
    }
}

async fn seed() -> Test {
    todo(1, "private").save().await?;
    Todo {
        done: true,
        ..todo(2, "finished")
    }
    .save()
    .await?;
    todo(3, "paint").save().await?;
    todo(5, "pack").save().await?;
    todo(4, "tickets").save().await?;
    Ok(())
}

// Both the hidden record and the completed task would beat either tied hit.
fn eligible() -> linqr::Query<kor_data::Records<Todo>> {
    let hidden = TodoId(Uuid::from_u128(1));
    Todo::records()
        .seal(&Todo::rule(|t| t.id != hidden))
        .query(|t| !t.done)
}

async fn ranked(limit: usize) -> Test<Vec<String>> {
    let hits = eligible().similar_to("travel").take(limit).await?;
    Ok(hits.into_iter().map(|todo| todo.title).collect())
}

#[derive(Clone, Default)]
struct Model {
    alternate: bool,
    calls: Arc<Mutex<Vec<String>>>,
}

impl Model {
    fn inputs(&self) -> Vec<String> {
        let mut inputs = std::mem::take(&mut *self.calls.lock().unwrap());
        inputs.sort();
        inputs
    }
}

impl Embed for Model {
    async fn embed<const N: usize>(&self, text: &str) -> Result<Vector<N>, kor_ai::Error> {
        self.calls.lock().unwrap().push(text.into());
        let x = match text {
            "travel" if self.alternate => 3.,
            "paint" => 3.,
            "tickets" | "pack" => 2.,
            _ => 1.,
        };
        Ok(Vector::new([x; N]))
    }
}

fn column(dir: &Path, store: Store, sql: &str) -> Test<Vec<String>> {
    let db = Connection::open_with_flags(dir.join(store.name()), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    Ok(db
        .prepare(sql)?
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?)
}

#[test]
fn ranking_inherits_allocation_partition_visibility_and_predicate() -> Test {
    struct Allocation(Store);
    let dir = p1_relational::scratch()?;
    let model = Model::default();
    let app = plain()
        .with(file(dir.path(), EAST))
        .with(file(dir.path(), WEST))
        .with(source(|a: &Allocation| &a.0))
        .context(search::text(|t: &Todo| &t.title))
        .context(search::using::<3>(model.clone()))
        .build()?;
    block_on(async {
        app.scope(seed()).with(Allocation(EAST)).await??;
        app.scope(todo(4, "west").save())
            .with(Allocation(WEST))
            .await??;
        app.scope(partition("archive").scope(todo(4, "past").save()))
            .with(Allocation(EAST))
            .await???;
        assert!(model.inputs().is_empty());

        app.scope(async {
            assert!(ranked(0).await?.is_empty());
            assert!(
                eligible()
                    .query(|t| t.done)
                    .similar_to("travel")
                    .take(1)
                    .await?
                    .is_empty()
            );
            assert!(model.inputs().is_empty());
            assert_eq!(ranked(2).await?, ["tickets", "pack"]);
            assert_eq!(model.inputs(), ["pack", "paint", "tickets", "travel"]);
            assert_eq!(ranked(1).await?, ["tickets"]);
            assert!(model.inputs().is_empty());

            let other = Model {
                alternate: true,
                ..Model::default()
            };
            app.scope(async {
                for _ in 0..2 {
                    assert_eq!(ranked(1).await?, ["paint"]);
                    assert_eq!(other.inputs(), ["pack", "paint", "tickets", "travel"]);
                }
                Test::Ok(())
            })
            .with(search::using::<3>(other.clone()))
            .await??;
            assert_eq!(ranked(1).await?, ["tickets"]);
            assert!(model.inputs().is_empty());
            todo(3, "passport").save().await?;
            assert!(model.inputs().is_empty());
            assert_eq!(ranked(1).await?, ["passport"]);
            assert_eq!(model.inputs(), ["passport"]);
            Test::Ok(())
        })
        .with(Allocation(EAST))
        .with(search::using::<3>(model.clone()).memoize(32))
        .await??;

        let west = app.scope(ranked(3)).with(Allocation(WEST)).await??;
        assert_eq!(west, ["west"]);
        assert_eq!(model.inputs(), ["travel", "west"]);
        let past = app
            .scope(partition("archive").scope(ranked(3)))
            .with(Allocation(EAST))
            .await???;
        assert_eq!(past, ["past"]);
        assert_eq!(model.inputs(), ["past", "travel"]);
        Test::Ok(())
    })?;
    assert_eq!(
        column(dir.path(), EAST, "SELECT title FROM todos ORDER BY title")?,
        ["finished", "pack", "passport", "private", "tickets"]
    );
    assert_eq!(
        column(dir.path(), EAST, "SELECT title FROM todos__k_parchive")?,
        ["past"]
    );
    assert_eq!(
        column(dir.path(), WEST, "SELECT title FROM todos")?,
        ["west"]
    );
    dir.close()?;
    Ok(())
}

#[test]
fn removing_search_leaves_a_sealed_copy_usable_after_restoration() -> Test {
    let dir = p1_relational::scratch()?;
    let schema = |store| {
        column(
            dir.path(),
            store,
            "SELECT sql FROM sqlite_schema WHERE sql IS NOT NULL ORDER BY name",
        )
    };
    let app = plain().with(file(dir.path(), EAST)).build()?;
    block_on(app.scope(seed()).with(EAST))??;
    let original = schema(EAST)?;
    drop(app);

    let model = Model::default();
    let app = plain()
        .with(file(dir.path(), EAST))
        .context(search::text(|t: &Todo| &t.title))
        .context(search::using::<3>(model.clone()).memoize(32))
        .build()?;
    assert_eq!(block_on(app.scope(ranked(1)).with(EAST))??, ["tickets"]);
    assert_eq!(model.inputs().len(), 4);
    drop(app);
    assert_eq!(schema(EAST)?, original);

    // Only the transfer host has explicit access to both endpoints.
    let app = plain()
        .with(file(dir.path(), EAST))
        .with(file(dir.path(), WEST))
        .build()?;
    assert!(matches!(
        block_on(
            app.scope(eligible().similar_to("travel").take(1))
                .with(EAST)
        )?,
        Err(search::Error::Configuration)
    ));
    let copy = eligible().with(EAST).insert().with(WEST);
    assert_eq!(block_on(app.scope(copy))??, 3);
    drop(app);
    assert_eq!(schema(WEST)?, original);
    assert_eq!(
        column(dir.path(), WEST, "SELECT title FROM todos ORDER BY title")?,
        ["pack", "paint", "tickets"]
    );
    assert!(model.inputs().is_empty());

    let app = plain()
        .context(search::using::<3>(model.clone()).memoize(32))
        .context(search::text(|t: &Todo| &t.title))
        .with(file(dir.path(), WEST))
        .build()?;
    assert_eq!(block_on(app.scope(ranked(1)).with(WEST))??, ["tickets"]);
    assert_eq!(model.inputs(), ["pack", "paint", "tickets", "travel"]);
    dir.close()?;
    Ok(())
}
