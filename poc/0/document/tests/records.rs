#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Record, Tenant, transaction};
use kor_data_document::SchemaChange;
use kor_data_mongodb::mongodb;
use linqr::{
    Under,
    guard::{Guard, GuardedError, Permit},
};
use p1_domain::{Todo, TodoId};
use p1_records::Customer;

type Test = Result<(), Box<dyn std::error::Error>>;

#[test]
fn reopened_records_keep_their_scope_and_refuse_duplicate_inserts() -> Test {
    block_on(async {
        let uri = std::env::var("KOR_TEST_MONGODB")?;
        let todos = || {
            mongodb(uri.clone(), "records")
                .with_legacy_tenants()
                .collection::<Todo>()
        };
        let (id, untitled) = {
            let initial = todos()?;
            assert_eq!(initial.ensure().await?, SchemaChange::Created);
            let app = App::builder().store(initial).build()?;
            let other = App::builder().store(todos()?).build()?;
            p1_records::todos(&app, &other).await?
        };

        let reopened = todos()?;
        assert_eq!(reopened.ensure().await?, SchemaChange::Unchanged);
        let app = App::builder().store(reopened).build()?;
        app.scope(async {
            assert_eq!(Todo::require(untitled).await?.title, "");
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
            assert!(Todo::find(ids.0).await?.is_none());
            assert!(Todo::find(ids.1).await?.is_none());
            let visible = Permit::from(Todo::rule(|t| t.title == "Another"));
            let mut rows = Todo::find_many([untitled, id, TodoId::fresh(), id])
                .under(&visible)
                .await?;
            let [None, Some(first), None, Some(stale)] = rows.as_mut_slice() else {
                panic!("expected a hidden key, two copies of one row and a missing key");
            };
            assert_eq!(first.title, "Another");
            first.title = "Edited".into();
            first.save().await?;
            assert_eq!(stale.title, "Another");
            // A read is an ordinary value. Only insert asks for an unused key.
            let refused = stale.insert().await.err().expect("key is occupied");
            assert!(matches!(refused.reason, Error::Conflict));
            assert_eq!(refused.proposal.title, "Another");
            let mut deletion = Todo::require(id).await?;
            deletion.title = "Must not replace".into();
            let refused = deletion.delete().await.unwrap_err();
            assert!(matches!(refused.reason, Error::Incompatible));
            assert_eq!(refused.proposal.title, "Must not replace");
            assert_eq!(Todo::require(id).await?.title, "Edited");
            Test::Ok(())
        })
        .await??;
        app.scope(async {
            assert_eq!(Todo::require(id).await?.title, "Z");
            assert!(Todo::find(untitled).await?.is_none());
            Test::Ok(())
        })
        .with(Tenant(9))
        .await?
    })
}

#[test]
fn a_scoped_unique_claim_survives_reopening() -> Test {
    block_on(async {
        let uri = std::env::var("KOR_TEST_MONGODB")?;
        let clients = || {
            mongodb(uri.clone(), "records")
                .with_legacy_tenants()
                .named_collection::<Customer>("clients")
        };
        let (winner, draft) = {
            let initial = clients()?;
            assert_eq!(initial.ensure().await?, SchemaChange::Created);
            let first = App::builder().store(initial).build()?;
            let second = App::builder().store(clients()?).build()?;
            p1_records::race(&first, &second, |app, tenant, draft| {
                block_on(app.scope(draft.save()).with(tenant)).unwrap()
            })
        };

        let reopened = clients()?;
        assert_eq!(reopened.ensure().await?, SchemaChange::Unchanged);
        let app = App::builder().store(reopened).build()?;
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
        let db = mongodb(std::env::var("KOR_TEST_MONGODB")?, "records").with_legacy_tenants();
        let notices = db.collection::<Notice>()?;
        notices.ensure().await?;
        let app = App::builder().store(notices).build()?;
        let notice = |id, title: &str, published| Notice {
            id,
            title: title.into(),
            published,
        };
        app.scope(notice(1, "A", true).save())
            .with(Tenant(9))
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
