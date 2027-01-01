#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Record};
use kor_data_relational::{Database, Error as SqlError, SchemaChange};
use p1_branches::{Account, Directory, branches};
use p1_staffing::{Agent, Ticket, staffing};
use std::sync::Arc;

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
    let (agents, tickets) = db
        .named_table::<Agent>("scoped_agents")?
        .related(db.named_table::<Ticket>("scoped_work")?, staffing()?)?
        .into_tables();
    let (agents, tickets) = (Arc::new(agents), Arc::new(tickets));
    let mismatched = App::builder()
        .with(branches::<Ticket>())
        .store_shared(agents.clone())
        .store_shared(tickets.clone())
        .build()?;
    assert_eq!(
        mismatched.scope(agents.ensure_related(&tickets)).await?,
        Err(SqlError::Incompatible)
    );

    let app = kor::app!(without = ["kor-storage", "kor-storage-file"])?
        .store_shared(agents.clone())
        .store_shared(tickets.clone())
        .build()?;
    assert_eq!(
        app.scope(agents.ensure_related(&tickets)).await??,
        SchemaChange::Created
    );
    let directory = Directory::new([("Sam", "East"), ("Sam", "West")]);
    let east = directory.membership("Sam", "East").unwrap();
    let west = directory.membership("Sam", "West").unwrap();
    let account = Account("Desk".into());
    let agent = new!(Agent {
        name: "Sam".into(),
        capacity: 1
    });
    let assignment = || {
        new!(Ticket {
            subject: "Access".into(),
            assigned: true,
            assignee: Some(agent.id),
            reporter: None
        })
    };
    app.scope(async {
        agent.duplicate().save().await?;
        assignment().save().await?;
        Test::Ok(())
    })
    .with(account.clone())
    .with(east.clone())
    .await??;
    app.scope(async {
        let Err(missing) = assignment().save().await else {
            panic!("borrowed a parent from East")
        };
        assert!(matches!(missing.reason, Error::Rejected(_)));
        let mut local = agent.duplicate().save().await?;
        let mut assigned = missing.proposal.save().await?;
        local.capacity = 0;
        // This group would need the final-state relationship check. A plain
        // grouped UPDATE must never get around the staffing limit.
        assert!(matches!(
            kor_data::save_together([&mut local, &mut assigned]).await,
            Err(Error::Incompatible)
        ));
        assert_eq!(Agent::require(local.id).await?.capacity, 1);
        assert!(matches!(local.save().await, Err(Error::Rejected(_))));
        let Err(full) = assignment().save().await else {
            panic!("ignored West's capacity")
        };
        assert!(matches!(full.reason, Error::Rejected(_)));
        let refusal = Agent::require(local.id).await?.delete().await.unwrap_err();
        assert!(
            matches!(refusal.reason, Error::Rejected(codes) if codes == ["missing_parent"]),
            "deleted a parent with a live assignment"
        );
        assigned.delete().await?;
        refusal.proposal.delete().await?;
        assert!(Agent::find(local.id).await?.is_none());
        let replacement = agent.duplicate().save().await?;
        assert!(matches!(local.save().await, Err(Error::Conflict)));
        assert_eq!(Agent::require(replacement.id).await?.capacity, 1);
        Test::Ok(())
    })
    .with(account.clone())
    .with(west)
    .await??;

    let explicit = App::builder()
        .with(team_kor_desk::module())
        .store_shared(agents.clone())
        .store_shared(tickets.clone())
        .build()?;
    assert_eq!(
        explicit.scope(agents.ensure_related(&tickets)).await??,
        SchemaChange::Unchanged
    );
    let total = explicit
        .scope(Ticket::records().count())
        .with(account)
        .with(east)
        .await??;
    assert_eq!(total, 1);
    Ok(())
}
