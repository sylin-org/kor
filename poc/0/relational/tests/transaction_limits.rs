#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, new};
use kor_data::{Error, Manage, Outcome, Record, transaction};
use kor_data_relational::Database;
use p1_staffing::{Agent, Ticket, staffing};

type Test = Result<(), Box<dyn std::error::Error>>;

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(contract(p1_relational::sqlite(dir.path())))?;
    dir.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(contract(p1_relational::postgres()))
}

async fn contract(db: Database) -> Test {
    let roster = db.named_table::<Agent>("transaction_agents")?.related(
        db.named_table::<Ticket>("transaction_tickets")?,
        staffing()?,
    )?;
    roster.ensure().await?;
    let (agents, tickets) = roster.into_tables();
    let app = App::builder().store(agents).store(tickets).build()?;
    app.scope(async {
        let owner = new!(Agent {
            name: "Sam".into(),
            capacity: 1
        });
        let work = new!(Ticket {
            subject: "Question".into(),
            assigned: true,
            assignee: Some(owner.id),
            reporter: None
        });
        let (sam, question) = (owner.id, work.id);
        // The parent does not exist at the first save.
        let created = transaction(async {
            work.save().await?;
            owner.save().await?;
            Ok(())
        })
        .await?;
        assert_eq!(created, Outcome::Committed(()));

        let mut agent = Agent::get(sam).require().await?;
        let mut ticket = Ticket::get(question).require().await?;
        // Reducing capacity is legal only after the second save.
        let released = transaction(async {
            agent.capacity = 0;
            agent.save().await?;
            ticket.assigned = false;
            ticket.save().await?;
            Ok(())
        })
        .await?;
        assert_eq!(released, Outcome::Committed(()));
        assert_eq!(Agent::get(sam).require().await?.capacity, 0);
        assert!(!Ticket::get(question).require().await?.assigned);

        // An invalid final state rejects both otherwise successful saves.
        let mut completed = false;
        let result = transaction(async {
            agent.name = "Revised".into();
            agent.save().await?;
            ticket.assigned = true;
            ticket.save().await?;
            completed = true;
            Ok(())
        })
        .await;
        assert!(completed, "checked capacity before both saves finished");
        assert!(
            matches!(result, Err(Error::Rejected(codes)) if codes == ["over_limit"]),
            "committed an over-limit assignment"
        );
        assert_eq!(Agent::get(sam).require().await?.name, "Sam");
        assert!(!Ticket::get(question).require().await?.assigned);
        Test::Ok(())
    })
    .await?
}

#[cfg(feature = "sqlite")]
#[test]
fn catching_an_engine_rollback_cannot_commit_the_body() -> Test {
    let dir = p1_relational::scratch()?;
    let db = p1_relational::sqlite(dir.path());
    block_on(async {
        let table = db.named_table::<Agent>("abort_agents")?;
        table.ensure().await?;
        db.run(|session| {
            session.execute(
                "CREATE TRIGGER abort_change BEFORE UPDATE ON abort_agents
                 WHEN NEW.name = 'Abandon'
                 BEGIN SELECT RAISE(ROLLBACK, 'abort the entire transaction'); END",
                &[],
            )
        })
        .await?;
        let app = App::builder().store(table).build()?;
        app.scope(async {
            let mut agent = new!(Agent {
                name: "Jo".into(),
                capacity: 1
            })
            .save()
            .await?;
            let mut confirmed = false;
            let result = transaction(async {
                agent.capacity = 2;
                agent.save().await?;
                agent.name = "Abandon".into();
                assert!(agent.save().await.is_err());
                // A new savepoint here would silently start a fresh transaction.
                agent.name = "Retry".into();
                assert!(matches!(
                    agent.save().await.err().unwrap().reason,
                    Error::TransactionAborted
                ));
                Ok(())
            })
            .on_rollback(|| confirmed = true)
            .await;
            assert!(matches!(result, Err(Error::TransactionAborted)));
            assert!(confirmed);
            let stored = Agent::get(agent.id).require().await?;
            assert_eq!((stored.name.as_str(), stored.capacity), ("Jo", 1));
            Test::Ok(())
        })
        .await?
    })?;
    dir.close()?;
    Ok(())
}

#[cfg(feature = "sqlite")]
#[test]
fn a_dropped_save_cannot_commit_even_after_the_worker_replied() -> Test {
    use std::sync::{Arc, mpsc};
    use std::task::{Context, Wake, Waker};
    use std::time::Duration;

    const WAIT: Duration = Duration::from_secs(10);
    struct Reply(mpsc::Sender<()>);
    impl Wake for Reply {
        fn wake(self: Arc<Self>) {
            self.0.send(()).unwrap();
        }
    }

    let dir = p1_relational::scratch()?;
    let db = p1_relational::sqlite(dir.path());
    let table = db.named_table::<Agent>("cancelled_agents")?;
    block_on(table.ensure())?;
    let app = App::builder().store(table).build()?;
    let agent = new!(Agent {
        name: "Sam".into(),
        capacity: 1
    });
    let id = agent.id;

    // Hold SQLite's writer lock until the save has yielded to its caller.
    let (locked, ready) = mpsc::channel();
    let (unlock, wait) = mpsc::channel();
    let writer = std::thread::spawn(move || {
        block_on(db.transaction(move |_| {
            locked.send(()).unwrap();
            wait.recv_timeout(WAIT).unwrap();
            Ok(())
        }))
    });
    ready.recv_timeout(WAIT)?;
    let result = block_on(app.scope(async {
        transaction(async {
            let (wake, replied) = mpsc::channel();
            let waker = Waker::from(Arc::new(Reply(wake)));
            let mut save = agent.save().into_future();
            assert!(
                save.as_mut()
                    .poll(&mut Context::from_waker(&waker))
                    .is_pending()
            );
            unlock.send(()).unwrap();
            replied.recv_timeout(WAIT).unwrap();
            drop(save);
            Ok(())
        })
        .await
    }))?;
    writer.join().unwrap()?;
    assert!(matches!(result, Err(Error::TransactionAborted)));
    assert!(block_on(app.scope(Agent::get(id)))??.is_none());
    dir.close()?;
    Ok(())
}
