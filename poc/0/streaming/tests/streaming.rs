#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Database, Error, QueryChoice, Record, WriteQuery, manage, partition, store};
use mongodb::{
    bson::{Document, doc},
    sync::Client,
};
use rusqlite::Connection;
use std::path::Path;

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[entity]
#[derive(Debug, PartialEq)]
#[linqr(note("kor.data", "name", "data.schedule.todo"))]
struct Todo {
    id: i64,
    title: String,
    completed: bool,
}

fn todo(id: i64) -> Todo {
    Todo {
        id,
        title: format!("Draft #{id}"),
        completed: id % 2 == 0,
    }
}

fn host(path: &Path, uri: &str, database: &str) -> Test<App> {
    Ok(kor::app!(using = [manage::<Todo>().prefer(store("home"))])?
        .with(
            Database::new("sqlite", path.to_string_lossy())
                .named(store("home"))
                .create_if_missing(),
        )
        .with(
            Database::new("mongodb", uri)
                .database(database)
                .named(store("cold"))
                .create_if_missing(),
        )
        .build()?)
}

fn sqlite_rows(db: &Connection, table: &str) -> Test<Vec<Todo>> {
    let key: String = db.query_row(
        "SELECT name FROM pragma_table_info(?) WHERE pk = 1",
        [table],
        |row| row.get(0),
    )?;
    assert_eq!(key, "id");
    let mut query = db.prepare(&format!(
        "SELECT id, title, completed FROM {table} ORDER BY id"
    ))?;
    let rows = query.query_map([], |row| {
        Ok(Todo {
            id: row.get(0)?,
            title: row.get(1)?,
            completed: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn inspect_mongo(db: &mongodb::sync::Database, expected: &[Todo]) -> Test {
    let mut names = db.list_collection_names().run()?;
    names.sort();
    assert_eq!(names, ["__kor_writers", "data.schedule.todo"]);
    let records = db.collection::<Document>("data.schedule.todo");
    let indexes = records
        .list_indexes()
        .run()?
        .collect::<Result<Vec<_>, _>>()?;
    assert!(indexes.iter().any(|index| {
        index.keys == doc! {"id": 1} && index.options.as_ref().and_then(|o| o.unique) == Some(true)
    }));
    let mut rows = records.find(doc! {}).sort(doc! {"id": 1}).run()?;
    for todo in expected {
        let mut row = rows.next().expect("missing document")?;
        assert!(row.remove("_id").is_some());
        assert_eq!(
            &row,
            &doc! {"id": todo.id, "title": &todo.title, "completed": todo.completed}
        );
    }
    assert!(rows.next().is_none());
    Ok(())
}

#[test]
fn deferred_copy_and_filtered_return_keep_their_own_stores_and_partitions() -> Test {
    let dir = p1_relational::scratch()?;
    let path = dir.path().join("home.sqlite");
    let uri = std::env::var("KOR_TEST_MONGODB")?;
    let client = Client::with_uri_str(&uri)?;
    let db = client.database("roundtrip");
    let first = host(&dir.path().join("unused.sqlite"), &uri, "unused")?;
    let app = host(&path, &uri, "roundtrip")?;
    let staged: Vec<_> = (1..=74).map(todo).collect();
    let original = Todo {
        title: "Current".into(),
        ..todo(1)
    };

    block_on(async {
        let copy = first
            .scope(partition("other").scope(async {
                Todo::all()
                    .with(partition("prep"))
                    .save()
                    .with(store("cold"))
            }))
            .await??;
        drop(first);
        assert!(!path.exists());
        assert!(db.list_collection_names().run()?.is_empty());

        app.scope(async {
            original.save().await?;
            Todo {
                title: "Outdated".into(),
                ..todo(1)
            }
            .save()
            .with(store("cold"))
            .await?;
            for draft in &staged {
                draft.insert().with(partition("prep")).await?;
            }
            assert_eq!(copy.await?, staged.len());
            inspect_mongo(&db, &staged)?;

            // The occupied key is beyond the first MongoDB cursor batch.
            let occupied = Todo {
                title: "Keep".into(),
                ..todo(68)
            };
            occupied.insert().with(partition("done")).await?;
            let completed = || {
                Todo::query(|t| t.completed)
                    .order_by(|t| t.id)
                    .with(store("cold"))
            };
            let stopped = completed()
                .insert()
                .with(store("home"))
                .with(partition("done"))
                .await
                .unwrap_err();
            assert!(matches!(stopped.reason, Error::Conflict));
            // SQLite committed the first group. Key 66 preceded the
            // conflict in the second group, which rolled back together.
            assert_eq!(stopped.confirmed, 32);
            assert_eq!(stopped.uncertain, 0);
            let sql = Connection::open(&path)?;
            let mut partial: Vec<_> = (2..66).step_by(2).map(todo).collect();
            partial.push(occupied);
            assert_eq!(sqlite_rows(&sql, "todo_done")?, partial);

            // A fresh save may replace that key and finish the selection.
            assert_eq!(completed().save().with(partition("done")).await?, 37);
            let mut collected: Vec<Todo> = Todo::all().with(partition("done")).await?;
            collected.sort_by_key(|t| t.id);
            let expected: Vec<_> = (2..=74).step_by(2).map(todo).collect();
            assert_eq!(collected, expected);
            assert_eq!(sqlite_rows(&sql, "todo_done")?, expected);
            assert_eq!(Todo::get(1).require().await?, original);
            Test::Ok(())
        })
        .await??;
        Test::Ok(())
    })?;
    assert!(!dir.path().join("unused.sqlite").exists());
    assert!(
        client
            .database("unused")
            .list_collection_names()
            .run()?
            .is_empty()
    );
    let sql = Connection::open(&path)?;
    assert_eq!(sqlite_rows(&sql, "todo")?, [original]);
    assert_eq!(sqlite_rows(&sql, "todo_prep")?, staged);
    inspect_mongo(&db, &staged)
}

#[test]
fn a_late_sqlite_read_error_preserves_already_confirmed_mongo_writes() -> Test {
    let dir = p1_relational::scratch()?;
    let path = dir.path().join("source.sqlite");
    let uri = std::env::var("KOR_TEST_MONGODB")?;
    let app = host(&path, &uri, "interrupted")?;
    block_on(app.scope(async {
        for id in 1..=40 {
            todo(id).insert().await?;
        }
        // SQLite permits non-UTF-8 TEXT. Collecting the entire answer first
        // would fail decoding it before the destination received any rows.
        let sql = Connection::open(&path)?;
        assert_eq!(
            sql.execute(
                "UPDATE todo SET title = CAST(x'ff' AS TEXT) WHERE id = 38",
                []
            )?,
            1
        );
        let stopped = Todo::query(|t| t.id > 0)
            .order_by(|t| t.id)
            .insert()
            .with(store("cold"))
            .await
            .unwrap_err();
        assert!(matches!(stopped.reason, Error::InvalidValue));
        assert_eq!(stopped.confirmed, 37);
        assert_eq!(stopped.uncertain, 0);
        Test::Ok(())
    }))??;
    let db = Client::with_uri_str(uri)?.database("interrupted");
    inspect_mongo(&db, &(1..38).map(todo).collect::<Vec<_>>())
}

#[test]
fn a_partly_consumed_cursor_cannot_follow_the_caller_into_another_host() -> Test {
    let dir = p1_relational::scratch()?;
    let path = dir.path().join("source.sqlite");
    let uri = std::env::var("KOR_TEST_MONGODB")?;
    let app = host(&path, &uri, "source")?;
    let other_path = dir.path().join("other.sqlite");
    let other = host(&other_path, &uri, "other")?;
    block_on(async {
        let mut rows = Todo::query(|t| t.completed).order_by(|t| t.id).stream();
        app.scope(async {
            for id in 1..=16 {
                todo(id).insert().await?;
            }
            assert_eq!(rows.next().await?, Some(todo(2)));
            Test::Ok(())
        })
        .await??;
        assert!(matches!(
            other.scope(rows.next()).await?,
            Err(kor::linqr::PageError::Source(Error::RouteChanged))
        ));
        drop(rows);
        assert!(!other_path.exists());
        // A cancelled reader must release its SQLite read lock.
        Connection::open(path)?.execute_batch("BEGIN EXCLUSIVE; ROLLBACK")?;
        Test::Ok(())
    })
}
#[test]
fn a_required_session_store_changes_the_adapter_without_changing_the_model() -> Test {
    use kor_data::{Databases, Manage, resource};
    use p1_allocation::{INHERIT, Layout, Settings, sign_in, tenancy};
    let dir = p1_relational::scratch()?;
    let file = dir.path().join("enterprise.sqlite");
    let uri = std::env::var("KOR_TEST_MONGODB")?;
    let app = kor::app!(using = [manage::<Todo>()])?
        .with(
            Database::new("mongodb", &uri)
                .database("sessions")
                .named(store("default"))
                .create_if_missing(),
        )
        .with(
            Database::new("sqlite", file.to_string_lossy())
                .named(store("enterprise"))
                .create_if_missing(),
        )
        .default_store(store("default"))
        .with(tenancy())
        .build()?;
    let login = |selection| {
        sign_in(
            "CompanyA",
            Settings {
                store: selection,
                ..INHERIT
            },
            INHERIT,
            Settings {
                store: Some(store("default")),
                layout: Some(Layout::Shared),
            },
            |_, selected, _| {
                matches!(selected.name(), "default" | "enterprise")
                    .then_some(p1_allocation::AllocationId(1))
            },
        )
        .unwrap()
    };
    let databases = app.run(|d: &Databases| d.clone())?;
    let mut baseline = todo(1);
    baseline.title = "Default".into();
    block_on(
        app.scope(async {
            let parent = resource::<Todo>()?;
            assert_eq!(parent.provider, "mongodb");
            assert_eq!(parent.name.as_deref(), Some("a1#data.schedule.todo"));
            baseline.save().await?;
            kor::Scope::current()?
                .carry(async {
                    assert_eq!(resource::<Todo>()?.provider, "sqlite");
                    todo(1).save().await?;
                    todo(2).save().with(partition("cold")).await?;
                    assert_eq!(
                        store("default").scope(Todo::get(1).require()).await??,
                        baseline
                    );
                    assert_eq!(Todo::get(1).require().await?, todo(1));
                    databases.retire(store("enterprise"))?;
                    assert!(matches!(Todo::all().await, Err(Error::UnknownStore(_))));
                    Test::Ok(())
                })
                .with(login(Some(store("enterprise"))))
                .await??;
            let again = resource::<Todo>()?;
            assert_eq!(parent.name, again.name);
            assert_eq!(Todo::get(1).require().await?, baseline);
            Test::Ok(())
        })
        .with(login(None)),
    )??;
    let sql = Connection::open(file)?;
    assert_eq!(sqlite_rows(&sql, "a1_todo")?, [todo(1)]);
    assert_eq!(sqlite_rows(&sql, "a1_todo_cold")?, [todo(2)]);
    let db = Client::with_uri_str(&uri)?.database("sessions");
    let record = db
        .collection::<Document>("a1#data.schedule.todo")
        .find_one(doc! {})
        .run()?
        .unwrap();
    assert_eq!(record.get_str("title")?, "Default");
    Ok(())
}

#[test]
fn the_same_selection_can_resume_after_a_tie_without_returning_the_key() -> Test {
    let dir = p1_relational::scratch()?;
    let uri = std::env::var("KOR_TEST_MONGODB")?;
    let app = host(&dir.path().join("pages.sqlite"), &uri, "pages")?;
    block_on(app.scope(async {
        for name in ["home", "cold"] {
            let target = store(name);
            for id in [5, 4, 1, 2, 3, 6] {
                todo(id).save().with(target.clone()).await?;
            }
            let titles = Todo::query(|t| t.id < 6)
                .order_by(|t| t.completed)
                .select(|t| t.title)
                .with(target.clone());
            let expected = [1, 3, 5, 2, 4].map(|id| todo(id).title);

            let first = titles.clone().page(2).await?;
            assert_eq!(first.items, expected[..2]);
            let second = titles.clone().page(2).after(first.next).await?;
            assert_eq!(second.items, expected[2..4]);
            let numbered = titles.clone().page(2).number(2).with_total().await?;
            assert_eq!(numbered.items, second.items);
            assert_eq!(numbered.total, 5);
            let last = titles.clone().page(2).after(numbered.next).await?;
            assert_eq!(last.items, expected[4..]);
            assert!(last.next.is_none());
            let empty = Todo::query(|t| t.id < 0)
                .with(target.clone())
                .order_by(|t| t.id)
                .page(2)
                .with_total()
                .await?;
            assert_eq!(empty.total, 0);
            assert!(empty.items.is_empty());
            let ordered = Todo::all()
                .with(target.clone())
                .order_by(|t| t.id)
                .select(|t| t.title);
            let expected = ordered.clone().await?;
            assert_eq!(expected, (1..=6).map(|i| todo(i).title).collect::<Vec<_>>());
            let mut counted = titles.with_total().stream();
            assert_eq!(counted.total(), None);
            assert!(counted.next().await?.is_some());
            assert_eq!(counted.total(), Some(5));
            drop(counted);
            let mut batches = ordered.chunks(4)?;
            assert_eq!(batches.next().await?.unwrap(), expected[..4]);
            assert_eq!(batches.next().await?.unwrap(), expected[4..]);
            assert!(batches.next().await?.is_none());
            assert!(matches!(
                Todo::all()
                    .with(target)
                    .order_by(|t| t.id)
                    .take(3)
                    .page(2)
                    .await,
                Err(Error::Page(_))
            ));
        }
        Test::Ok(())
    }))?
}
