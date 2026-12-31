#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::App;
use kor::prelude::*;
use kor_data::{Error, Manage, Record, Tracked, rules};
use kor_data_relational::{Database, SchemaChange};
use linqr::policy::Policy;
use p1_domain::{Country, Todo};
use p1_records::task;
use std::error::Error as StdError;

type Test = Result<(), Box<dyn StdError>>;

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    let db = p1_relational::sqlite(dir.path());
    block_on(contract(db))?;
    dir.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(contract(p1_relational::postgres()))
}

#[entity]
struct Document {
    #[key]
    code: String,
    title: String,
    notes: Option<String>,
    content: Vec<u8>,
}

#[entity]
struct Incomplete {
    #[linqr(skip)]
    private: String,
}

#[value]
struct Credits {
    by: String,
    #[linqr(skip)]
    _note: String,
}

#[entity]
struct Work {
    credit: Credits,
}

#[value]
struct Details {
    title: String,
    pages: u64,
}

#[entity]
struct Book {
    details: Details,
}

#[entity]
struct Draft {
    details: Option<Details>,
}

async fn save<T: Record>(value: T) -> Result<Tracked<T>, kor_data::Refused<T>> {
    value.save().await
}

async fn contract(db: Database) -> Test {
    assert!(matches!(
        db.table::<Incomplete>(),
        Err(kor_data_relational::Error::Incomplete)
    ));
    assert_eq!(
        new!(Incomplete {
            private: "kept".into()
        })
        .private,
        "kept"
    );
    assert!(matches!(
        db.table::<Work>(),
        Err(kor_data_relational::Error::Incomplete)
    ));
    assert!(matches!(
        db.table::<Draft>(),
        Err(kor_data_relational::Error::Unsupported)
    ));
    let books = db.table::<Book>()?;
    books.ensure().await?;
    let library = App::builder().store(books).build()?;
    library
        .scope(async {
            let saved = new!(Book {
                details: Details {
                    title: "The Book".into(),
                    pages: 12
                }
            })
            .save()
            .await?;
            let mut loaded = Book::require(saved.id).await?;
            assert_eq!(loaded.details.title, "The Book");
            loaded.details.pages += 1;
            loaded.save().await?;
            let titles = Book::query(|b| b.details.pages > 12)
                .select(|b| b.details.title)
                .all()
                .await?;
            assert_eq!(titles, ["The Book"]);
            Test::Ok(())
        })
        .await??;
    let items = || db.named_table::<Todo>("work_items");
    let countries = || db.named_table::<Country>("country list");
    items()?.ensure().await?;
    countries()?.ensure().await?;
    db.table::<Document>()?.ensure().await?;

    let app = App::builder()
        .store(items()?)
        .store(countries()?)
        .store(db.table::<Document>()?)
        .build()?;
    let other = App::builder().store(items()?).build()?;
    let (id, untitled) = p1_records::todos(&app, &other).await?;
    app.scope(async {
        let country = Country {
            code: "BR".into(),
            name: "Brazil".into(),
        };
        let mut br = country.save().await?;
        let code = br.code.clone();
        assert_eq!(Country::require(&code).await?.name, "Brazil");
        br.name = "Brasil".into();
        br.save().await?;
        assert_eq!(Country::require("BR").await?.name, "Brasil");
        assert!(Country::find("PT").await?.is_none());

        let mut doc = Document {
            code: "q1".into(),
            title: "One".into(),
            notes: None,
            content: vec![0, 255, 0, 4],
        }
        .save()
        .await?;
        doc.title = "Two".into();
        doc.save().await?;
        let mut recovered = Document::require("q1").await?;
        assert_eq!(recovered.notes, None);
        assert_eq!(recovered.content, [0, 255, 0, 4]);
        recovered.notes = Some(String::new());
        recovered.save().await?;
        assert_eq!(Document::require("q1").await?.notes.as_deref(), Some(""));

        Test::Ok(())
    })
    .await??;

    let reader = App::builder().read_from(items()?).build()?;
    reader
        .scope(async {
            let mut row = Todo::query(|t| t.title == "Another")
                .first()
                .await?
                .unwrap();
            assert_eq!(row.id, id);
            row.title = "Read only".into();
            assert!(matches!(row.save().await, Err(Error::ReadOnly)));
            assert_eq!(Todo::require(id).await?.title, "Another");
            assert!(matches!(
                task("Never", false).save().await.err().unwrap().reason,
                Error::ReadOnly
            ));
            Ok::<_, Box<dyn StdError>>(())
        })
        .await??;

    // Upgrade in a separate session, retaining the old host and a pre-existing violation.
    let completion = p1_completion::rules()?;
    let original = Policy::<Todo>::new();
    items()?.change_rules(&original, &completion).await?;
    assert_eq!(
        items()?.ensure_with(&completion).await?,
        SchemaChange::Unchanged
    );
    assert_eq!(
        items()?.ensure().await,
        Err(kor_data_relational::Error::Incompatible)
    );
    let obsolete = app.scope(task("Valid", false).save()).await?.err().unwrap();
    assert!(matches!(obsolete.reason, Error::Incompatible));
    let changed = Policy::<Todo>::new().must("completed_title", "Reserved title.", |t| {
        !t.done || t.title != "Reserved"
    })?;
    assert_eq!(
        items()?.ensure_with(&changed).await,
        Err(kor_data_relational::Error::Incompatible)
    );
    assert_eq!(
        items()?.change_rules(&original, &changed).await,
        Err(kor_data_relational::Error::Incompatible)
    );
    let wrong = App::builder().store(items()?).with(changed).build()?;
    let incompatible = wrong
        .scope(task("Allowed", true).save())
        .await?
        .err()
        .unwrap();
    assert!(matches!(incompatible.reason, Error::Incompatible));
    let current = App::builder().store(items()?).with(completion).build()?;
    current
        .scope(async {
            let mut rejected = task("", true).save().await.err().unwrap();
            assert!(matches!(rejected.reason, Error::Rejected(_)));
            assert!(matches!(
                save(task("", true)).await.err().unwrap().reason,
                Error::Rejected(_)
            ));
            let failing = rules::<Todo>()?.failing();
            let rows = Todo::records().ask(&failing.all()).await?;
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].id, untitled);
            rejected.proposal.title = "Revised".into();
            let mut saved = rejected.proposal.save().await?;
            saved.title.clear();
            assert!(matches!(saved.save().await, Err(Error::Rejected(_))));
            assert_eq!(Todo::require(saved.id).await?.title, "Revised");
            Ok::<_, Box<dyn StdError>>(())
        })
        .await??;
    Ok(())
}
