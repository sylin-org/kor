#![forbid(unsafe_code)]
#![cfg(all(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::App;
use kor_data::{Error as SaveError, Manage, Record};
use kor_data_relational::{Column, Database, Error, Session, Value};
use p1_domain::{Country, Todo, TodoId};
use p1_records::{Account, accounts};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
const TABLE: &str = "moving_todos";
const READ: &str = "SELECT __kor_scope_account, id, title, done
                    FROM moving_todos ORDER BY __kor_scope_account";
const INTERRUPTED: Error = Error::Driver("interrupted after inserting the first row");

#[test]
fn interruption_rolls_back_the_first_insert() -> Test {
    block_on(resume("interrupt", Fault::Interrupt))
}

#[test]
fn verification_catches_a_changed_title_with_matching_keys_and_counts() -> Test {
    block_on(resume("corruption", Fault::ChangeTitle))
}

fn host(db: &Database) -> Test<App> {
    Ok(App::builder()
        .store(db.named_table::<Todo>(TABLE)?)
        .build()?)
}

fn todo(id: TodoId, title: &str) -> Todo {
    Todo {
        id,
        title: title.into(),
        done: false,
    }
}

async fn resume(name: &str, fault: Fault) -> Test {
    let dir = p1_relational::scratch()?;
    let source = p1_relational::sqlite(dir.path());
    let target = p1_relational::isolated_postgres(name).await?;
    let todos = || source.named_table::<Todo>(TABLE);
    let scoped = |db: &Database| -> Test<App> {
        Ok(accounts::<Todo>()
            .store(db.named_table::<Todo>(TABLE)?)
            .build()?)
    };
    let old = scoped(&source)?;
    old.scope(todos()?.ensure()).await??;
    let plan =
        |db: &Database| -> Test<_> { Ok(old.run(|| source.handoff_to(db).include(todos()?))??) };
    // Same identity, different accounts and contents.
    let id = TodoId::fresh();
    let mut first = old.scope(todo(id, "First").save()).await??;
    first.done = true;
    old.scope(first.save()).await??;
    old.scope(todo(id, "Second").save())
        .with(Account("north"))
        .await??;

    let fired = Arc::new(AtomicBool::new(false));
    let interrupted = target.clone().wrap_sessions({
        let fired = fired.clone();
        move |real| FaultySession {
            real,
            fault,
            fired: fired.clone(),
        }
    });
    let failed = plan(&interrupted)?.transfer().await;
    assert!(fired.load(Ordering::SeqCst));
    let expected = match fault {
        Fault::Interrupt => INTERRUPTED,
        Fault::ChangeTitle => Error::Mismatch,
    };
    assert_eq!(failed, Err(expected));

    // The old host can still read. Neither side may accept a write.
    let observed = old.scope(Todo::get(id).require()).await??;
    assert_eq!(observed.title, "First");
    assert!(observed.done);
    assert_eq!(
        old.scope(Todo::get(id).require())
            .with(Account("north"))
            .await??
            .title,
        "Second"
    );
    first.title = "Late edit".into();
    assert!(matches!(
        old.scope(first.save()).await?.err().unwrap().reason,
        SaveError::Incompatible
    ));
    let inactive = scoped(&target)?;
    let draft = todo(TodoId::fresh(), "Too early");
    let refused = inactive.scope(draft.save()).await?.err().unwrap();
    assert!(matches!(refused.reason, SaveError::Incompatible));
    let inspect = || target.run(|s| s.query(READ, &[]));
    assert!(inspect().await?.is_empty());

    // A retry cannot redirect the retired source to another empty store.
    let other = p1_relational::isolated_postgres(&format!("{name}_other")).await?;
    assert!(matches!(
        plan(&other)?.transfer().await,
        Err(Error::Incompatible | Error::Schema)
    ));

    let absent = dir.path().join("absent.sqlite");
    let wrong = kor_data_sqlite::sqlite(&absent);
    assert!(plan(&wrong)?.transfer().await.is_err());
    assert!(!absent.exists(), "retry created a new destination");

    // Resume with the original connection factory and the same physical target.
    plan(&target)?.transfer().await?;
    let row = |account: &str, title: &str, done| {
        vec![
            Value::Bytes(account.as_bytes().to_vec()),
            Value::Uuid(id.0.as_u128()),
            Value::Text(title.into()),
            Value::Bool(done),
        ]
    };
    assert_eq!(
        inspect().await?,
        [row("home", "First", true), row("north", "Second", false)]
    );
    let reopened = scoped(&target)?;
    let added = reopened.scope(refused.proposal.save()).await??;
    assert_eq!(
        scoped(&target)?
            .scope(Todo::get(added.id).require())
            .await??
            .title,
        "Too early"
    );
    let retired = p1_relational::sqlite(dir.path());
    assert_eq!(
        retired.table::<Country>()?.ensure().await,
        Err(Error::Incompatible)
    );
    let original = scoped(&retired)?;
    let refused = original
        .scope(todo(TodoId::fresh(), "Too late").save())
        .await?
        .err()
        .unwrap();
    assert!(matches!(refused.reason, SaveError::Incompatible));
    dir.close()?;
    Ok(())
}

#[test]
fn leaving_out_a_managed_table_refuses_the_handoff_before_fencing() -> Test {
    block_on(async {
        let dir = p1_relational::scratch()?;
        let source = p1_relational::sqlite(dir.path());
        let target = p1_relational::isolated_postgres("partialinventory").await?;
        let todos = source.named_table::<Todo>(TABLE)?;
        todos.ensure().await?;
        source.table::<Country>()?.ensure().await?;
        let app = host(&source)?;
        let mut row = app
            .scope(todo(TodoId::fresh(), "Still active").save())
            .await??;
        let transfer = source.handoff_to(&target).include(todos)?.transfer().await;
        assert_eq!(transfer, Err(Error::IncompleteCoverage));
        row.done = true;
        app.scope(row.save()).await??;
        dir.close()?;
        Ok(())
    })
}

#[derive(Clone, Copy)]
enum Fault {
    Interrupt,
    ChangeTitle,
}

struct FaultySession {
    real: Box<dyn Session>,
    fault: Fault,
    fired: Arc<AtomicBool>,
}

impl Session for FaultySession {
    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error> {
        if !sql.starts_with(r#"INSERT INTO "moving_todos""#)
            || self.fired.swap(true, Ordering::SeqCst)
        {
            return self.real.execute(sql, params);
        }
        let mut row = params.to_vec();
        if let Fault::ChangeTitle = self.fault {
            let Some(Value::Text(title)) = row.iter_mut().find(|v| matches!(v, Value::Text(_)))
            else {
                panic!("the transfer omitted the title");
            };
            title.make_ascii_uppercase();
        }
        let inserted = self.real.execute(sql, &row)?;
        assert_eq!(inserted, 1);
        match self.fault {
            Fault::Interrupt => Err(INTERRUPTED),
            Fault::ChangeTitle => Ok(inserted),
        }
    }

    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
        self.real.query(sql, params)
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, Error> {
        self.real.columns(table)
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, Error> {
        self.real.unique_keys(table)
    }
}

#[test]
fn a_missing_work_table_leaves_the_source_open_for_repair() -> Test {
    block_on(async {
        let dir = p1_relational::scratch()?;
        let source = p1_relational::sqlite(dir.path());
        let target = p1_relational::isolated_postgres("missing_work").await?;
        let jobs = source
            .named_table::<Todo>("tasks")?
            .with(kor_data::on_enter("remind", Todo::pending()))?;
        jobs.ensure().await?;
        let todos = source.named_table::<Todo>(TABLE)?;
        todos.ensure().await?;
        source
            .run(|s| s.execute("DROP TABLE __kor_work_tasks", &[]))
            .await?;
        let attempt = source
            .handoff_to(&target)
            .include(todos)?
            .include(jobs)?
            .transfer()
            .await;
        assert_eq!(attempt, Err(Error::Schema));
        host(&source)?
            .scope(todo(TodoId::fresh(), "Still writable").save())
            .await??;
        dir.close()?;
        Ok(())
    })
}
