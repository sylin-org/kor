#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Conflict, Manage, Record};
use kor_data_document::{Error, SchemaChange};
use kor_data_mongodb::{from_client, mongodb};
use linqr::{
    Under,
    entity::ColumnDef,
    guard::{AccessDecision, ColumnUsage, Guard, GuardContributor, GuardedError, Permit},
};
use mongodb::bson::{Bson, Document, doc};
use mongodb::error::{ErrorKind, WriteFailure};
use mongodb::event::{EventHandler, command::CommandEvent};
use mongodb::options::ClientOptions;
use mongodb::sync::Client;

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[value]
struct Draft {
    summary: String,
    note: Option<String>,
}

#[entity]
struct Article {
    id: i64,
    title: String,
    #[protected]
    draft: Option<Draft>,
}

#[entity]
impl Article {
    #[must]
    fn titled(&self) -> bool {
        !self.title.is_empty()
    }
}

#[value]
struct PartialDraft {
    summary: String,
    #[protected]
    #[linqr(skip)]
    _notes: String,
}

#[entity]
struct PartialArticle {
    id: i64,
    draft: Option<PartialDraft>,
}

#[entity]
struct WithContent {
    id: i64,
    #[protected]
    content: kor_data::Blob,
}

#[test]
fn a_protected_optional_draft_keeps_its_shape_and_covers_only_declared_children() {
    #[entity]
    struct PlainArticle {
        id: i64,
        title: String,
        draft: Option<Draft>,
    }

    assert!(Article::is_protected(&["draft"]));
    assert!(Article::is_protected(&["draft", "summary"]));
    assert!(Article::is_protected(&["draft", "note"]));
    assert!(!Article::is_protected(&["draft", "unknown"]));
    assert!(!Article::is_protected(&["title"]));
    assert!(!PlainArticle::is_protected(&["draft", "summary"]));
    assert_eq!(Article::schema().columns, PlainArticle::schema().columns);
}

#[test]
fn a_version_without_an_owner_for_the_bytes_is_incomplete() -> Test {
    assert!(WithContent::is_protected(&["content", "bytes"]));
    assert!(!WithContent::is_protected(&["content", "unknown"]));
    let db = mongodb(std::env::var("KOR_TEST_MONGODB")?, "embedded");
    assert!(matches!(
        db.named_collection::<WithContent>("files"),
        Err(Error::Incomplete)
    ));
    Ok(())
}

#[test]
fn an_embedded_value_cannot_silently_drop_a_field() -> Test {
    assert!(PartialArticle::is_protected(&["draft", "_notes"]));
    assert!(!PartialArticle::is_protected(&["draft", "summary"]));
    let db = mongodb(std::env::var("KOR_TEST_MONGODB")?, "embedded");
    assert!(matches!(
        db.named_collection::<PartialArticle>("partial_articles"),
        Err(Error::Incomplete)
    ));
    Ok(())
}

#[test]
fn mongodb_projects_only_the_draft_field_an_editor_may_read() -> Test {
    #[view(Article)]
    struct Preview {
        title: String,
        #[select(draft.summary)]
        excerpt: Option<String>,
    }

    #[view(Article)]
    struct WithNote {
        #[select(draft.note)]
        excerpt: Option<String>,
    }

    struct Editor;
    impl GuardContributor<()> for Editor {
        fn check_column(&self, column: &ColumnDef, usage: ColumnUsage, _: &()) -> AccessDecision {
            if usage == ColumnUsage::Project
                && Article::is_protected(&column.path)
                && column.path != ["draft", "summary"]
            {
                AccessDecision::Deny("private draft".into())
            } else {
                AccessDecision::Permit
            }
        }
    }

    let permit = Permit::from_guard(Guard::new().with(Editor), ());
    let denied = Article::records().under(&permit).select(WithNote::project);
    assert!(matches!(
        block_on(denied.all()),
        Err(GuardedError::Denied(d)) if d.field == "draft.note" && d.usage == ColumnUsage::Project
    ));

    let mut options = ClientOptions::parse(std::env::var("KOR_TEST_MONGODB")?).run()?;
    let (send, replies) = std::sync::mpsc::channel();
    options.command_event_handler = Some(EventHandler::callback(move |event| {
        if let CommandEvent::Succeeded(e) = event
            && e.command_name == "aggregate"
        {
            let _ = send.send(e.reply);
        }
    }));
    let db = from_client(Client::with_options(options)?, "embedded");
    let stories = db.named_collection::<Article>("stories")?;
    block_on(stories.ensure())?;
    // A fixed, already provisioned collection cannot acquire a new scope field.
    struct Region;
    let scoped = App::builder()
        .with(kor_data::Container::<Article>::discriminator(
            "region",
            || {
                kor::Scope::get::<Region>()?;
                Ok("North".into())
            },
        ))
        .store(db.named_collection::<Article>("stories")?)
        .build()?;
    block_on(scoped.scope(async {
        assert!(matches!(Article::get(1).await, Err(kor_data::Error::Incompatible)));
        let proposal = Article { id: 1, title: "Wrong region".into(), draft: None };
        assert!(matches!(proposal.save().await, Err(refused) if matches!(refused.reason, kor_data::Error::Incompatible)));
    }).with(Region))?;
    assert!(replies.try_recv().is_err());
    let app = App::builder().store(stories).build()?;
    block_on(app.scope(async {
        let untitled = Article {
            id: 1,
            title: String::new(),
            draft: None,
        };
        let Err(refused) = untitled.upsert().await else {
            panic!("an upsert skipped the article invariant")
        };
        assert!(matches!(refused.reason, kor_data::Error::Rejected(codes) if codes == ["titled"]));
        for (id, title, draft) in [
            (
                1,
                "First",
                Some(Draft {
                    summary: "Release".into(),
                    note: Some("Private note".into()),
                }),
            ),
            (2, "Second", None),
        ] {
            Article {
                id,
                title: title.into(),
                draft,
            }
            .save()
            .await?;
        }
        assert!(matches!(
            Article::records().under(&permit).all().await,
            Err(GuardedError::Denied(_))
        ));
        let items = Article::records()
            .under(&permit)
            .order_by(|a| a.id)
            .select(Preview::project)
            .all()
            .await?;
        assert_eq!(items[0].title, "First");
        assert_eq!(items[0].excerpt.as_deref(), Some("Release"));
        assert_eq!(items[1].excerpt, None);
        Test::Ok(())
    }))??;

    let reply = replies.try_recv()?;
    let returned = reply.get_document("cursor")?.get_array("firstBatch")?;
    assert_eq!(
        returned[0],
        Bson::Document(doc! { "c0": "First", "c1": "Release" })
    );
    assert!(replies.try_recv().is_err());

    block_on(app.scope(async {
        let mut edit = Article::get(1).require().await?;
        replies.try_recv()?; // Full read by the original author.
        edit.title = "My proposal".into();
        edit.draft.as_mut().unwrap().summary = "Proposed summary".into();
        Article {
            id: 1,
            title: "Published".into(),
            draft: Some(Draft {
                summary: "Current summary".into(),
                note: Some("Private revision".into()),
            }),
        }
        .upsert()
        .await?;
        let refused = edit.insert().await.err().expect("key is occupied");
        assert!(matches!(refused.reason, kor_data::Error::Conflict));
        let edit = refused.proposal;
        assert!(matches!(
            edit.compare(&permit, WithNote::project).await?,
            Conflict::Unavailable
        ));
        assert!(replies.try_recv().is_err(), "read a denied comparison");

        let Conflict::Compared { proposed, current } =
            edit.compare(&permit, Preview::project).await?
        else {
            panic!("the permitted preview should be available")
        };
        assert_eq!(proposed.title, "My proposal");
        assert_eq!(proposed.excerpt.as_deref(), Some("Proposed summary"));
        assert_eq!(current.title, "Published");
        assert_eq!(current.excerpt.as_deref(), Some("Current summary"));
        // Inspect the server's answer before any Rust-side decoding or filtering.
        let reply = replies.try_recv()?;
        let returned = reply.get_document("cursor")?.get_array("firstBatch")?;
        assert_eq!(
            returned.as_slice(),
            [Bson::Document(
                doc! { "c0": "Published", "c1": "Current summary" }
            )]
        );

        let drafts = permit.and(&Permit::from(Article::rule(|a| a.title != "Published")));
        assert!(matches!(
            edit.compare(&drafts, Preview::project).await?,
            Conflict::Unavailable
        ));
        let reply = replies.try_recv()?;
        assert!(
            reply
                .get_document("cursor")?
                .get_array("firstBatch")?
                .is_empty()
        );
        assert!(replies.try_recv().is_err());
        assert_eq!(
            edit.draft.as_ref().unwrap().note.as_deref(),
            Some("Private note")
        );
        let refused = edit
            .insert()
            .await
            .err()
            .expect("comparison did not release the key");
        assert!(matches!(refused.reason, kor_data::Error::Conflict));
        assert_eq!(
            Article::records()
                .under(&permit)
                .order_by(|a| a.id)
                .select(|a| a.title)
                .all()
                .await?,
            ["Published", "Second"]
        );
        Test::Ok(())
    }))??;
    Ok(())
}

#[test]
fn a_title_edit_keeps_the_draft_and_missing_and_null_both_read_as_none() -> Test {
    let uri = std::env::var("KOR_TEST_MONGODB")?;
    let native = Client::with_uri_str(&uri)?
        .database("embedded")
        .collection::<Document>("articles");
    let inspect = || -> Test<Document> {
        Ok(native
            .find_one(doc! { "id": 7_i64 })
            .run()?
            .expect("saved article"))
    };
    let open = |expected| -> Test<App> {
        let db = mongodb(uri.clone(), "embedded");
        let articles = db.named_collection::<Article>("articles")?;
        assert_eq!(block_on(articles.ensure())?, expected);
        Ok(App::builder().store(articles).build()?)
    };

    let original_id = {
        let app = open(SchemaChange::Created)?;
        let article = Article {
            id: 7,
            title: "First title".into(),
            draft: Some(Draft {
                summary: "Keep the summary".into(),
                note: Some(String::new()),
            }),
        };
        let mut saved = block_on(app.scope(article.save()))??;
        let before = inspect()?;
        assert!(!before.keys().any(|k| k.starts_with("__kor_")));
        assert_eq!(before.get_str("title")?, "First title");
        saved.title = "Second title".into();
        block_on(app.scope(saved.save()))??;
        before.get_object_id("_id")?
    };

    let app = open(SchemaChange::Unchanged)?;
    let read = || block_on(app.scope(Article::get(7).require()));
    let edited = read()??;
    assert_eq!(edited.title, "Second title");
    let draft = edited.draft.as_ref().unwrap();
    assert_eq!(draft.summary, "Keep the summary");
    assert_eq!(draft.note.as_deref(), Some(""));
    let after = inspect()?;
    assert_eq!(after.get_object_id("_id")?, original_id);
    assert!(!after.keys().any(|k| k.starts_with("__kor_")));
    assert_eq!(after.get_i64("id")?, 7);
    assert_eq!(after.get_str("title")?, "Second title");
    let stored = after.get_document("draft")?;
    assert_eq!(stored.get_str("summary")?, "Keep the summary");
    assert_eq!(stored.get_str("note")?, "");

    // Seed native BSON representations independently of the managed encoder.
    let update = |change: Document| native.update_one(doc! { "_id": original_id }, change).run();
    let invalid = update(doc! { "$set": { "draft": {} } }).unwrap_err();
    assert!(matches!(
        invalid.kind.as_ref(),
        ErrorKind::Write(WriteFailure::WriteError(error)) if error.code == 121
    ));
    assert_eq!(inspect()?, after);

    update(doc! { "$set": { "draft.note": Bson::Null } })?;
    let with_null = inspect()?;
    let stored = with_null.get_document("draft")?;
    assert_eq!(stored.get("note"), Some(&Bson::Null));
    let article = read()??;
    let draft = article.draft.as_ref().unwrap();
    assert_eq!(draft.summary, "Keep the summary");
    assert_eq!(draft.note, None);

    update(doc! { "$unset": { "draft": "" } })?;
    assert!(!inspect()?.contains_key("draft"));
    assert!(read()??.draft.is_none());

    update(doc! { "$set": { "draft": Bson::Null } })?;
    assert_eq!(inspect()?.get("draft"), Some(&Bson::Null));
    assert!(read()??.draft.is_none());
    Ok(())
}

#[test]
fn physical_document_paths_cannot_hide_an_authored_field() -> Test {
    #[entity]
    struct Shadow {
        id: i64,
        _id: String,
    }
    #[entity]
    struct Coordinate {
        id: i64,
        __kor_scope_project: String,
    }
    let db = mongodb(std::env::var("KOR_TEST_MONGODB")?, "embedded");
    assert!(matches!(
        db.named_collection::<Shadow>("shadow"),
        Err(Error::Schema)
    ));
    assert!(matches!(
        db.named_collection::<Coordinate>("coordinates"),
        Err(Error::Schema)
    ));
    Ok(())
}
