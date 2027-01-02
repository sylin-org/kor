#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{App, Scope, prelude::*};
use kor_data::{
    Container, Database, Databases, Error, Manage, Record, Store, manage, partition, unpartitioned,
};
use kor_data_document::{Error as DocumentError, SchemaChange};
use kor_data_mongodb::mongodb;
use linqr::policy::Policy;
use mongodb::bson::{Document, doc};
use mongodb::sync::Client;

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

// Concurrent first users share a provisioning error. Check its actual cause.
fn incompatible<T>(result: Result<T, Error>) {
    let Err(error) = result else {
        panic!("unexpectedly accepted an incompatible layout")
    };
    let mut cause: &(dyn std::error::Error + 'static) = &error;
    while let Some(source) = cause.source() {
        cause = source;
    }
    assert!(
        matches!(cause.downcast_ref::<Error>(), Some(Error::Incompatible)),
        "{error:?}"
    );
}

#[entity]
struct Page {
    id: i64,
    title: String,
}

fn page(title: &str) -> Page {
    Page {
        id: 1,
        title: title.into(),
    }
}

#[entity]
#[linqr(note("document", "collection", "published"))]
#[linqr(note("relational", "table", "sql_articles"))]
struct Article {
    id: i64,
}

#[entity]
#[linqr(note("relational", "table", "rosters"))]
struct Roster {
    id: i64,
}

#[test]
fn a_declared_name_is_fixed_even_when_it_matches_the_convention() -> Test {
    let uri = std::env::var("KOR_TEST_MONGODB")?;
    let db = mongodb(&uri, "declarations");
    assert_eq!(db.collection::<Article>()?.name(), "published");
    assert_eq!(db.collection::<Roster>()?.name(), "rosters");
    let app = kor::app!(using = [manage::<Article>(), manage::<Roster>()])?
        .with(
            Database::new("mongodb", uri)
                .database("declarations")
                .create_if_missing(),
        )
        .build()?;
    block_on(app.scope(async {
        // Reject a forbidden suffix without poisoning the ordinary binding.
        partition("archive")
            .scope(async {
                incompatible(Article::get(1).await);
                incompatible(Roster::get(1).await);
            })
            .await?;
        assert!(Article::get(1).await?.is_none());
        assert!(Roster::get(1).await?.is_none());
        Test::Ok(())
    }))??;
    Ok(())
}

#[test]
fn a_partition_changes_only_the_collection_name() -> Test {
    let uri = std::env::var("KOR_TEST_MONGODB")?;
    let store = || {
        Database::new("mongodb", &uri)
            .database("partitions")
            .create_if_missing()
    };
    let app = kor::app!(using = [manage::<Page>()])?
        .with(store())
        .build()?;
    let blue = kor::app!(using = [manage::<Page>()])?
        .with(Container::<Page>::suffix("edition", |_| {
            Ok(Some("blue".into()))
        }))
        .with(store())
        .build()?;

    block_on(app.scope(async {
        let mut original = page("Current").save().await?;
        original.title = "Snapshot".into();
        partition("copy").scope(original.save()).await??;
        assert_eq!(
            kor_data::with(partition("copy"), Page::get(1).require())
                .await?
                .title,
            "Snapshot"
        );
        let unsupported = kor_data::transaction(async {
            original.save().await?;
            Ok(())
        })
        .await;
        assert!(matches!(unsupported, Err(Error::SplitTransaction)));
        assert_eq!(Page::get(1).require().await?.title, "Current");
        partition("archive")
            .scope(async {
                page("Old").save().await?;
                let refused = original.insert().await.err().expect("key is occupied");
                assert!(matches!(refused.reason, Error::Conflict));
                assert_eq!(refused.proposal.title, "Snapshot");
                partition("2026").scope(page("Older").save()).await??;
                assert_eq!(
                    partition("2026")
                        .scope(Page::get(1).require())
                        .await??
                        .title,
                    "Older"
                );
                assert_eq!(Page::get(1).require().await?.title, "Old");
                Test::Ok(())
            })
            .await??;
        assert_eq!(Page::get(1).require().await?.title, "Current");
        Test::Ok(())
    }))??;
    block_on(blue.scope(async {
        page("Blue").save().await?;
        partition("archive")
            .scope(async {
                page("Old blue").save().await?;
                assert_eq!(
                    unpartitioned().scope(Page::get(1).require()).await??.title,
                    "Blue"
                );
                assert_eq!(Page::get(1).require().await?.title, "Old blue");
                Test::Ok(())
            })
            .await??;
        Test::Ok(())
    }))??;
    let fixed = mongodb(&uri, "partitions").named_collection::<Page>("pages")?;
    let fixed = App::builder().store(fixed).build()?;
    assert!(matches!(
        block_on(fixed.scope(partition("archive").scope(Page::get(1))))??,
        Err(Error::Incompatible)
    ));

    // Inspect native BSON and indexes independently of the managed reader.
    let db = Client::with_uri_str(&uri)?.database("partitions");
    let mut titles = Vec::new();
    for info in db.list_collections().run()? {
        let info = info?;
        if info.name == "__kor_writers" {
            continue;
        }
        let spec = info.options.validator.expect("managed validator");
        let schema = spec.get_document("$jsonSchema")?;
        assert!(
            !schema
                .get_document("properties")?
                .keys()
                .any(|k| k.starts_with("__kor_"))
        );
        assert!(!schema.get_bool("additionalProperties")?);
        let collection = db.collection::<Document>(&info.name);
        let mut keys = Vec::new();
        for index in collection.list_indexes().run()? {
            let index = index?;
            if !index.keys.contains_key("_id") {
                assert_eq!(index.options.unwrap().unique, Some(true));
                keys.push(index.keys);
            }
        }
        assert_eq!(keys, [doc! {"id": 1}]);
        let record = collection.find_one(doc! {"id": 1_i64}).run()?.unwrap();
        assert!(!record.keys().any(|k| k.starts_with("__kor_")));
        let title = record.get_str("title")?;
        assert_eq!(info.name == "pages", title == "Current");
        titles.push(title.to_owned());
    }
    titles.sort();
    assert_eq!(
        titles,
        ["Blue", "Current", "Old", "Old blue", "Older", "Snapshot"]
    );
    Ok(())
}

#[test]
fn a_new_host_cannot_reinterpret_a_scoped_collection() -> Test {
    let uri = std::env::var("KOR_TEST_MONGODB")?;
    let pages = std::sync::Arc::new(mongodb(&uri, "scoped_layout").collection::<Page>()?);
    let old = p1_records::accounts::<Page>()
        .store_shared(pages.clone())
        .build()?;
    block_on(old.scope(pages.ensure()))??;
    block_on(
        old.scope(page("Original").save())
            .with(p1_records::Account("helper")),
    )??;
    let fresh = kor::app!(using = [manage::<Page>()])?
        .with(
            Database::new("mongodb", uri)
                .database("scoped_layout")
                .create_if_missing(),
        )
        .build()?;
    incompatible(block_on(fresh.scope(Page::get(1)))?);
    assert_eq!(
        block_on(
            old.scope(Page::get(1).require())
                .with(p1_records::Account("helper"))
        )??
        .title,
        "Original"
    );
    Ok(())
}

#[entity]
struct Login {
    id: i64,
    #[unique("account")]
    email: String,
    display: String,
}

struct Account(&'static str);
struct Branch(&'static str);

#[test]
fn an_owner_checks_the_actual_collection_without_impersonating_an_account() -> Test {
    let uri = std::env::var("KOR_TEST_MONGODB")?;
    let native = Client::with_uri_str(&uri)?.database("inspection");
    let pages = mongodb(&uri, "inspection").collection::<Page>()?;
    let policy = |title: &str| {
        Policy::<Page>::new().must("reserved", "Choose another title", |p| p.title != title)
    };
    let app = kor::app!(using = [manage::<Page>()])?
        .with(
            Database::new("mongodb", &uri)
                .database("inspection")
                .create_if_missing(),
        )
        .with(Container::<Page>::discriminator("account", || {
            Ok(Scope::get::<Account>()?.0.into())
        }))
        .with(policy("Reserved")?)
        .build()?;
    let catalog = app.run(|db: &Databases| db.clone())?;
    block_on(app.scope(async {
        assert_eq!(pages.verify().await, Err(DocumentError::Schema));
        assert!(catalog.verify::<Page>().await.is_err());
        assert!(
            native.list_collection_names().run()?.is_empty(),
            "verification provisioned missing storage"
        );
        catalog
            .at(Store::named("mongodb"))
            .make_available::<Page>()
            .await?;
        catalog.verify::<Page>().await?;
        assert_eq!(
            native
                .collection::<Document>("pages")
                .count_documents(doc! {})
                .run()?,
            0
        );
        let rules = kor_data::rules::<Page>()?;
        pages.verify_with(&rules).await?;
        assert_eq!(
            pages.verify_with(&policy("Held")?).await,
            Err(DocumentError::Incompatible)
        );
        assert!(matches!(
            catalog
                .at(Store::named("mongodb"))
                .change_rules::<Page>(&policy("Held")?)
                .await,
            Err(Error::IncompleteCoverage)
        ));
        catalog.verify::<Page>().await?;

        partition("archive")
            .scope(async {
                assert_eq!(pages.verify().await, Err(DocumentError::Schema));
                assert!(catalog.verify::<Page>().await.is_err());
                assert_eq!(pages.ensure().await?, SchemaChange::Created);
                catalog.verify::<Page>().await?;
                pages.verify_with(&rules).await?;
                Test::Ok(())
            })
            .await??;
        assert!(matches!(Page::get(1).await, Err(Error::Scope(_))));
        Test::Ok(())
    }))??;
    // The account writer sees exactly what the owner provisioned.
    block_on(
        app.scope(async {
            page("Present").save().await?;
            partition("archive").scope(page("Earlier").save()).await??;
            assert_eq!(Page::get(1).require().await?.title, "Present");
            Test::Ok(())
        })
        .with(Account("A")),
    )??;

    let name = native
        .list_collection_names()
        .run()?
        .into_iter()
        .find(|name| name != "pages" && name != "__kor_writers")
        .unwrap();
    let stored = native
        .collection::<Document>(&name)
        .find_one(doc! {})
        .run()?
        .unwrap();
    assert_eq!(stored.get_str("title")?, "Earlier");
    assert!(stored.contains_key("__kor_scope_account"));
    // A valid layout alone does not establish that this writer can use it.
    let writers = native.collection::<Document>("__kor_writers");
    assert_eq!(
        writers.delete_one(doc! {"_id": &name}).run()?.deleted_count,
        1
    );
    block_on(app.scope(async {
        catalog.verify::<Page>().await?;
        partition("archive")
            .scope(async {
                pages.verify().await?;
                assert_eq!(
                    pages.verify_with(&policy("Reserved")?).await,
                    Err(DocumentError::Incompatible)
                );
                incompatible(catalog.verify::<Page>().await);
                assert_eq!(pages.ensure().await, Err(DocumentError::Incompatible));
                Test::Ok(())
            })
            .await??;
        Test::Ok(())
    }))??;
    assert!(writers.find_one(doc! {"_id": name}).run()?.is_none());
    Ok(())
}

#[test]
fn moving_one_coordinate_to_the_name_keeps_the_other_on_the_document() -> Test {
    let uri = std::env::var("KOR_TEST_MONGODB")?;
    let store = || {
        Database::new("mongodb", &uri)
            .database("scope")
            .create_if_missing()
    };
    let app = kor::app!(using = [manage::<Page>()])?
        .with(store())
        .with(Container::<Page>::discriminator("account", || {
            Ok(Scope::get::<Account>()?.0.into())
        }))
        .with(Container::<Page>::discriminator("branch", || {
            Ok(Scope::get::<Branch>()?.0.into())
        }))
        .with(Container::<Page>::by_key("account", |p| {
            p.get("account") == Some("C")
        }))
        .build()?;
    for owner in ["A", "B", "C"] {
        for branch in ["East", "West"] {
            let draft = page(&format!("{owner} {branch}"));
            let work = app.scope(async {
                if branch == "East" {
                    draft.save().await?;
                } else {
                    draft.upsert().await?;
                }
                Test::Ok(())
            });
            block_on(work.with(Account(owner)).with(Branch(branch)))??;
        }
    }
    for owner in ["A", "B", "C"] {
        for branch in ["East", "West"] {
            let work = app.scope(async {
                let current = Page::get(1).require().await?;
                assert_eq!(current.title, format!("{owner} {branch}"));
                assert_eq!(Page::records().all().await?.len(), 1);
                Test::Ok(())
            });
            block_on(work.with(Account(owner)).with(Branch(branch)))??;
        }
    }
    let db = Client::with_uri_str(&uri)?.database("scope");
    let pages = mongodb(&uri, "scope").collection::<Page>()?;
    let catalog = app.run(|db: &Databases| db.clone())?;
    block_on(app.scope(async {
        assert_eq!(pages.verify().await, Err(DocumentError::IncompleteCoverage));
        assert!(matches!(catalog.verify::<Page>().await, Err(Error::AtStore(_, why)) if matches!(*why, Error::IncompleteCoverage)));
        for owner in ["A", "C"] {
            catalog.at(Store::named("mongodb"))
                .key("account", owner)
                .key("branch", "East")
                .verify::<Page>().await?;
        }
        assert!(matches!(Page::get(1).await, Err(Error::Scope(_))));
        Test::Ok(())
    }))??;
    let mut counts = Vec::new();
    for name in db.list_collection_names().run()? {
        if name == "__kor_writers" {
            continue;
        }
        let records = db.collection::<Document>(&name);
        let count = records.count_documents(doc! {}).run()?;
        let record = records.find_one(doc! {}).run()?.unwrap();
        assert!(record.contains_key("__kor_scope_branch"));
        assert!(!record.contains_key("account"));
        assert_eq!(record.contains_key("__kor_scope_account"), count == 4);
        counts.push(count);
    }
    counts.sort_unstable();
    assert_eq!(counts, [2, 4]);
    Ok(())
}

#[test]
fn a_unique_claim_covers_both_branches_and_cannot_be_split_by_a_name() -> Test {
    let uri = std::env::var("KOR_TEST_MONGODB")?;
    let host = || -> Test<kor::AppBuilder> {
        Ok(kor::app!(using = [manage::<Login>()])?
            .with(
                Database::new("mongodb", &uri)
                    .database("logins")
                    .create_if_missing(),
            )
            .with(Container::<Login>::discriminator("account", || {
                Ok(Scope::get::<Account>()?.0.into())
            }))
            .with(Container::<Login>::discriminator("branch", || {
                Ok(Scope::get::<Branch>()?.0.into())
            })))
    };
    let login = |id| Login {
        id,
        email: "one@example.org".into(),
        display: "One".into(),
    };
    let app = host()?.build()?;
    for owner in ["A", "B"] {
        block_on(
            app.scope(login(1).save())
                .with(Account(owner))
                .with(Branch("West")),
        )??;
        block_on(
            app.scope(async {
                assert!(
                    matches!(login(2).save().await, Err(e) if matches!(e.reason, Error::Conflict))
                );
                incompatible(partition("archive").scope(Login::get(1)).await?);
                Test::Ok(())
            })
            .with(Account(owner))
            .with(Branch("East")),
        )??;
    }
    let split = host()?
        .with(Container::<Login>::by_key("account", |p| {
            p.get("branch") == Some("East")
        }))
        .build()?;
    incompatible(block_on(
        split
            .scope(Login::get(1))
            .with(Account("A"))
            .with(Branch("East")),
    )?);
    Ok(())
}
