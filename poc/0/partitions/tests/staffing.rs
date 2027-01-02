#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Record, transaction};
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
    // Use identical keys on both sides of the branch boundary.
    let ticket = assignment();
    let id = ticket.id;
    app.scope(async {
        agent.save().await?;
        ticket.save().await?;
        Test::Ok(())
    })
    .with(account.clone())
    .with(east.clone())
    .await??;
    app.scope(async {
        let Err(missing) = ticket.save().await else {
            panic!("borrowed a parent from East")
        };
        assert!(matches!(missing.reason, Error::Rejected(_)));
        let mut local = agent.save().await?;
        let mut assigned = missing.proposal.save().await?;
        local.capacity = 0;
        assigned.subject = "Resolved".into();
        // Renaming the ticket releases no slot. Only the capacity changed.
        let refused = transaction(async {
            local.save().await?;
            assigned.save().await?;
            Ok(())
        })
        .await;
        assert!(
            matches!(refused,
                Err(Error::Rejected(codes)) if codes == ["over_limit"]),
            "transaction exceeded West's capacity"
        );
        assert_eq!(local.capacity, 0);
        assert_eq!(assigned.subject, "Resolved");
        assert_eq!(Agent::get(local.id).require().await?.capacity, 1);
        assert_eq!(Ticket::get(id).require().await?.subject, "Access");
        assert!(matches!(local.save().await, Err(e) if matches!(e.reason, Error::Rejected(_))));
        let Err(full) = assignment().save().await else {
            panic!("ignored West's capacity")
        };
        assert!(matches!(full.reason, Error::Rejected(_)));
        let refusal = Agent::get(local.id)
            .require()
            .await?
            .delete()
            .await
            .unwrap_err();
        assert!(
            matches!(refusal.reason, Error::Rejected(codes) if codes == ["missing_parent"]),
            "deleted a parent with a live assignment"
        );

        // Retry the same proposals. Neither intermediate state
        // (removing the slot first or reassigning first) is valid alone.
        assigned.assigned = false;
        transaction(async {
            local.save().await?;
            assigned.save().await?;
            Ok(())
        })
        .await
        .expect("checked capacity before releasing the assignment");
        assert_eq!(Agent::get(local.id).require().await?.capacity, 0);
        assert!(!Ticket::get(id).require().await?.assigned);
        assigned.assigned = true;
        local.capacity = 1;
        transaction(async {
            assigned.save().await?;
            local.save().await?;
            Ok(())
        })
        .await
        .expect("checked assignment before adding the slot");
        assert!(Ticket::get(id).require().await?.assigned);
        assert_eq!(Agent::get(local.id).require().await?.capacity, 1);

        assigned.assigned = false;
        local.capacity = 0;
        transaction(async {
            assigned.save().await?;
            local.save().await?;
            Ok(())
        })
        .await?;
        let resolved = Ticket::get(id).require().await?;
        assert_eq!(resolved.subject, "Resolved");
        assert!(!resolved.assigned);
        assert_eq!(resolved.assignee, Some(local.id));
        assert_eq!(Agent::get(local.id).require().await?.capacity, 0);
        let refusal = Agent::get(local.id)
            .require()
            .await?
            .delete()
            .await
            .unwrap_err();
        assert!(
            matches!(refusal.reason, Error::Rejected(codes) if codes == ["missing_parent"]),
            "an inactive assignment still references its owner"
        );
        assigned.delete().await?;
        refusal.proposal.delete().await?;
        assert!(Agent::get(local.id).await?.is_none());
        let replacement = agent.save().await?;
        assert_eq!(Agent::get(replacement.id).require().await?.capacity, 1);
        // Ordinary saves target the current record, even after key reuse.
        local.save().await?;
        assert_eq!(Agent::get(replacement.id).require().await?.capacity, 0);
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
    explicit
        .scope(async {
            let original = Ticket::get(id).require().await?;
            assert!(original.assigned);
            assert_eq!(original.subject, "Access");
            assert_eq!(Agent::get(agent.id).require().await?.capacity, 1);
            assert_eq!(Ticket::records().count().await?, 1);
            Test::Ok(())
        })
        .with(account)
        .with(east)
        .await??;
    Ok(())
}
