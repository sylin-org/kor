#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::prelude::*;
use kor_data::{Error, Manage, Record, transaction};
use kor_data_document::SchemaChange;
use kor_data_mongodb::mongodb;
use linqr::{
    Under,
    guard::{Guard, GuardedError, Permit},
};
use p1_domain::{Todo, TodoId};
use p1_records::{Account, accounts};
use p1_records::{Customer, Translation};

type Test = Result<(), Box<dyn std::error::Error>>;

#[test]
fn reopened_records_keep_their_scope_and_refuse_duplicate_inserts() -> Test {
    block_on(async {
        let uri = std::env::var("KOR_TEST_MONGODB")?;
        let todos = || mongodb(uri.clone(), "records").collection::<Todo>();
        let (id, untitled) = {
            let initial = todos()?;
            let initial = std::sync::Arc::new(initial);
            let app = accounts::<Todo>().store_shared(initial.clone()).build()?;
            assert_eq!(app.scope(initial.ensure()).await??, SchemaChange::Created);
            let other = accounts::<Todo>().store(todos()?).build()?;
            p1_records::todos(&app, &other).await?
        };

        let reopened = todos()?;
        let reopened = std::sync::Arc::new(reopened);
        let app = accounts::<Todo>().store_shared(reopened.clone()).build()?;
        assert_eq!(
            app.scope(reopened.ensure()).await??,
            SchemaChange::Unchanged
        );
        app.scope(async {
            assert_eq!(Todo::get(untitled).require().await?.title, "");
            // A document store without transaction support must refuse
            // before the first write reaches the collection.
            let draft = || {
                new!(Todo {
                    title: "Pending".into(),
                    done: false
                })
            };
            let (left, right) = (draft(), draft());
            let ids = (left.id, right.id);
            let refused = transaction(async {
                left.save().await?;
                right.save().await?;
                Ok(())
            })
            .await;
            assert!(matches!(refused, Err(Error::SplitTransaction)));
            assert!(Todo::get(ids.0).await?.is_none());
            assert!(Todo::get(ids.1).await?.is_none());
            let visible = Permit::from(Todo::rule(|t| t.title == "Another"));
            let missing = TodoId::fresh();
            let rows = Todo::get([untitled, id, missing, id])
                .mapped()
                .under(&visible)
                .await?;
            assert_eq!(
                rows.missing_keys().collect::<Vec<_>>(),
                [&untitled, &missing]
            );
            let mut first = rows.into_values().next().unwrap();
            let stale = Todo::get(id).require().await?;
            assert_eq!(first.title, "Another");
            first.title = "Edited".into();
            first.save().await?;
            assert_eq!(stale.title, "Another");
            // A read is an ordinary value. Only insert asks for an unused key.
            let refused = stale.insert().await.err().expect("key is occupied");
            assert!(matches!(refused.reason, Error::Conflict));
            assert_eq!(refused.proposal.title, "Another");
            assert_eq!(Todo::get(id).require().await?.title, "Edited");
            Test::Ok(())
        })
        .await??;
        app.scope(async {
            assert_eq!(Todo::get(id).require().await?.title, "Z");
            assert!(Todo::get(untitled).await?.is_none());
            Test::Ok(())
        })
        .with(Account("west"))
        .await?
    })
}

#[test]
fn a_scoped_unique_claim_survives_reopening() -> Test {
    block_on(async {
        let uri = std::env::var("KOR_TEST_MONGODB")?;
        let clients = || mongodb(uri.clone(), "records").collection::<Customer>();
        let (winner, draft) = {
            let initial = clients()?;
            let initial = std::sync::Arc::new(initial);
            let first = accounts::<Customer>()
                .store_shared(initial.clone())
                .build()?;
            assert_eq!(first.scope(initial.ensure()).await??, SchemaChange::Created);
            let second = accounts::<Customer>().store(clients()?).build()?;
            p1_records::race(&first, &second, |app, account, draft| {
                block_on(app.scope(draft.save()).with(account)).unwrap()
            })
        };

        let reopened = clients()?;
        let reopened = std::sync::Arc::new(reopened);
        let app = accounts::<Customer>()
            .store_shared(reopened.clone())
            .build()?;
        assert_eq!(
            app.scope(reopened.ensure()).await??,
            SchemaChange::Unchanged
        );
        p1_records::unique(&app, winner, draft).await
    })
}

#[linqr::guard]
#[entity]
struct Notice {
    id: i64,
    title: String,
    #[guard("internal")]
    published: bool,
}

#[test]
fn a_private_field_can_choose_the_first_visible_title() -> Test {
    block_on(async {
        let db = mongodb(std::env::var("KOR_TEST_MONGODB")?, "records");
        let notices = db.collection::<Notice>()?;
        let notices = std::sync::Arc::new(notices);
        let app = accounts::<Notice>().store_shared(notices.clone()).build()?;
        app.scope(notices.ensure()).await??;
        let notice = |id, title: &str, published| Notice {
            id,
            title: title.into(),
            published,
        };
        app.scope(notice(1, "A", true).save())
            .with(Account("west"))
            .await??;
        app.scope(async {
            notice(1, "A", false).save().await?;
            notice(2, "B", true).save().await?;
            notice(3, "C", true).save().await?;

            let published = Notice::rule(|n| n.published);
            let public = Permit::new(published.clone(), Guard::allow_unclassified(), ());
            let first = Notice::plan().order_by(|n| n.title).take(1);
            let titles = first.select(|n| n.title).all();
            assert_eq!(Notice::records().ask(&titles).await?, ["A"]);
            assert_eq!(
                Notice::records().under(&published).ask(&titles).await?,
                ["B"]
            );
            assert_eq!(Notice::records().ask(&titles.under(&public)?).await?, ["B"]);
            assert!(matches!(
                Notice::records().under(&public).all().await,
                Err(GuardedError::Denied(_))
            ));
            assert!(matches!(
                Notice::records()
                    .under(&public)
                    .select(|n| n.published)
                    .all()
                    .await,
                Err(GuardedError::Denied(_))
            ));
            Test::Ok(())
        })
        .await?
    })
}

#[test]
fn deletes_by_compound_key_in_the_active_account() -> Test {
    block_on(async {
        let uri = std::env::var("KOR_TEST_MONGODB")?;
        let translations =
            std::sync::Arc::new(mongodb(uri, "records").collection::<Translation>()?);
        let app = accounts::<Translation>()
            .store_shared(translations.clone())
            .build()?;
        app.scope(translations.ensure()).await??;
        p1_records::delete_translation(&app).await
    })
}
