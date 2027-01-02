#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error as Refusal, Manage, Pending, Record, on_enter, on_exit, while_matching};
use kor_data_relational::{Column, Database, Error, SchemaChange, Session, Table, Value};
use p1_domain::{Todo, TodoId};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(contract(|| p1_relational::sqlite(dir.path())))?;
    dir.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(contract(p1_relational::postgres))
}

fn reactions(db: &Database) -> Result<Table<Todo>, Error> {
    db.named_table::<Todo>("ongoing_todos")?
        .with(on_enter("entered", Todo::pending()))?
        .with(on_exit("exited", Todo::pending()))?
        .with(while_matching(
            "shipping",
            Todo::rule(|t| t.title == "Ship"),
        ))
}

fn tasks(db: &Database) -> Result<Table<Todo>, Error> {
    reactions(db)?.with(while_matching("prepare", Todo::pending()))
}

fn todo(id: TodoId) -> Todo {
    Todo {
        id,
        title: "Pack".into(),
        done: false,
    }
}

async fn contract(open: impl Fn() -> Database) -> Test {
    let id = TodoId::fresh();
    let other = TodoId::fresh();
    let job = |key, name: &str, revision| Pending {
        name: name.into(),
        key,
        revision,
    };
    {
        let table = tasks(&open())?;
        assert_eq!(table.ensure().await?, SchemaChange::Created);
        let app = App::builder().store(table).build()?;
        app.scope(todo(other).save()).await??;
        app.scope(async {
            let mut current = todo(id).save().await?;
            let mut stale = Todo::get(id).require().await?;
            for i in 1..=16 {
                current.title = format!("Pack {i}");
                current.save().await?;
            }
            stale.done = true;
            let refused = stale.insert().await.err().unwrap();
            assert!(matches!(refused.reason, Refusal::Conflict));
            assert_eq!(Todo::get(id).require().await?.title, "Pack 16");
            Test::Ok(())
        })
        .await??;
    }

    let db = open();
    let table = tasks(&db)?;
    assert_eq!(table.ensure().await?, SchemaChange::Unchanged);
    for wrong in [
        on_enter("prepare", Todo::pending()),
        on_exit("prepare", Todo::pending()),
    ] {
        let stale = reactions(&db)?.with(wrong)?;
        assert_eq!(stale.ensure().await, Err(Error::Incompatible));
        let host = App::builder().store(stale).build()?;
        let refused = host.scope(todo(id).upsert()).await?.err().unwrap();
        assert!(matches!(refused.reason, Refusal::Incompatible));
    }

    let work = table.outbox()?;
    let ordered = |mut rows: Vec<Pending<TodoId>>| {
        rows.sort_by_key(|job| job.key == other);
        rows
    };
    let prior = [
        job(id, "entered", 1),
        job(id, "prepare", 17),
        job(other, "entered", 1),
        job(other, "prepare", 1),
    ];
    assert_eq!(ordered(work.pending().await?), prior);
    let failing = App::builder()
        .store(tasks(&open().wrap_sessions(Interrupt))?)
        .build()?;
    for done in [false, true] {
        failing
            .scope(async {
                let mut task = Todo::get(id).require().await?;
                task.title = "Ship".into();
                task.done = done;
                let refused = task.save().await.err().unwrap();
                assert!(matches!(refused.reason, Refusal::Provider(e)
                    if e.downcast_ref::<Error>() == Some(&INTERRUPTED)));
                assert_eq!(Todo::get(id).require().await?.title, "Pack 16");
                Test::Ok(())
            })
            .await??;
        assert_eq!(ordered(work.pending().await?), prior);
    }

    let app = App::builder().store(table).build()?;
    app.scope(async {
        let mut task = Todo::get(id).require().await?;
        task.done = true;
        task.title = "Ship".into();
        task.save().await?;
        assert_eq!(
            ordered(work.pending().await?),
            [
                job(id, "entered", 1),
                job(id, "exited", 18),
                job(id, "shipping", 18),
                job(other, "entered", 1),
                job(other, "prepare", 1),
            ]
        );
        todo(id).upsert().await?;
        todo(id).upsert().await?;
        Test::Ok(())
    })
    .await??;
    let prior = [
        job(id, "entered", 1),
        job(id, "entered", 19),
        job(id, "exited", 18),
        job(id, "prepare", 20),
        job(other, "entered", 1),
        job(other, "prepare", 1),
    ];
    assert_eq!(ordered(tasks(&open())?.outbox()?.pending().await?), prior);

    // Interrupt after the database has removed the current request. The
    // record, exit and request must still agree after rollback.
    failing
        .scope(async {
            let refused = Todo::get(id).require().await?.delete().await.unwrap_err();
            assert!(matches!(refused.reason, Refusal::Provider(e)
                if e.downcast_ref::<Error>() == Some(&INTERRUPTED)));
            assert!(Todo::get(id).await?.is_some());
            Test::Ok(())
        })
        .await??;
    assert_eq!(ordered(work.pending().await?), prior);

    app.scope(async {
        let old = Todo::get(id).require().await?;
        Todo::get(id).require().await?.delete().await?;
        assert!(Todo::get(id).await?.is_none());
        let stale = old.delete().await.unwrap_err();
        assert!(matches!(stale.reason, Refusal::Conflict));
        assert_eq!(
            ordered(work.pending().await?),
            [
                job(id, "entered", 1),
                job(id, "entered", 19),
                job(id, "exited", 18),
                job(id, "exited", 21),
                job(other, "entered", 1),
                job(other, "prepare", 1),
            ],
            "a deletion missed its exit or left current work behind"
        );

        // Reusing the key must leave the old exit intact. Even an identical
        // value represents a fresh entry with its own current request.
        stale.proposal.save().await?;
        let restored = Todo::get(id).require().await?;
        assert_eq!(restored.title, "Pack");
        assert!(!restored.done);
        Test::Ok(())
    })
    .await??;
    let jobs = ordered(tasks(&open())?.outbox()?.pending().await?);
    let fresh = jobs
        .iter()
        .find(|j| j.key == id && j.name == "prepare")
        .unwrap()
        .revision;
    assert!(fresh > 21, "recreation reused a deletion's work revision");
    assert_eq!(
        jobs,
        [
            job(id, "entered", 1),
            job(id, "entered", 19),
            job(id, "entered", fresh),
            job(id, "exited", 18),
            job(id, "exited", 21),
            job(id, "prepare", fresh),
            job(other, "entered", 1),
            job(other, "prepare", 1),
        ]
    );
    composite(&db).await
}

// A real update or removal reached the database. Its transaction must roll
// back both the record edit and every kind of work affected by that edit.
const INTERRUPTED: Error = Error::Driver("interrupted during reconciliation");
struct Interrupt(Box<dyn Session>);

impl Session for Interrupt {
    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error> {
        let n = self.0.execute(sql, params)?;
        if sql.starts_with(r#"UPDATE "__kor_work_ongoing_todos""#)
            || sql.starts_with(r#"DELETE FROM "__kor_work_ongoing_todos""#)
        {
            assert_eq!(n, 1);
            return Err(INTERRUPTED);
        }
        Ok(n)
    }

    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
        self.0.query(sql, params)
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, Error> {
        self.0.columns(table)
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, Error> {
        self.0.unique_keys(table)
    }
}

#[entity]
struct Translation {
    #[key]
    article: i64,
    title: Option<String>,
    #[key]
    language: String,
}

async fn composite(db: &Database) -> Test {
    let blank = Translation::rule(|t| t.title.is_none());
    let table = db
        .named_table::<Translation>("ongoing_translations")?
        .with(while_matching("translate", blank))?;
    table.ensure().await?;
    let work = table.outbox()?;
    let app = App::builder().store(table).build()?;
    app.scope(async {
        for (article, language) in [(1, "fr"), (1, "pt"), (2, "pt")] {
            Translation {
                article,
                language: language.into(),
                title: None,
            }
            .save()
            .await?;
        }
        let mut first = Translation::get((1, "pt")).require().await?;
        first.save().await?;
        first.title = Some("Uma noite".into());
        first.save().await?;
        Test::Ok(())
    })
    .await??;
    let jobs = work.pending().await?;
    let keys: Vec<_> = jobs
        .into_iter()
        .map(|job| (job.key, job.revision))
        .collect();
    assert_eq!(keys, [((1, "fr".into()), 1), ((2, "pt".into()), 1)]);
    Ok(())
}

#[cfg(all(feature = "sqlite", feature = "postgres"))]
#[test]
fn offline_move_preserves_current_work_and_historical_entries() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(async {
        let source = p1_relational::sqlite(dir.path());
        let target = p1_relational::isolated_postgres("ongoing").await?;
        let table = tasks(&source)?;
        table.ensure().await?;
        let id = TodoId::fresh();
        let app = App::builder().store(table).build()?;
        app.scope(todo(id).save()).await??;
        app.scope(todo(id).upsert()).await??;
        let before = tasks(&source)?.outbox()?.pending().await?;
        source
            .handoff_to(&target)
            .include(tasks(&source)?)?
            .transfer()
            .await?;
        let table = tasks(&target)?;
        assert_eq!(table.ensure().await?, SchemaChange::Unchanged);
        let work = table.outbox()?;
        assert_eq!(work.pending().await?, before);
        let app = App::builder().store(table).build()?;
        app.scope(todo(id).upsert()).await??;
        let jobs = work.pending().await?;
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0], before[0]);
        assert_eq!((jobs[1].name.as_str(), jobs[1].revision), ("prepare", 3));
        Test::Ok(())
    })?;
    dir.close()?;
    Ok(())
}
