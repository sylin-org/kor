#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Record};
use kor_data_relational::{Audit, Database, Error as SqlError, SchemaChange};
use linqr::{Under, guard::Permit, policy::Policy};
use p1_archive::{ArchiveRecord, Restore, archive};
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

// The administrator has table handles and the application's declarations.
// It must see all branches even when called from one member's session.
async fn contract(db: Database) -> Test {
    let agents = || db.named_table::<Agent>("review_agents");
    let tickets = || db.named_table::<Ticket>("review_tickets");
    let pair = || -> Result<_, Box<dyn std::error::Error>> {
        Ok(agents()?.related(tickets()?, staffing()?)?)
    };
    let roster = pair()?;
    let mismatch = App::builder()
        .with(branches::<Ticket>())
        .store(agents()?)
        .store(tickets()?)
        .build()?;
    assert_eq!(
        mismatch.scope(roster.ensure()).await?,
        Err(SqlError::Incompatible)
    );
    assert_eq!(
        mismatch.scope(roster.audit()).await?,
        Err(SqlError::Incompatible)
    );
    assert_eq!(
        mismatch.scope(roster.adopt()).await?,
        Err(SqlError::Incompatible)
    );

    let host = || -> Result<_, Box<dyn std::error::Error>> {
        Ok(App::builder()
            .with(branches::<Agent>())
            .with(branches::<Ticket>())
            .with(archive::<Agent>())
            .with(archive::<Ticket>())
            .with(Policy::<Ticket>::new().must("title", "Name it", |t| t.subject != "Untitled")?))
    };
    let app = host()?.store(agents()?).store(tickets()?).build()?;
    app.scope(agents()?.ensure_managed()).await??;
    app.scope(tickets()?.ensure_managed()).await??;
    let desk = Account("Desk".into());
    let team = Directory::new([("Pat", "East"), ("Pat", "West")]);
    let east = team.membership("Pat", "East").unwrap();
    let west = team.membership("Pat", "West").unwrap();
    let agent = new!(Agent {
        name: "Pat".into(),
        capacity: 1
    });
    let assignment = || {
        new!(Ticket {
            subject: "Private".into(),
            assigned: true,
            assignee: Some(agent.id),
            reporter: None
        })
    };
    // Neither account nor branch is redundant. The parent ID collides in all three.
    for (account, member, name) in [
        (desk.clone(), east.clone(), "East"),
        (desk.clone(), west.clone(), "West"),
        (Account("Returns".into()), east.clone(), "Other"),
    ] {
        app.scope(async {
            let mut local = agent.duplicate();
            local.name = name.into();
            local.save().await?;
            assignment().save().await?;
            assignment().save().await?.archive().await?;
            let public = Permit::from(Ticket::rule(|t| t.subject != "Private"));
            assert_eq!(Ticket::records().under(&public).count().await?, 0);
            Test::Ok(())
        })
        .with(account)
        .with(member)
        .await??;
    }
    assert_eq!(
        app.scope(roster.audit()).await??,
        Audit::default(),
        "merged distinct business scopes"
    );

    let mut owner = app
        .scope(Agent::get(agent.id).require())
        .with(desk.clone())
        .with(east.clone())
        .await??;
    owner.capacity = 0;
    app.scope(owner.save())
        .with(desk.clone())
        .with(east.clone())
        .await??;
    assert_eq!(
        app.scope(roster.audit()).await??,
        Audit {
            missing_parents: 0,
            over_limit: 1
        }
    );
    assert_eq!(app.scope(roster.adopt()).await?, Err(SqlError::OverLimit));

    // Both original writers survive failed adoption. A retained parent cannot
    // satisfy a live reference, even if another branch has a matching ID.
    let retired = app
        .scope(owner.archive())
        .with(desk.clone())
        .with(east.clone())
        .await??;
    assert_eq!(
        app.scope(roster.audit()).await??,
        Audit {
            missing_parents: 1,
            over_limit: 0
        }
    );
    assert_eq!(
        app.scope(roster.adopt()).await?,
        Err(SqlError::MissingParent)
    );
    assert_eq!(
        app.scope(tickets()?.ensure_managed()).await??,
        SchemaChange::Unchanged
    );
    app.scope(async {
        let mut owner = retired.restore().await?;
        owner.capacity = 1;
        owner.save().await?;
        Test::Ok(())
    })
    .with(desk.clone())
    .with(east.clone())
    .with(Restore)
    .await??;

    assert_eq!(app.scope(roster.audit()).await??, Audit::default());
    app.scope(roster.adopt()).await??;
    assert_eq!(app.scope(roster.ensure()).await??, SchemaChange::Unchanged);
    let Err(old) = app
        .scope(assignment().save())
        .with(desk.clone())
        .with(east.clone())
        .await?
    else {
        panic!("an unlinked writer survived adoption")
    };
    assert!(matches!(old.reason, Error::Incompatible));

    let (p, c) = pair()?.into_tables();
    let current = host()?.store(p).store(c).build()?;
    let Err(denied) = current
        .scope(old.proposal.save())
        .with(desk.clone())
        .with(east.clone())
        .await?
    else {
        panic!("the adopted writer ignored a hidden assignment")
    };
    assert!(matches!(denied.reason, Error::Rejected(codes) if codes == ["over_limit"]));
    assert_eq!(current.scope(roster.audit()).await??, Audit::default());
    // A direct SQL change outside the managed writer invalidates only West.
    // Count that branch exactly once, including from an East member's session.
    assert_eq!(
        db.run(|s| s.execute(
            "UPDATE review_agents SET capacity = 0 WHERE name = 'West'",
            &[]
        ))
        .await?,
        1
    );
    assert_eq!(
        current
            .scope(roster.audit())
            .with(desk)
            .with(east)
            .await??,
        Audit {
            missing_parents: 0,
            over_limit: 1
        }
    );
    Ok(())
}
