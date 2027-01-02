#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::prelude::*;
use kor_data::{Database, Databases, Record, Store};

#[entity]
struct Memo {
    text: String,
}

#[test]
fn a_direct_document_provider_serves_the_same_record_api() -> Result<(), Box<dyn std::error::Error>>
{
    let uri = std::env::var("KOR_TEST_MONGODB")?;
    let app = kor::app!()?
        .with(
            Database::new("mongodb", uri)
                .database("owner")
                .create_if_missing(),
        )
        .build()?;
    assert_eq!(app.run(Databases::providers)?, ["mongodb"]);
    assert_eq!(app.run(Databases::stores)?, [Store::named("mongodb")]);
    block_on(async {
        let mut entry = app
            .scope(
                new!(Memo {
                    text: "draft".into()
                })
                .save(),
            )
            .await??;
        let draft = app
            .scope(Memo::get(entry.id).require())
            .with(Store::named("mongodb"))
            .await??;
        assert_eq!(draft.text, "draft");
        entry.text = "published".into();
        app.scope(entry.save()).await??;
        assert_eq!(
            app.scope(Memo::get(entry.id).require()).await??.text,
            "published"
        );
        Ok(())
    })
}
