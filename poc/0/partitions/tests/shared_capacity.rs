#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Record, Refused, transaction};
use kor_data_relational::{Audit, Database, Error as SqlError, SchemaChange};
use p1_archive::{Archive, ArchiveRecord, InspectArchive, Restore, archive};
use p1_branches::{Account, Directory, branches};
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

// Separate desks share one agent. The allowance covers every live assignment
// in this store, even when the caller can only see one desk's queue.
async fn contract(db: Database) -> Test {
    let agents = || db.named_table::<Agent>("shared_agents");
    let tickets = || db.named_table::<Ticket>("shared_capacity_tickets");
    let pair = || -> Result<_, Box<dyn std::error::Error>> {
        Ok(agents()?.related(tickets()?, staffing()?.shared_parent())?)
    };
    let host = || {
        App::builder()
            .with(branches::<Ticket>())
            .with(archive::<Ticket>())
    };
    let roster = pair()?;
    let scoped = host()
        .with(branches::<Agent>())
        .store(agents()?)
        .store(tickets()?)
        .build()?;
    assert_eq!(
        scoped.scope(roster.ensure()).await?,
        Err(SqlError::Incompatible),
        "sharing erased the agent's own scope"
    );

    let before = host().store(agents()?).store(tickets()?).build()?;
    before.scope(agents()?.ensure_managed()).await??;
    before.scope(tickets()?.ensure_managed()).await??;
    let directory = Directory::new([("Sam", "East"), ("Sam", "West")]);
    let east = directory.membership("Sam", "East").unwrap();
    let west = directory.membership("Sam", "West").unwrap();
    let desk = Account("Desk".into());
    let returns = Account("Returns".into());
    let agent = new!(Agent {
        name: "Sam".into(),
        capacity: 2
    });
    let owner = agent.id;
    before.scope(agent.save()).await??;
    let assignment = || {
        new!(Ticket {
            subject: "Access".into(),
            assigned: true,
            assignee: Some(owner),
            reporter: None
        })
    };
    let ticket = assignment();
    let id = ticket.id;
    for (account, member, subject) in [
        (desk.clone(), east.clone(), "Desk East"),
        (desk.clone(), west.clone(), "Desk West"),
        (returns.clone(), east.clone(), "Returns East"),
    ] {
        let mut local = ticket.duplicate();
        local.subject = subject.into();
        before
            .scope(local.save())
            .with(account)
            .with(member)
            .await??;
    }
    // Every queue is below the limit in isolation. Together they use three slots.
    assert_eq!(
        before
            .scope(roster.audit())
            .with(desk.clone())
            .with(east.clone())
            .await??,
        Audit {
            missing_parents: 0,
            over_limit: 1
        },
        "audit split the shared allowance by child scope"
    );
    assert_eq!(
        before.scope(roster.adopt()).await?,
        Err(SqlError::OverLimit),
        "adopted an overbooked shared agent"
    );
    before
        .scope(async {
            Ticket::get(id).require().await?.archive().await?;
            Test::Ok(())
        })
        .with(desk.clone())
        .with(east.clone())
        .await??;
    assert_eq!(before.scope(roster.audit()).await??, Audit::default());
    before.scope(roster.adopt()).await??;
    assert_eq!(
        before.scope(roster.ensure()).await??,
        SchemaChange::Unchanged
    );

    // An old, same-scope writer would check the wrong population. Neither
    // endpoint may write through it, even for a change that needs no count.
    let (p, c) = agents()?.related(tickets()?, staffing()?)?.into_tables();
    let old = host().store(p).store(c).build()?;
    let mut stale = old.scope(Agent::get(owner).require()).await??;
    stale.name = "Wrong".into();
    assert!(
        matches!(old.scope(stale.save()).await?, Err(e) if matches!(e.reason, Error::Incompatible)),
        "unshared agent writer survived adoption"
    );
    old.scope(async {
        let mut stale = Ticket::get(id).require().await?;
        stale.subject = "Wrong".into();
        assert!(
            matches!(stale.save().await, Err(e) if matches!(e.reason, Error::Incompatible)),
            "unshared ticket writer survived adoption"
        );
        Test::Ok(())
    })
    .with(desk.clone())
    .with(west.clone())
    .await??;

    let (p, c) = pair()?.into_tables();
    let app = host().store(p).store(c).build()?;
    let mut sam = app.scope(Agent::get(owner).require()).await??;
    sam.capacity = 1;
    assert!(
        matches!(app.scope(sam.save()).await?,
            Err(Refused { reason: Error::Rejected(codes), .. }) if codes == ["over_limit"]),
        "shared parent ignored scoped assignments"
    );
    app.scope(async {
        assert!(Ticket::get(id).await?.is_none());
        let Err(full) = assignment().save().await else {
            panic!("assignment ignored other desks")
        };
        assert!(
            matches!(full.reason, Error::Rejected(codes) if codes == ["over_limit"]),
            "used a branch-local count for a shared parent"
        );
        let filed = Ticket::archived().find(id).await?.unwrap();
        assert_eq!(filed.subject, "Desk East");
        let Err(denied) = filed.restore().await else {
            panic!("restore ignored other desks")
        };
        assert!(matches!(denied.reason, Error::Rejected(codes) if codes == ["over_limit"]));
        let refused = Agent::get(owner)
            .require()
            .await?
            .delete()
            .await
            .unwrap_err();
        assert!(
            matches!(refused.reason, Error::Rejected(codes) if codes == ["missing_parent"]),
            "deleted a shared parent with live references outside this branch"
        );
        Test::Ok(())
    })
    .with(desk.clone())
    .with(east.clone())
    .with(InspectArchive)
    .with(Restore)
    .await??;

    app.scope(async {
        let mut sam = Agent::get(owner).require().await?;
        let mut request = Ticket::get(id).require().await?;
        assert_eq!(request.subject, "Returns East");
        sam.capacity = 0;
        request.assigned = false;
        let refused = transaction(async {
            request.save().await?;
            sam.save().await?;
            Ok(())
        })
        .await;
        assert!(
            matches!(refused,
                Err(Error::Rejected(codes)) if codes == ["over_limit"]),
            "transaction forgot the assignment at another desk"
        );
        assert!(Ticket::get(id).require().await?.assigned);
        assert_eq!(Agent::get(owner).require().await?.capacity, 2);
        sam.capacity = 1;
        transaction(async {
            sam.save().await?;
            request.save().await?;
            Ok(())
        })
        .await?;
        assert!(!Ticket::get(id).require().await?.assigned);
        Test::Ok(())
    })
    .with(returns)
    .with(east)
    .await??;
    let remaining = app
        .scope(Ticket::get(id).require())
        .with(desk)
        .with(west)
        .await??;
    assert_eq!(remaining.subject, "Desk West");
    assert!(remaining.assigned);
    assert_eq!(app.scope(Agent::get(owner).require()).await??.capacity, 1);
    assert_eq!(app.scope(roster.audit()).await??, Audit::default());
    Ok(())
}
