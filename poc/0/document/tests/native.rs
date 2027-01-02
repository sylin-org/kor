#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Manage, Record};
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
use p1_records::{Account, accounts};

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
    first_permitted_title(false)
}

#[test]
fn account_and_permission_both_precede_the_window() -> Test {
    first_permitted_title(true)
}

fn first_permitted_title(scoped: bool) -> Test {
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
    let db = from_client(
        Client::with_options(options)?,
        if scoped { "native_scoped" } else { "native" },
    );
    let articles = std::sync::Arc::new(db.collection::<Article>()?);
    let host = if scoped {
        accounts::<Article>()
    } else {
        App::builder()
    };
    let app = host.store_shared(articles.clone()).build()?;
    block_on(app.scope(articles.ensure()))??;

    // Treating this literal as a field reference would admit B.
    let audience = "$title";
    let article = |id, title: &str, audience: &str| Article {
        id,
        title: title.into(),
        audience: audience.into(),
        attachment: vec![0, 255, 42],
    };
    if scoped {
        block_on(
            app.scope(article(1, "A", audience).save())
                .with(Account("south")),
        )??;
    }
    let work = app.scope(async {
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
    });
    block_on(if scoped {
        work.with(Account("north"))
    } else {
        work
    })??;

    let command = events.try_recv()?;
    assert_eq!(command.get_str("aggregate")?, "articles");
    let visible = doc! {"audience": {"$eq": audience}};
    let mut expected = doc! {
        "pipeline": [
            {"$match": visible},
            {"$sort": {"title": 1, "_id": 1}},
            {"$limit": 1_i64},
            {"$project": {"_id": 0, "c0": "$title"}},
        ]
    };
    if scoped {
        let account = mongodb::bson::Binary {
            subtype: mongodb::bson::spec::BinarySubtype::Generic,
            bytes: b"north".to_vec(),
        };
        expected.get_array_mut("pipeline")?.insert(
            0,
            Bson::Document(doc! {"$match": {"__kor_scope_account": account}}),
        );
    }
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
