#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{ScopeError, prelude::*};
use kor_data::{Database, Databases, Error, Manage, Record, Store, manage, partition};
use kor_data_relational::Value;
use p1_allocation::{INHERIT, example::*, sign_in, tenancy};
use std::path::Path;

type Test = Result<(), Box<dyn std::error::Error>>;

#[entity]
#[linqr(note("kor.data", "name", "data.schedule.todo"))]
struct Todo {
    // A text key gives SQLite a physical primary index to inspect.
    #[key]
    id: String,
    title: String,
}

fn todo(title: &str) -> Todo {
    Todo {
        id: "one".into(),
        title: title.into(),
    }
}

#[entity]
#[linqr(note("kor.data", "name", "data.calendar.event"))]
struct Event {
    id: i64,
    label: String,
}

fn sqlite(path: &Path) -> Database {
    Database::new("sqlite", path.to_string_lossy().into_owned()).create_if_missing()
}

async fn write(db: &Databases, store: Store, title: &str) -> Test {
    let location = db.at(store);
    assert!(location.verify::<Todo>().await.is_err());
    location.make_available::<Todo>().await?;
    location.verify::<Todo>().await?;
    assert!(Todo::find("one").await?.is_none());
    todo(title).save().await?;
    // The second author leaves preparation to the first save.
    Event {
        id: 1,
        label: title.into(),
    }
    .save()
    .await?;
    location.verify::<Event>().await?;
    Ok(())
}

async fn read(title: &str) -> Test {
    assert_eq!(Todo::require("one").await?.title, title);
    assert_eq!(Event::require(1).await?.label, title);
    Ok(())
}

// A second consumer gets the owner's connection inventory and Data's decision.
// It needs no model, tenancy or partition conventions.
async fn indexes(
    resource: kor_data::Resource,
    stores: &[(Store, &Path)],
) -> Result<Vec<Vec<Value>>, Box<dyn std::error::Error>> {
    if resource.provider != "sqlite" {
        return Err("expected SQLite".into());
    }
    let (_, path) = stores
        .iter()
        .find(|(store, _)| store == resource.store.as_ref())
        .ok_or("unknown location")?;
    let name = resource.name.ok_or("unnamed resource")?;
    Ok(kor_data_sqlite::sqlite(*path)
        .run(move |session| {
            session.query(
                "SELECT name FROM sqlite_schema WHERE type = 'index' AND tbl_name = ?",
                &[Value::Text(name.to_string())],
            )
        })
        .await?)
}

async fn inspect(
    path: &Path,
    todo: &'static str,
    event: &'static str,
    title: &'static str,
) -> Test {
    kor_data_sqlite::sqlite(path)
        .run(move |session| {
            let expected = [vec![Value::Text(title.into())]];
            assert_eq!(
                session.query(&format!("SELECT title FROM {todo}"), &[])?,
                expected
            );
            assert_eq!(
                session.query(&format!("SELECT label FROM {event}"), &[])?,
                expected
            );
            Ok(())
        })
        .await?;
    Ok(())
}

#[test]
fn one_allocation_routes_two_models_and_their_catalogs() -> Test {
    let dir = p1_relational::scratch()?;
    let shared = dir.path().join("shared.sqlite");
    let private = dir.path().join("private.sqlite");
    let app = kor::app!(using = [manage::<Todo>(), manage::<Event>()])?
        .with(tenancy())
        .with(sqlite(&shared).named(SHARED))
        .with(sqlite(&private).named(PRIVATE))
        .default_store(SHARED)
        .build()?;
    let db = app.run(|db: &Databases| db.clone())?;
    let plain = kor::app!(using = [manage::<Todo>(), manage::<Event>()])?
        .with(sqlite(&shared).named(SHARED))
        .build()?;
    let ordinary = plain.run(|db: &Databases| db.clone())?;
    let archive = || partition("cold_storage");
    let company_a = sign_in("CompanyA", INHERIT, INHERIT, BASELINE, authorized)?;
    let company_b = sign_in("CompanyB", INHERIT, INHERIT, BASELINE, authorized)?;
    let dedicated = sign_in("CompanyC", COMPANY_C, PREMIUM, BASELINE, authorized)?;
    block_on(async {
        plain
            .scope(archive().scope(write(&ordinary, SHARED, "plain")))
            .await???;
        let cases = [
            (&company_a, "A"),
            (&dedicated, "dedicated"),
            (&company_b, "B"),
        ];
        for (allocation, title) in cases {
            app.scope(archive().scope(write(&db, allocation.source().clone(), title)))
                .with(allocation.clone())
                .await???;
        }
        for (allocation, title) in cases {
            app.scope(archive().scope(read(title)))
                .with(allocation.clone())
                .await???;
        }
        let stores = [(SHARED, shared.as_path()), (PRIVATE, private.as_path())];
        let mapping = || archive().scope(async { kor_data::resource::<Todo>() });
        let ordinary = plain.scope(mapping()).await???;
        assert_eq!(
            indexes(ordinary, &stores).await?,
            [vec![Value::Text(
                "sqlite_autoindex_todo_cold_storage_1".into()
            )]]
        );
        for (allocation, table) in [
            (&company_a, "companya_todo_cold_storage"),
            (&dedicated, "todo_cold_storage"),
            (&company_b, "companyb_todo_cold_storage"),
        ] {
            let resource = app.scope(mapping()).with(allocation.clone()).await???;
            assert_eq!(resource.store.as_ref(), allocation.source());
            assert_eq!(
                indexes(resource, &stores).await?,
                [vec![Value::Text(format!("sqlite_autoindex_{table}_1"))]]
            );
        }

        app.scope(archive().scope(async {
            assert!(matches!(
                Todo::find("one").await,
                Err(Error::Scope(ScopeError::Missing { .. }))
            ));
            assert!(matches!(
                db.at(SHARED).verify::<Todo>().await,
                Err(Error::Scope(ScopeError::Missing { .. }))
            ));
        }))
        .await??;
        app.scope(archive().scope(async {
            assert!(matches!(
                SHARED.scope(Todo::find("one")).await?,
                Err(Error::StoreDenied)
            ));
            assert!(matches!(
                db.at(SHARED).make_available::<Todo>().await,
                Err(Error::StoreDenied)
            ));
            Test::Ok(())
        }))
        .with(dedicated.clone())
        .await???;

        // The live default has exactly the table and key a fallback would use.
        db.retire(PRIVATE)?;
        let refused = app
            .scope(archive().scope(todo("wrong").save()))
            .with(dedicated)
            .await??;
        assert!(
            matches!(refused, Err(kor_data::Refused { reason: Error::UnknownStore(s), .. }) if s == PRIVATE)
        );
        plain.scope(archive().scope(read("plain"))).await???;
        inspect(&shared, "todo_cold_storage", "event_cold_storage", "plain").await?;
        inspect(
            &shared,
            "companya_todo_cold_storage",
            "companya_event_cold_storage",
            "A",
        )
        .await?;
        inspect(
            &shared,
            "companyb_todo_cold_storage",
            "companyb_event_cold_storage",
            "B",
        )
        .await?;
        inspect(
            &private,
            "todo_cold_storage",
            "event_cold_storage",
            "dedicated",
        )
        .await
    })
}

#[entity]
#[linqr(note("kor.data", "name", "data.schedule.record"))]
#[linqr(note("relational", "table", "published"))]
struct Published {
    id: i64,
}

#[test]
fn explicit_tables_and_relational_identifier_limits_survive_composition() -> Test {
    let dir = p1_relational::scratch()?;
    let path = dir.path().join("mapped.sqlite");
    let private = dir.path().join("dedicated.sqlite");
    let app = kor::app!(using = [manage::<Published>(), manage::<Todo>()])?
        .with(sqlite(&path).named(SHARED))
        .with(sqlite(&private).named(PRIVATE))
        .with(tenancy())
        .build()?;
    let db = app.run(|db: &Databases| db.clone())?;
    block_on(async {
        app.scope(Published { id: 7 }.save())
            .with(sign_in(
                "CompanyC", COMPANY_C, PREMIUM, BASELINE, authorized,
            )?)
            .await??;
        app.scope(async {
            assert!(matches!(Published::find(7).await, Err(Error::Incompatible)));
            assert!(matches!(
                db.at(SHARED).make_available::<Published>().await,
                Err(Error::Incompatible)
            ));
            let room = 63 - "companya_todo_".len();
            partition("a".repeat(room))
                .scope(todo("fits").save())
                .await??;
            let oversized = partition("a".repeat(room + 1))
                .scope(Todo::find("one"))
                .await?;
            assert!(matches!(oversized, Err(Error::Provider(error))
                if matches!(error.downcast_ref(), Some(kor_data_relational::Error::Schema))));
            Test::Ok(())
        })
        .with(sign_in("CompanyA", INHERIT, INHERIT, BASELINE, authorized)?)
        .await??;
        let rows = kor_data_sqlite::sqlite(&private)
            .run(|s| s.query("SELECT id FROM published", &[]))
            .await?;
        assert_eq!(rows, [vec![Value::I64(7)]]);
        Ok(())
    })
}
