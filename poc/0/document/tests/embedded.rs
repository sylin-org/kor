#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Manage, Record};
use kor_data_document::{Error, SchemaChange};
use kor_data_mongodb::mongodb;
use mongodb::bson::{Bson, Document, doc};
use mongodb::error::{ErrorKind, WriteFailure};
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
fn a_title_edit_keeps_the_draft_and_missing_and_null_both_read_as_none() -> Test {
    let uri = std::env::var("KOR_TEST_MONGODB")?;
    let native = Client::with_uri_str(&uri)?
        .database("embedded")
        .collection::<Document>("articles");
    let inspect = || -> Test<Document> {
        Ok(native
            .find_one(doc! { "left.tenant": 0_i64, "right.id": 7_i64 })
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
        assert_eq!(before.get_document("left")?.get_i64("revision")?, 1);
        saved.title = "Second title".into();
        block_on(app.scope(saved.save()))??;
        before.get_object_id("_id")?
    };

    let app = open(SchemaChange::Unchanged)?;
    let read = || block_on(app.scope(Article::require(7)));
    let edited = read()??;
    assert_eq!(edited.title, "Second title");
    let draft = edited.draft.as_ref().unwrap();
    assert_eq!(draft.summary, "Keep the summary");
    assert_eq!(draft.note.as_deref(), Some(""));
    let after = inspect()?;
    assert_eq!(after.get_object_id("_id")?, original_id);
    let left = after.get_document("left")?;
    assert_eq!(left.get_i64("tenant")?, 0);
    assert_eq!(left.get_i64("revision")?, 2);
    let right = after.get_document("right")?;
    assert_eq!(right.get_i64("id")?, 7);
    assert_eq!(right.get_str("title")?, "Second title");
    let stored = right.get_document("draft")?;
    assert_eq!(stored.get_str("summary")?, "Keep the summary");
    assert_eq!(stored.get_str("note")?, "");

    // Seed native BSON representations independently of the managed encoder.
    let update = |mut change: Document| {
        change.insert("$inc", doc! { "left.revision": 1_i64 });
        native.update_one(doc! { "_id": original_id }, change).run()
    };
    let invalid = update(doc! { "$set": { "right.draft": {} } }).unwrap_err();
    assert!(matches!(
        invalid.kind.as_ref(),
        ErrorKind::Write(WriteFailure::WriteError(error)) if error.code == 121
    ));
    assert_eq!(inspect()?, after);

    update(doc! { "$set": { "right.draft.note": Bson::Null } })?;
    let with_null = inspect()?;
    let stored = with_null.get_document("right")?.get_document("draft")?;
    assert_eq!(stored.get("note"), Some(&Bson::Null));
    let article = read()??;
    let draft = article.draft.as_ref().unwrap();
    assert_eq!(draft.summary, "Keep the summary");
    assert_eq!(draft.note, None);

    update(doc! { "$unset": { "right.draft": "" } })?;
    assert!(!inspect()?.get_document("right")?.contains_key("draft"));
    assert!(read()??.draft.is_none());

    update(doc! { "$set": { "right.draft": Bson::Null } })?;
    assert_eq!(
        inspect()?.get_document("right")?.get("draft"),
        Some(&Bson::Null)
    );
    assert!(read()??.draft.is_none());
    Ok(())
}
