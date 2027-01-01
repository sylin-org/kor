#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Record, Tenant, on_enter, on_exit};
use kor_data_relational::{Database, Error as RelationalError, SchemaChange};
use p1_domain::{Todo, TodoId};

type Test = Result<(), Box<dyn std::error::Error>>;

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(contract(|| {
        p1_relational::sqlite(dir.path()).with_legacy_tenants()
    }))?;
    dir.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(contract(|| p1_relational::postgres().with_legacy_tenants()))
}

fn todo(id: TodoId, done: bool) -> Todo {
    Todo {
        id,
        title: "Pack".into(),
        done,
    }
}

async fn contract(open: impl Fn() -> Database) -> Test {
    let id = TodoId::fresh();
    {
        let db = open();
        let table = db
            .named_table::<Todo>("react_todos")?
            .with(on_enter("reminder", Todo::pending()))?
            .with(on_exit("completed", Todo::pending()))?;
        assert_eq!(table.ensure().await?, SchemaChange::Created);
        let outbox = table.outbox()?;
        let app = App::builder().store(table).build()?;

        let proposed = app
            .scope(async {
                // Starting outside the rule creates no exit.
                todo(TodoId::fresh(), true).save().await?;
                let mut task = todo(id, false).save().await?;
                let mut stale = Todo::require(id).await?;
                task.title = "Pack today".into();
                task.save().await?;
                stale.done = true;
                let refused = stale.insert().await.err().unwrap();
                assert!(matches!(refused.reason, Error::Conflict));
                assert!(!Todo::require(id).await?.done);
                Ok::<_, Box<dyn std::error::Error>>(refused.proposal)
            })
            .with(Tenant(3))
            .await??;
        let first = outbox.pending().await?;
        assert!(matches!(first.as_slice(), [job] if job.name == "reminder" && job.revision == 1));

        app.scope(async {
            // Saving the refused proposal replaces the current fields and
            // generates the exit from the pending set.
            let mut task = proposed.save().await?;
            let stored = Todo::require(id).await?;
            assert!(stored.done);
            assert_eq!(stored.title, "Pack");
            task.title = "Packed".into();
            task.save().await?;
            todo(id, false).upsert().await?;
            todo(id, false).upsert().await?;
            Test::Ok(())
        })
        .with(Tenant(3))
        .await??;
        app.scope(todo(id, false).save()).with(Tenant(7)).await??;
        missing_reaction(&db, &app).await?;
    }

    // A fresh host can read the outstanding work without attaching listeners.
    // Reversing registration order preserves the original contract.
    let db = open();
    let table = db
        .named_table::<Todo>("react_todos")?
        .with(on_exit("completed", Todo::pending()))?
        .with(on_enter("reminder", Todo::pending()))?;
    assert_eq!(table.ensure().await?, SchemaChange::Unchanged);
    let mut jobs = table.outbox()?.pending().await?;
    jobs.sort_unstable_by_key(|job| (job.tenant.0, job.revision));
    let expected = [
        ("reminder", Tenant(3), 1),
        ("completed", Tenant(3), 3),
        ("reminder", Tenant(3), 5),
        ("reminder", Tenant(7), 1),
    ];
    assert_eq!(jobs.len(), expected.len());
    for (job, event) in jobs.iter().zip(expected) {
        assert_eq!((job.name.as_str(), job.tenant, job.revision), event);
        assert_eq!(job.key, id);
    }
    bound_conditions(&db).await?;
    composite_key(&db).await
}

async fn missing_reaction(db: &Database, current: &App) -> Test {
    let missing = db
        .named_table::<Todo>("react_todos")?
        .with(on_enter("reminder", Todo::pending()))?;
    assert!(matches!(
        missing.ensure().await,
        Err(RelationalError::Incompatible)
    ));
    let partial = App::builder().store(missing).build()?;
    let id = TodoId::fresh();
    let refused = partial.scope(todo(id, false).save()).await?.err().unwrap();
    assert!(matches!(refused.reason, Error::Incompatible));
    assert!(current.scope(Todo::find(id)).await??.is_none());
    Ok(())
}

async fn bound_conditions(db: &Database) -> Test {
    let labels = || db.named_table::<Todo>("react_labels");
    let title = |name: &str| Todo::rule(|t| t.title == name);
    let table = || labels()?.with(on_enter("packing", title("Pack")));
    assert!(matches!(
        labels()?.with(on_enter("   ", Todo::pending())),
        Err(RelationalError::InvalidValue)
    ));
    assert!(matches!(
        table()?.with(on_exit("packing", title("Ship"))),
        Err(RelationalError::Incompatible)
    ));

    // Each predicate has the same shape and a different bound value.
    // Exactly one matches each version of the same row.
    let work = table()?.with(on_enter("dispatch", title("Ship")))?;
    work.ensure().await?;
    let outbox = work.outbox()?;
    let app = App::builder().store(work).build()?;
    let id = TodoId::fresh();
    app.scope(async {
        let mut row = todo(id, false).upsert().await?;
        row.title = "Ship".into();
        row.save().await?;
        Test::Ok(())
    })
    .await??;
    let mut jobs = outbox.pending().await?;
    jobs.sort_unstable_by_key(|job| job.revision);
    let requests: Vec<_> = jobs
        .iter()
        .map(|job| (job.name.as_str(), job.key, job.revision))
        .collect();
    assert_eq!(requests, [("packing", id, 1), ("dispatch", id, 2)]);

    for changed in [
        on_enter("dispatch", title("Mail")),
        on_exit("dispatch", title("Ship")),
    ] {
        assert!(matches!(
            table()?.with(changed)?.ensure().await,
            Err(RelationalError::Incompatible)
        ));
    }
    Ok(())
}

#[entity]
struct Edition {
    #[key]
    language: String,
    released: bool,
    #[key]
    number: i64,
}

async fn composite_key(db: &Database) -> Test {
    let table = db
        .named_table::<Edition>("react_editions")?
        .with(on_enter("publish", Edition::rule(|e| e.released)))?;
    table.ensure().await?;
    let outbox = table.outbox()?;
    let app = App::builder().store(table).build()?;
    let language = "Português / BR";
    let number = i64::MAX - 2;
    app.scope(async {
        Edition {
            language: language.into(),
            released: false,
            number,
        }
        .save()
        .await?;
        let mut edition = Edition::require((language, number)).await?;
        edition.released = true;
        edition.save().await?;
        Test::Ok(())
    })
    .await??;
    let jobs = outbox.pending().await?;
    let [publish] = jobs.as_slice() else {
        panic!("expected one publication")
    };
    assert_eq!(publish.name, "publish");
    assert_eq!(publish.key, (language.to_owned(), number));
    assert_eq!(publish.revision, 2);
    Ok(())
}
