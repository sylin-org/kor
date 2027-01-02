#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{ScopeError, prelude::*};
use kor_data::{Database, Error, Record, Store, manage, partition, store, unpartitioned};
use kor_data_relational::Value;
use std::path::Path;

type Test = Result<(), Box<dyn std::error::Error>>;
const HOME: Store = Store::named("home");
const COLD: Store = Store::named("cold_storage");

#[entity]
#[linqr(note("kor.data", "name", "data.schedule.todo"))]
struct Todo {
    id: i64,
    title: String,
}

fn todo(title: &str) -> Todo {
    Todo {
        id: 7,
        title: title.into(),
    }
}

fn sqlite(path: &Path, name: Store) -> Database {
    Database::new("sqlite", path.to_string_lossy().into_owned())
        .named(name)
        .create_if_missing()
}

async fn check(path: &Path, table: &'static str, title: &'static str) -> Test {
    let rows = kor_data_sqlite::sqlite(path)
        .run(move |s| s.query(&format!("SELECT id, title FROM {table}"), &[]))
        .await?;
    assert_eq!(rows, [vec![Value::I64(7), Value::Text(title.into())]]);
    Ok(())
}

#[test]
fn a_deferred_save_uses_its_execution_host_and_leaves_the_source_intact() -> Test {
    let dir = p1_relational::scratch()?;
    let home = dir.path().join("home.sqlite");
    let cold = dir.path().join("cold.sqlite");
    let unused = dir.path().join("other.sqlite");
    let first = kor::app!(using = [manage::<Todo>()])?
        .with(sqlite(&unused, COLD))
        .build()?;
    let second = kor::app!(using = [manage::<Todo>().prefer(HOME)])?
        .with(sqlite(&home, HOME))
        .with(sqlite(&cold, COLD))
        .build()?;
    block_on(async {
        let (mut draft, save) = first
            .scope(partition("staging").scope(async {
                let draft = todo("copied");
                let save = draft.save().with(store("cold_storage"));
                (draft, save)
            }))
            .await??;
        drop(first);
        draft.title = "original".into();
        assert!(!unused.exists() && !cold.exists());
        second
            .scope(async {
                draft.save().await?;
                todo("old").insert().with(COLD).await?;
                let refused = todo("occupied").insert().with(COLD).await.err().unwrap();
                assert!(matches!(refused.reason, Error::Conflict));
                assert_eq!(refused.proposal.title, "occupied");
                assert_eq!(COLD.scope(Todo::get(7).require()).await??.title, "old");
                save.await?;
                assert_eq!(Todo::get(7).require().await?.title, "original");
                Test::Ok(())
            })
            .with(HOME)
            .await??;
        check(&home, "todo", "original").await?;
        check(&cold, "todo", "copied").await?;
        assert!(!unused.exists());
        Test::Ok(())
    })
}

#[test]
fn partition_choices_follow_block_order_and_end_with_the_write() -> Test {
    let dir = p1_relational::scratch()?;
    let db = dir.path().join("scope.sqlite");
    let app = kor::app!(using = [manage::<Todo>()])?
        .with(sqlite(&db, COLD))
        .build()?;
    block_on(async {
        app.scope(partition("outer").scope(async {
            todo("inherited").save().with(COLD).await?;
            todo("nested")
                .insert()
                .with(partition("year"))
                .with(COLD)
                .with(partition("final"))
                .await?;
            todo("replaced")
                .insert()
                .with(partition("other").replace())
                .await?;
            todo("root")
                .insert()
                .with(partition("skip"))
                .with(unpartitioned())
                .await?;
            assert_eq!(Todo::get(7).require().await?.title, "inherited");
            let nested = partition("year")
                .scope(partition("final").scope(Todo::get(7).require()))
                .await???;
            assert_eq!(nested.title, "nested");
            Test::Ok(())
        }))
        .await???;
        check(&db, "todo", "root").await?;
        check(&db, "todo_outer", "inherited").await?;
        check(&db, "todo_other", "replaced").await
    })
}

#[test]
fn invalid_store_choices_return_the_proposal_without_fallback() -> Test {
    let dir = p1_relational::scratch()?;
    let home = dir.path().join("home.sqlite");
    let cold = dir.path().join("cold.sqlite");
    let app = kor::app!(using = [manage::<Todo>().prefer(HOME)])?
        .with(sqlite(&home, HOME))
        .with(sqlite(&cold, COLD))
        .build()?;
    let refused = block_on(todo("draft").save().with(HOME).into_future())
        .err()
        .unwrap();
    assert!(matches!(refused.reason, Error::Scope(ScopeError::Outside)));
    let draft = refused.proposal;
    let unknown = block_on(app.scope(draft.save().with(Store::named("unknown"))))?
        .err()
        .unwrap();
    assert!(matches!(unknown.reason, Error::UnknownStore(_)));
    assert_eq!(unknown.proposal.id, 7);
    let ambiguous = block_on(app.scope(draft.insert().with(COLD).with(HOME)))?
        .err()
        .unwrap();
    assert!(matches!(ambiguous.reason, Error::AmbiguousStore));
    assert_eq!(ambiguous.proposal.title, "draft");
    assert!(!home.exists() && !cold.exists());
    Ok(())
}
