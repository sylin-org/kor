#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Outcome, Record, transaction};
use kor_data_relational::Database;
use linqr::{Under, guard::Permit};
use p1_records::{Account, account, accounts};
use p1_staffing::{Agent, AgentId, Ticket, staffing};
use std::sync::Barrier;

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

async fn host(db: &Database) -> Result<App, Box<dyn std::error::Error>> {
    let roster = db
        .named_table::<Agent>("staff_agents")?
        .related(db.named_table::<Ticket>("staff_tickets")?, staffing()?)?;
    let (agents, tickets) = roster.into_tables();
    let agents = std::sync::Arc::new(agents);
    let tickets = std::sync::Arc::new(tickets);
    let app = accounts::<Agent>()
        .with(account::<Ticket>())
        .store_shared(agents.clone())
        .store_shared(tickets.clone())
        .build()?;
    app.scope(agents.ensure_related(&tickets)).await??;
    Ok(app)
}

fn agent(name: &str) -> Agent {
    new!(Agent {
        name: name.into(),
        capacity: 1
    })
}

fn ticket(subject: &str, owner: AgentId) -> Ticket {
    new!(Ticket {
        subject: subject.into(),
        assigned: true,
        assignee: Some(owner),
        reporter: None
    })
}

async fn contract(db: Database) -> Test {
    let app = host(&db).await?;
    isolated_accounts(&app).await?;
    app.scope(assignments()).await??;
    let other = host(&db).await?;
    race(&app, &other).await?;
    transaction_race(&app, &other).await
}

async fn isolated_accounts(app: &App) -> Test {
    let owner = agent("Sam");
    let work = ticket("First", owner.id);
    app.scope(owner.save()).with(Account("east")).await??;
    app.scope(work.save()).with(Account("east")).await??;

    app.scope(async {
        let mut resolved = work.duplicate();
        resolved.subject = "Second".into();
        resolved.assigned = false;
        // Even a resolved ticket needs its referenced agent in this account.
        let refused = resolved.save().await.err().unwrap();
        assert!(matches!(refused.reason, Error::Rejected(_)));
        assert!(Ticket::get(work.id).await?.is_none());
        owner.save().await?;
        let mut retry = refused.proposal;
        retry.assigned = true;
        retry.save().await?;
        assert_eq!(Ticket::get(work.id).require().await?.subject, "Second");
        Test::Ok(())
    })
    .with(Account("west"))
    .await??;
    assert_eq!(
        app.scope(Ticket::get(work.id).require())
            .with(Account("east"))
            .await??
            .subject,
        "First"
    );
    Ok(())
}

async fn assignments() -> Test {
    let sam = agent("Sam").save().await?.id;
    let jo = agent("Jo").save().await?.id;
    let open = ticket("Open", sam).save().await?.id;
    let mut hidden = ticket("Private", jo).save().await?;
    let permit = Permit::from(Ticket::rule(|t| t.subject != "Private"));
    let mut visible = Ticket::records().under(&permit).all().await?;
    assert_eq!(visible.len(), 1);
    let mut work = visible.pop().unwrap();
    assert_eq!(work.id, open);

    // Jo can report another ticket even while her only slot is occupied.
    work.reporter = Some(jo);
    work.save().await?;
    work.assignee = Some(jo);
    assert!(matches!(
        work.save().await.err().unwrap().reason,
        Error::Rejected(_)
    ));
    let refused = work.duplicate().upsert().await.err().unwrap();
    assert!(matches!(refused.reason, Error::Rejected(_)));
    assert_eq!(refused.proposal.assignee, Some(jo));
    let stored = Ticket::get(open).require().await?;
    assert_eq!((stored.assignee, stored.reporter), (Some(sam), Some(jo)));

    let mut owner = Agent::get(jo).require().await?;
    owner.capacity = 0;
    assert!(matches!(
        owner.save().await.err().unwrap().reason,
        Error::Rejected(_)
    ));
    assert_eq!(Agent::get(jo).require().await?.capacity, 1);

    hidden.assigned = false;
    hidden.save().await?;
    work.save().await?;
    assert_eq!(Ticket::get(open).require().await?.assignee, Some(jo));
    ticket("Backfill", sam).save().await?;
    hidden.assigned = true;
    assert!(matches!(
        hidden.save().await.err().unwrap().reason,
        Error::Rejected(_)
    ));
    assert!(!Ticket::get(hidden.id).require().await?.assigned);
    owner.capacity = 2;
    owner.save().await?;
    hidden.save().await?;
    assert!(Ticket::get(hidden.id).require().await?.assigned);
    Ok(())
}

// Compete for the same last slot without updating a common row.
// The note only changes if the transaction wins the last slot.
async fn transaction_race(first: &App, second: &App) -> Test {
    let owner = first.scope(agent("Riley").save()).await??.id;
    let draft = |title| Ticket {
        assigned: false,
        ..ticket(title, owner)
    };
    let mut note = first.scope(draft("Draft").save()).await??;
    let mut grouped = first.scope(draft("Grouped").save()).await??;
    let mut solo = second.scope(draft("Solo").save()).await??;
    note.subject = "Taken".into();
    grouped.assigned = true;
    solo.assigned = true;
    let start = Barrier::new(2);
    let (pair, single) = std::thread::scope(|threads| {
        let group = threads.spawn(|| {
            start.wait();
            block_on(first.scope(transaction(async {
                note.save().await?;
                grouped.save().await?;
                Ok(())
            })))
            .unwrap()
        });
        let direct = threads.spawn(|| {
            start.wait();
            block_on(second.scope(solo.save()))
                .unwrap()
                .map(drop)
                .map_err(|refused| refused.reason)
        });
        (group.join().unwrap(), direct.join().unwrap())
    });
    let won = match (pair, single) {
        (Ok(Outcome::Committed(())), Err(Error::Conflict | Error::Rejected(_))) => true,
        (Err(Error::Conflict | Error::Rejected(_)), Ok(())) => false,
        result => panic!("one assignment must commit: {result:?}"),
    };
    assert_eq!(
        first
            .scope(Ticket::get(grouped.id).require())
            .await??
            .assigned,
        won
    );
    assert_eq!(
        first.scope(Ticket::get(solo.id).require()).await??.assigned,
        !won
    );
    assert_eq!(
        second.scope(Ticket::get(note.id).require()).await??.subject,
        if won { "Taken" } else { "Draft" }
    );
    Ok(())
}

async fn race(first: &App, second: &App) -> Test {
    let mut owner = first.scope(agent("Taylor").save()).await??;
    let draft = ticket("Last slot", owner.id);
    let id = draft.id;
    owner.capacity = 0;
    let start = Barrier::new(2);
    let (reduction, assignment) = std::thread::scope(|threads| {
        let reduce = threads.spawn(|| {
            start.wait();
            block_on(first.scope(owner.save()))
                .unwrap()
                .map(drop)
                .map_err(|refused| refused.reason)
        });
        let assign = threads.spawn(|| {
            start.wait();
            block_on(second.scope(draft.save()))
                .unwrap()
                .map_err(Box::new)
        });
        (reduce.join().unwrap(), assign.join().unwrap())
    });
    let assigned = match (reduction, assignment) {
        (Ok(()), Err(refused)) => {
            assert!(matches!(
                refused.reason,
                Error::Conflict | Error::Rejected(_)
            ));
            assert_eq!(refused.proposal.id, id);
            false
        }
        (Err(Error::Conflict | Error::Rejected(_)), Ok(saved)) => {
            assert_eq!(saved.id, id);
            true
        }
        _ => panic!("exactly one of the capacity reduction and assignment may commit"),
    };
    let stored = second.scope(Agent::get(owner.id).require()).await??;
    let found = first.scope(Ticket::get(id)).await??;
    assert_eq!(stored.capacity, u64::from(assigned));
    assert_eq!(found.is_some(), assigned);
    if let Some(row) = found {
        assert!(row.assigned && row.assignee == Some(owner.id));
    }
    Ok(())
}
