#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Manage, Record, Tenant};
use kor_data_mongodb::from_client;
use linqr::{
    Under,
    guard::{Guard, GuardedError, Permit},
};
use mongodb::{
    bson::{Bson, doc},
    event::{EventHandler, command::CommandEvent},
    options::ClientOptions,
    sync::Client,
};

type Test = Result<(), Box<dyn std::error::Error>>;

#[linqr::guard]
#[entity]
struct Article {
    id: i64,
    title: String,
    #[guard("internal")]
    audience: String,
    #[guard("internal")]
    attachment: Vec<u8>,
}

#[test]
fn mongodb_returns_only_the_first_permitted_title() -> Test {
    let mut options = ClientOptions::parse(std::env::var("KOR_TEST_MONGODB")?).run()?;
    let (send, events) = std::sync::mpsc::channel();
    options.command_event_handler = Some(EventHandler::callback(move |event| {
        let document = match event {
            CommandEvent::Started(e) if e.command_name == "aggregate" => e.command,
            CommandEvent::Succeeded(e) if e.command_name == "aggregate" => e.reply,
            _ => return,
        };
        let _ = send.send(document);
    }));
    let db = from_client(Client::with_options(options)?, "native");
    let articles = db.named_collection::<Article>("articles")?;
    block_on(articles.ensure())?;
    let app = App::builder().store(articles).build()?;

    // Treating this literal as a field reference would admit B.
    let audience = "$right.title";
    let article = |id, title: &str, audience: &str| Article {
        id,
        title: title.into(),
        audience: audience.into(),
        attachment: vec![0, 255, 42],
    };
    block_on(app.scope(article(1, "A", audience).save()).with(Tenant(8)))??;
    block_on(
        app.scope(async {
            article(1, "B", "B").save().await?;
            article(2, "D", audience).save().await?;
            article(3, "C", audience).save().await?;
            let visible = Article::rule(|a| a.audience == audience);
            let permit = Permit::new(visible, Guard::allow_unclassified(), ());
            assert!(matches!(
                Article::records()
                    .under(&permit)
                    .select(|a| a.attachment)
                    .all()
                    .await,
                Err(GuardedError::Denied(_))
            ));
            assert!(events.try_recv().is_err());

            let titles = Article::records()
                .under(&permit)
                .order_by(|a| a.title)
                .take(1)
                .select(|a| a.title)
                .all()
                .await?;
            assert_eq!(titles, ["C"]);
            Test::Ok(())
        })
        .with(Tenant(7)),
    )??;

    let command = events.try_recv()?;
    assert_eq!(command.get_str("aggregate")?, "articles");
    let expected = doc! {
        "pipeline": [
            {"$match": {"$and": [
                {"left.tenant": {"$eq": 7_i64}},
                {"right.audience": {"$eq": audience}},
            ]}},
            {"$sort": {"right.title": 1, "_id": 1}},
            {"$limit": 1_i64},
            {"$project": {"_id": 0, "c0": "$right.title"}},
        ]
    };
    assert_eq!(
        command.get_array("pipeline")?,
        expected.get_array("pipeline")?
    );
    let reply = events.try_recv()?;
    let returned = reply.get_document("cursor")?.get_array("firstBatch")?;
    assert_eq!(returned, &[Bson::Document(doc! { "c0": "C" })]);
    assert!(events.try_recv().is_err());
    Ok(())
}
