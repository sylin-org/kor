#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::prelude::*;
use kor_data::{Database, Databases, Error, Manage, Record, Store, manage, partition};
use mongodb::{
    bson::{Document, doc},
    sync::Client,
};
use p1_allocation::{INHERIT, example::*, sign_in, tenancy};

type Test = Result<(), Box<dyn std::error::Error>>;

#[entity]
#[linqr(note("kor.data", "name", "data.schedule.todo"))]
struct Todo {
    id: i64,
    title: String,
}

fn todo(title: &str) -> Todo {
    Todo {
        id: 1,
        title: title.into(),
    }
}

async fn prepare_and_save(db: &Databases, store: Store, title: &str) -> Test {
    let location = db.at(store);
    assert!(location.verify::<Todo>().await.is_err());
    location.make_available::<Todo>().await?;
    location.verify::<Todo>().await?;
    assert!(Todo::get(1).await?.is_none());
    todo(title).save().await?;
    Ok(())
}

fn inspect(client: &Client, database: &str, expected: &[(&str, &str)]) -> Test {
    let db = client.database(database);
    let names = db.list_collection_names().run()?;
    assert_eq!(names.len(), expected.len() + 1, "{names:?}");
    assert!(names.iter().any(|name| name == "__kor_writers"));
    for &(name, title) in expected {
        assert!(names.iter().any(|n| n == name), "{names:?}");
        let records = db.collection::<Document>(name);
        assert_eq!(records.count_documents(doc! {}).run()?, 1);
        let mut saved = records.find_one(doc! {}).run()?.unwrap();
        assert!(saved.remove("_id").is_some());
        assert_eq!(&saved, &doc! {"id": 1_i64, "title": title});
        let mut unique = vec![];
        for index in records.list_indexes().run()? {
            let index = index?;
            if index.options.is_some_and(|opts| opts.unique == Some(true)) {
                unique.push(index.keys);
            }
        }
        assert_eq!(unique, [doc! {"id": 1}]);
    }
    Ok(())
}

#[test]
fn allocation_and_partition_select_the_same_collection_for_owners_and_writers() -> Test {
    let uri = std::env::var("KOR_TEST_MONGODB")?;
    let database = |store, name| {
        Database::new("mongodb", &uri)
            .named(store)
            .database(name)
            .create_if_missing()
    };
    let app = kor::app!(using = [manage::<Todo>()])?
        .with(database(SHARED, "resources_shared"))
        .with(database(PRIVATE, "resources_private"))
        .default_store(SHARED)
        .with(tenancy())
        .build()?;
    let db = app.run(|db: &Databases| db.clone())?;
    let plain = kor::app!(using = [manage::<Todo>()])?
        .with(database(SHARED, "resources_shared"))
        .build()?;
    let ordinary = plain.run(|db: &Databases| db.clone())?;
    let archive = || partition("cold_storage");
    let dedicated = sign_in("CompanyC", COMPANY_C, PREMIUM, BASELINE, authorized)?;
    let cases = [
        (
            sign_in("CompanyA", INHERIT, INHERIT, BASELINE, authorized)?,
            "A",
        ),
        (dedicated.clone(), "Dedicated"),
        (
            sign_in("CompanyB", INHERIT, INHERIT, BASELINE, authorized)?,
            "B",
        ),
    ];
    block_on(async {
        plain
            .scope(archive().scope(prepare_and_save(&ordinary, SHARED, "Ordinary")))
            .await???;
        for (allocation, title) in &cases {
            app.scope(archive().scope(prepare_and_save(&db, allocation.source().clone(), title)))
                .with(allocation.clone())
                .await???;
        }
        // Re-enter each allocation after another caller has used the same key.
        for (allocation, title) in &cases {
            let saved = app
                .scope(archive().scope(Todo::get(1).require()))
                .with(allocation.clone())
                .await???;
            assert_eq!(saved.title, *title);
        }
        assert_eq!(
            plain
                .scope(archive().scope(Todo::get(1).require()))
                .await???
                .title,
            "Ordinary"
        );

        app.scope(archive().scope(async {
            assert_eq!(Todo::get(1).require().await?.title, "Ordinary");
            Test::Ok(())
        }))
        .await???;
        // A selected destination that goes away never restarts inheritance.
        db.retire(PRIVATE)?;
        let refused = app
            .scope(archive().scope(todo("Wrong").save()))
            .with(dedicated)
            .await??;
        assert!(
            matches!(refused.map_err(|e| e.reason), Err(Error::UnknownStore(store)) if store == PRIVATE)
        );
        Test::Ok(())
    })?;

    let native = Client::with_uri_str(uri)?;
    inspect(
        &native,
        "resources_shared",
        &[
            ("a1#data.schedule.todo#cold_storage", "A"),
            ("a2#data.schedule.todo#cold_storage", "B"),
            ("data.schedule.todo#cold_storage", "Ordinary"),
        ],
    )?;
    inspect(
        &native,
        "resources_private",
        &[("data.schedule.todo#cold_storage", "Dedicated")],
    )
}
