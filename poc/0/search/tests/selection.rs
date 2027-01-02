#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{App, AppBuilder, Module, linqr::ScopeExt, prelude::*};
use kor_ai::{Embed, Vector};
use kor_data::{DATABASE, Database, Record, Store, WriteQuery, manage, partition};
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
fn search_participates_in_composition_and_reports_both_conflicting_declarations() -> Test {
    let host = || {
        search::install::<Todo>(App::builder())
            .with(Module::new().with(search::text::<Todo>(|t| t.title)))
            .with(search::using::<3>(Model::default()))
    };
    let app = host().build()?;
    assert!(
        app.capabilities().iter().any(|c| c.context
            && c.rust_type.contains("search::")
            && c.rust_type.contains("Text<"))
    );
    let duplicate = host().with(search::text::<Todo>(|t| t.title)).build();
    let Err(kor::CompositionError::Assembly { source, .. }) = duplicate else {
        panic!("duplicate text must prevent startup")
    };
    let Some(search::Error::Duplicate(input, first, second)) = source.downcast_ref() else {
        panic!("expected both declaration sites")
    };
    assert!(input.contains("Text<"));
    assert_ne!(first.line(), second.line());
    assert!(
        host()
            .with(search::using::<3>(Model::default()))
            .build()
            .is_err()
    );
    Ok(())
}

#[test]
fn a_borrowed_permit_controls_the_window_and_can_refuse_inference() -> Test {
    use linqr::{
        Under,
        entity::ColumnDef,
        guard::{AccessDecision, ColumnUsage, Guard, GuardContributor, Permit},
    };
    struct Titles;
    impl GuardContributor<bool> for Titles {
        fn check_column(
            &self,
            field: &ColumnDef,
            usage: ColumnUsage,
            approved: &bool,
        ) -> AccessDecision {
            if !approved && field.path == ["title"] && usage == ColumnUsage::Project {
                AccessDecision::Deny("not searchable".into())
            } else {
                AccessDecision::Permit
            }
        }
    }
    let dir = p1_relational::scratch()?;
    let model = Model::default();
    let app = search::install::<Todo>(plain())
        .with(file(dir.path(), EAST))
        .with(search::text::<Todo>(|t| t.title))
        .with(search::using::<3>(model.clone()))
        .build()?;
    block_on(
        app.scope(async {
            seed().await?;
            let guard = Guard::new().with(Titles);
            let hidden = TodoId(Uuid::from_u128(1));
            let allowed = Permit::from(Todo::rule(|t| t.id != hidden));
            let search = async |permission: &bool| {
                Todo::records()
                    .under(&allowed)
                    .under(guard.on::<Todo>(permission))
                    .query(|t| !t.done)
                    .order_by(|t| t.id)
                    .skip(1)
                    .take(2)
                    .similar_to("travel")
                    .take(2)
                    .await
            };
            assert!(matches!(
                search(&false).await,
                Err(search::Error::Selection)
            ));
            assert!(model.inputs().is_empty());
            let rows = search(&true).await?;
            assert_eq!(
                rows.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(),
                ["tickets", "pack"]
            );
            assert_eq!(model.inputs(), ["pack", "tickets", "travel"]);
            Test::Ok(())
        })
        .with(EAST),
    )??;
    dir.close()?;
    Ok(())
}

#[test]
fn ranking_inherits_allocation_partition_visibility_and_predicate() -> Test {
    struct Allocation(Store);
    let dir = p1_relational::scratch()?;
    let model = Model::default();
    let app = search::install::<Todo>(plain())
        .with(file(dir.path(), EAST))
        .with(file(dir.path(), WEST))
        .with(DATABASE.from(|a: &Allocation| Some(a.0.clone())))
        .with(search::text::<Todo>(|t| t.title))
        .with(search::using::<3>(model.clone()))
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
    let app = search::install::<Todo>(plain())
        .with(file(dir.path(), EAST))
        .with(search::text::<Todo>(|t| t.title))
        .with(search::using::<3>(model.clone()).memoize(32))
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

    let app = search::install::<Todo>(plain())
        .with(search::using::<3>(model.clone()).memoize(32))
        .with(search::text::<Todo>(|t| t.title))
        .with(file(dir.path(), WEST))
        .build()?;
    assert_eq!(block_on(app.scope(ranked(1)).with(WEST))??, ["tickets"]);
    assert_eq!(model.inputs(), ["pack", "paint", "tickets", "travel"]);
    dir.close()?;
    Ok(())
}

#[test]
fn presentation_does_not_authorize_ranking_or_change_a_typed_value() -> Test {
    use kor_data::Manage;
    use linqr::{
        Under,
        guard::{Guard, GuardedError, Mask},
    };
    use search::Error;
    #[entity]
    struct Contact {
        id: i64,
        #[linqr(note("guard", "veil", "email"))]
        email: String,
        name: String,
    }
    let dir = p1_relational::scratch()?;
    let db = p1_relational::sqlite(dir.path());
    let table = db.table::<Contact>()?;
    block_on(table.ensure())?;
    let model = Model::default();
    let host = |table| {
        search::install::<Contact>(App::builder().store(table))
            .with(search::using::<3>(model.clone()))
    };
    let app = host(table)
        .with(search::text::<Contact>(|c| c.email))
        .build()?;
    let names = host(db.table::<Contact>()?)
        .with(search::text::<Contact>(|c| c.name))
        .build()?;
    let permit = Guard::allow_unclassified().with(Mask).on::<Contact>(&());
    let address = "alice@example.org";
    let contacts = || Contact::records().under(&permit).query(|c| c.id > 0);
    block_on(async {
        app.scope(async {
            Contact {
                id: 1,
                name: "Alice".into(),
                email: address.into(),
            }
            .save()
            .await?;
            assert!(matches!(
                Contact::records()
                    .under(&permit)
                    .query(|c| c.email == address)
                    .all()
                    .await,
                Err(GuardedError::Denied(_))
            ));
            assert_eq!(contacts().all().await?[0].email, address);
            let found = Contact::find_many([1]).within(contacts()).await?;
            assert_eq!(found[0].as_ref().unwrap().email, address);
            assert!(
                matches!(
                    contacts().similar_to("travel").take(1).await,
                    Err(Error::Selection)
                ),
                "ranked a masked address"
            );
            assert!(model.calls.lock().unwrap().is_empty());
            Test::Ok(())
        })
        .await??;
        let hits = names
            .scope(contacts().similar_to("travel").take(1))
            .await??;
        assert_eq!(hits[0].name, "Alice");
        assert_eq!(*model.calls.lock().unwrap(), ["travel", "Alice"]);
        Test::Ok(())
    })
}

#[test]
fn only_winners_need_a_decodable_payload() -> Test {
    use kor_data::Manage;
    #[entity]
    struct Article {
        #[linqr(key)]
        edition: i64,
        #[linqr(key)]
        number: i64,
        title: String,
        body: String,
    }
    let dir = p1_relational::scratch()?;
    let db = p1_relational::sqlite(dir.path());
    let table = db.named_table::<Article>("articles")?;
    block_on(table.ensure())?;
    let model = Model {
        alternate: true,
        ..Default::default()
    };
    let app = search::install::<Article>(App::builder().store(table))
        .with(search::using::<3>(model.clone()))
        .with(search::text::<Article>(|a| a.title))
        .build()?;
    Connection::open(dir.path().join("records.sqlite"))?.execute_batch(
        "INSERT INTO articles(edition, number, title, body) VALUES
         (1, 3, 'pack', CAST(x'ff' AS TEXT)), (2, 3, 'paint', 'ok'), (3, 3, 'other', 'outside')",
    )?;
    block_on(app.scope(async {
        let page = || {
            Article::records()
                .order_by(|a| a.edition)
                .take(2)
                .query(|a| a.number == 3)
        };
        assert!(page().all().await.is_err());
        let hits = page().similar_to("travel").take(1).await?;
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].edition, hits[0].body.as_str()), (2, "ok"));
        assert_eq!(*model.calls.lock().unwrap(), ["travel", "pack", "paint"]);
        Test::Ok(())
    }))?
}
