#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{App, LinqSource};
use kor_data::{Error, Manage, Record};
use kor_data_document::{Error as ProviderError, SchemaChange};
use kor_data_mongodb::from_client;
use linqr::policy::Policy;
use mongodb::{
    bson::{Document, doc},
    sync::Client,
};
use p1_domain::Todo;
use p1_records::{Customer, accounts, task};
use std::sync::Arc;

type Test = Result<(), Box<dyn std::error::Error>>;

#[test]
fn the_installed_writer_checks_parameters_and_rejects_earlier_hosts() -> Test {
    block_on(async {
        let client = Client::with_uri_str(std::env::var("KOR_TEST_MONGODB")?)?;
        let db = from_client(client, "rules");
        let model = || db.collection::<Todo>();
        let forbid = |s: &str| {
            Policy::<Todo>::new().must("reserved", "Choose a different title.", |t| t.title != s)
        };
        let installed = forbid("Reserved")?;
        let different = forbid("Held")?;
        assert_eq!(model()?.verify().await, Err(ProviderError::Schema));
        assert_eq!(
            model()?.ensure_with(&installed).await?,
            SchemaChange::Created
        );
        model()?.verify().await?;
        model()?.verify_with(&installed).await?;
        assert_eq!(
            model()?.verify_with(&different).await,
            Err(ProviderError::Incompatible)
        );
        assert_eq!(
            model()?.ensure_with(&installed).await?,
            SchemaChange::Unchanged
        );
        assert_eq!(
            model()?.ensure_with(&different).await,
            Err(ProviderError::Incompatible)
        );
        let missing = App::builder().store(model()?).build()?;
        let old = App::builder().store(model()?).with(different).build()?;
        let current = App::builder().store(model()?).with(installed).build()?;
        for app in [&missing, &old] {
            let refused = app
                .scope(task("Allowed", true).save())
                .await?
                .err()
                .unwrap();
            assert!(matches!(refused.reason, Error::Incompatible));
            assert!(
                current
                    .scope(Todo::get(refused.proposal.id))
                    .await??
                    .is_none()
            );
        }
        current
            .scope(async {
                let failed = task("Reserved", false).save().await.err().unwrap();
                assert!(matches!(failed.reason, Error::Rejected(_)));
                let mut todo = task("Available", false).save().await?;
                todo.title = "Reserved".into();
                let refused = todo.save().await.err().expect("reserved title");
                assert!(matches!(refused.reason, Error::Rejected(codes) if codes == ["reserved"]));
                assert_eq!(refused.proposal.title, "Reserved");
                assert_eq!(Todo::get(todo.id).require().await?.title, "Available");
                Test::Ok(())
            })
            .await?
    })
}

#[test]
fn removing_a_required_index_or_validator_closes_the_binding() -> Test {
    let client = Client::with_uri_str(std::env::var("KOR_TEST_MONGODB")?)?;
    let db = from_client(client.clone(), "drift");
    let native = client.database("drift");
    let customers = Arc::new(db.collection::<Customer>()?);
    let app = accounts::<Customer>()
        .store_shared(customers.clone())
        .build()?;
    block_on(app.scope(customers.ensure()))??;
    block_on(app.scope(customers.verify()))??;
    let collection = native.collection::<Document>("customers");
    let email = collection
        .list_indexes()
        .run()?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .find(|idx| idx.keys.contains_key("email"))
        .unwrap();
    assert_eq!(email.keys, doc! {"__kor_scope_account": 1, "email": 1});
    collection
        .drop_index(email.options.unwrap().name.unwrap())
        .run()?;
    assert_eq!(
        block_on(app.scope(customers.verify()))?,
        Err(ProviderError::Schema)
    );
    assert_eq!(
        block_on(app.scope(customers.ensure()))?,
        Err(ProviderError::Schema)
    );
    let proposal = kor::new!(Customer {
        email: "one@example.org".into()
    });
    let rejected = block_on(app.scope(proposal.save()))?.err().unwrap();
    assert!(
        matches!(rejected.reason,Error::Provider(ref cause) if cause.downcast_ref()==Some(&ProviderError::Schema))
    );
    assert_eq!(collection.count_documents(doc! {}).run()?, 0);

    let table = db.named_collection::<Todo>("tasks")?;
    block_on(table.ensure())?;
    let reader = App::builder().store(table).build()?;
    native
        .run_command(doc! {"collMod":"tasks","validationLevel":"off"})
        .run()?;
    assert_eq!(
        block_on(db.named_collection::<Todo>("tasks")?.verify()),
        Err(ProviderError::Schema)
    );
    let refused = block_on(reader.scope(Todo::records().all()))?
        .err()
        .unwrap();
    assert!(
        matches!(refused,Error::Provider(ref cause) if cause.downcast_ref()==Some(&ProviderError::Schema))
    );
    Ok(())
}
