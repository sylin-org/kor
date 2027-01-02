#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::App;
use kor::prelude::*;
use kor_data::{Error, Manage, Record, Refused, rules};
use kor_data_relational::{Column, Database, Error as SqlError, SchemaChange, Session, Value};
use linqr::policy::Policy;
use p1_domain::{Country, Todo, TodoId};
use p1_records::task;
use p1_records::{Account, accounts};
use std::error::Error as StdError;
use std::sync::mpsc::{Sender, channel};
use std::task::{Context, Waker};
use std::time::Duration;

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

async fn save<T: Record>(value: &T) -> Result<T, Refused<T>> {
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
            let mut loaded = Book::get(saved.id).require().await?;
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
    countries()?.ensure().await?;
    db.table::<Document>()?.ensure().await?;

    let app = accounts::<Todo>()
        .store(items()?)
        .store(countries()?)
        .store(db.table::<Document>()?)
        .build()?;
    let other = accounts::<Todo>().store(items()?).build()?;
    app.scope(items()?.ensure()).await??;
    app.scope(async {
        let country = Country {
            code: "BR".into(),
            name: "Brazil".into(),
        };
        let mut br = country.save().await?;
        let code = br.code.clone();
        assert_eq!(Country::get(&code).require().await?.name, "Brazil");
        br.name = "Brasil".into();
        br.save().await?;
        assert_eq!(Country::get("BR").require().await?.name, "Brasil");
        let Err(duplicate) = country.insert().await else {
            panic!("insert replaced an existing country")
        };
        assert!(matches!(duplicate.reason, Error::Conflict));
        assert_eq!(Country::get("BR").require().await?.name, "Brasil");
        assert!(Country::get("PT").await?.is_none());
        br.code = "PT".into();
        br.name = "Portugal".into();
        br.save().await?;
        assert_eq!(Country::get("PT").require().await?.name, "Portugal");
        assert_eq!(Country::get("BR").require().await?.name, "Brasil");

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
        let mut recovered = Document::get("q1").require().await?;
        assert_eq!(recovered.notes, None);
        assert_eq!(recovered.content, [0, 255, 0, 4]);
        recovered.notes = Some(String::new());
        recovered.save().await?;
        assert_eq!(
            Document::get("q1").require().await?.notes.as_deref(),
            Some("")
        );

        Test::Ok(())
    })
    .await??;

    let (id, untitled) = p1_records::todos(&app, &other).await?;
    let reader = accounts::<Todo>().read_from(items()?).build()?;
    reader
        .scope(async {
            let mut row = Todo::query(|t| t.title == "Another")
                .first()
                .await?
                .unwrap();
            assert_eq!(row.id, id);
            row.title = "Read only".into();
            assert!(matches!(
                row.save().await.err().unwrap().reason,
                Error::ReadOnly
            ));
            assert_eq!(Todo::get(id).require().await?.title, "Another");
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
    app.scope(items()?.change_rules(&original, &completion))
        .await??;
    assert_eq!(
        app.scope(items()?.ensure_with(&completion)).await??,
        SchemaChange::Unchanged
    );
    assert_eq!(
        app.scope(items()?.ensure()).await?,
        Err(kor_data_relational::Error::Incompatible)
    );
    let obsolete = app.scope(task("Valid", false).save()).await?.err().unwrap();
    assert!(matches!(obsolete.reason, Error::Incompatible));
    let changed = Policy::<Todo>::new().must("completed_title", "Reserved title.", |t| {
        !t.done || t.title != "Reserved"
    })?;
    assert_eq!(
        app.scope(items()?.ensure_with(&changed)).await?,
        Err(kor_data_relational::Error::Incompatible)
    );
    assert_eq!(
        app.scope(items()?.change_rules(&original, &changed))
            .await?,
        Err(kor_data_relational::Error::Incompatible)
    );
    let wrong = accounts::<Todo>().store(items()?).with(changed).build()?;
    let incompatible = wrong
        .scope(task("Allowed", true).save())
        .await?
        .err()
        .unwrap();
    assert!(matches!(incompatible.reason, Error::Incompatible));
    let current = accounts::<Todo>()
        .store(items()?)
        .with(completion)
        .build()?;
    // Reuse the violating row's key in two other partitions.
    current
        .scope(correct(&current, untitled, "Direct", async |todo| {
            todo.save().await
        }))
        .with(Account("direct"))
        .await??;
    current
        .scope(correct(&current, untitled, "Helper", save))
        .with(Account("helper"))
        .await??;
    current
        .scope(async {
            let failing = rules::<Todo>()?.failing();
            let rows = Todo::records().ask(&failing.all()).await?;
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].id, untitled);
            Ok::<_, Box<dyn StdError>>(())
        })
        .await??;
    cancel_after_admission(db, &current, untitled).await
}

async fn correct(
    app: &App,
    id: TodoId,
    title: &str,
    submit: impl AsyncFn(&Todo) -> Result<Todo, Refused<Todo>>,
) -> Test {
    let mut proposal = Todo {
        id,
        title: String::new(),
        done: true,
    };
    let Err(refused) = submit(&proposal).await else {
        panic!("accepted an untitled completed Todo")
    };
    assert!(matches!(refused.reason, Error::Rejected(codes) if codes == ["completed_title"]));
    assert_eq!(refused.proposal.id, id);
    assert_eq!(proposal.id, id);
    assert!(proposal.done && proposal.title.is_empty());
    assert!(Todo::get(id).await?.is_none());

    proposal.title = title.into();
    let mut saved = submit(&proposal).await?;
    assert_eq!(saved.id, id);
    saved.title.clear();
    assert_eq!(proposal.title, title);
    assert!(matches!(
        saved.save().await.err().unwrap().reason,
        Error::Rejected(_)
    ));
    assert!(saved.title.is_empty());
    assert_eq!(Todo::get(id).require().await?.title, title);
    saved.title = format!("{title} revised");
    // The same value can be saved to another scope without changing this one.
    app.scope(saved.save()).with(Account("copy")).await??;
    assert_eq!(
        app.scope(Todo::get(id).require())
            .with(Account("copy"))
            .await??
            .title,
        saved.title
    );
    assert_eq!(Todo::get(id).require().await?.title, title);
    saved.save().await?;
    assert_eq!(Todo::get(id).require().await?.title, saved.title);
    Ok(())
}

const WAIT: Duration = Duration::from_secs(20);

async fn cancel_after_admission(db: Database, reader: &App, id: TodoId) -> Test {
    let (open, sessions) = channel();
    let (pause, waiting) = channel();
    let (done, committed) = channel();
    let writer = db.wrap_sessions(move |real| {
        open.send(()).unwrap();
        BeforeCommit {
            real,
            pause: pause.clone(),
            done: done.clone(),
        }
    });
    let app = accounts::<Todo>()
        .store(writer.named_table::<Todo>("work_items")?)
        .with(p1_completion::rules()?)
        .build()?;
    let account = Account("pending");
    let draft = Todo {
        id,
        title: "In flight".into(),
        done: true,
    };
    app.run(|| {
        drop(save(&draft));
        drop(draft.save());
    })?;
    assert_eq!(sessions.try_iter().count(), 0);

    // The worker has executed the INSERT. Drop the caller before allowing COMMIT.
    let mut pending = Box::pin(app.scope(save(&draft)).with(account));
    assert!(
        pending
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );
    let release = waiting.recv_timeout(WAIT)?;
    drop(pending);
    assert!(reader.scope(Todo::get(id)).with(account).await??.is_none());
    release.send(())?;
    committed.recv_timeout(WAIT)?;
    assert_eq!(sessions.try_iter().count(), 1);
    let read = |partition| reader.scope(Todo::get(id).require()).with(partition);
    assert_eq!(read(account).await??.title, "In flight");
    assert_eq!(read(Account("helper")).await??.title, "Helper revised");
    Ok(())
}

struct BeforeCommit {
    real: Box<dyn Session>,
    pause: Sender<Sender<()>>,
    done: Sender<()>,
}

impl Session for BeforeCommit {
    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, SqlError> {
        if sql != "COMMIT" {
            return self.real.execute(sql, params);
        }
        let (resume, wait) = channel();
        self.pause.send(resume).unwrap();
        wait.recv_timeout(WAIT).unwrap();
        let result = self.real.execute(sql, params)?;
        self.done.send(()).unwrap();
        Ok(result)
    }

    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, SqlError> {
        self.real.query(sql, params)
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, SqlError> {
        self.real.columns(table)
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, SqlError> {
        self.real.unique_keys(table)
    }
}
