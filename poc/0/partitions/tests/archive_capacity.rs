#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Record, transaction};
use kor_data_relational::Database;
use linqr::{Under, guard::Permit};
use p1_archive::{Archive, ArchiveRecord, InspectArchive, Restore, archive};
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
    independent_hosts(&db).await?;
    let (agents, tickets) = db
        .named_table::<Agent>("archive_agents")?
        .related(db.named_table::<Ticket>("archive_tickets")?, staffing()?)?
        .into_tables();
    let (agents, tickets) = (Arc::new(agents), Arc::new(tickets));
    let app = App::builder()
        .with(branches::<Agent>())
        .with(branches::<Ticket>())
        .with(archive::<Agent>())
        .with(archive::<Ticket>())
        .store_shared(agents.clone())
        .store_shared(tickets.clone())
        .build()?;
    app.scope(agents.ensure_related(&tickets)).await??;

    let directory = Directory::new([("Sam", "East")]);
    app.scope(async {
        let agent = new!(Agent {
            name: "Sam".into(),
            capacity: 1
        })
        .save()
        .await?;
        let owner = agent.id;
        let assignment = |subject: &str| {
            new!(Ticket {
                subject: subject.into(),
                assigned: true,
                assignee: Some(owner),
                reporter: None
            })
        };
        let public = Permit::from(Ticket::rule(|t| t.subject == "Public"));
        let hidden = assignment("Private").save().await?;
        let id = hidden.id;
        assert_eq!(Ticket::records().under(&public).count().await?, 0);
        let Err(full) = assignment("Public").save().await else {
            panic!("a hidden assignment still occupies the only slot")
        };
        assert!(matches!(full.reason, Error::Rejected(codes) if codes == ["over_limit"]));

        let archived = hidden.archive().await?;
        assert!(Ticket::archived().find(id).await?.is_some());
        let visible = full.proposal.save().await?;
        assert_eq!(
            Ticket::including_archived().under(&public).count().await?,
            1
        );
        assert_eq!(Ticket::archived().under(&public).count().await?, 0);

        // The assignee is unchanged, but restoring an assignment takes a slot.
        let Err(full) = archived.restore().await else {
            panic!("restored an assignment beyond capacity")
        };
        assert!(matches!(full.reason, Error::Rejected(codes) if codes == ["over_limit"]));
        assert!(Ticket::get(id).await?.is_none());
        let Err(parent) = agent.archive().await else {
            panic!("archived the owner of a live assignment")
        };
        assert!(matches!(parent.reason, Error::Rejected(codes) if codes == ["missing_parent"]));

        visible.archive().await?;
        let archived_owner = Agent::get(owner).require().await?.archive().await?;
        let hidden = Ticket::archived().find(id).await?.unwrap();
        let Err(orphan) = hidden.restore().await else {
            panic!("restored an assignment to an archived owner")
        };
        assert!(matches!(orphan.reason, Error::Rejected(codes) if codes == ["missing_parent"]));

        archived_owner.restore().await?;
        let restored = Ticket::archived()
            .find(id)
            .await?
            .unwrap()
            .restore()
            .await?;
        assert!(Ticket::archived().find(id).await?.is_none());
        assert_eq!(restored.assignee, Some(owner));
        assert_eq!(Ticket::records().count().await?, 1);
        assert_eq!(Ticket::records().under(&public).count().await?, 0);
        assert_eq!(Ticket::archived().under(&public).count().await?, 1);
        assert_eq!(
            Ticket::including_archived().under(&public).count().await?,
            1
        );
        Test::Ok(())
    })
    .with(Account("Desk".into()))
    .with(directory.membership("Sam", "East").unwrap())
    .with(InspectArchive)
    .with(Restore)
    .await??;
    Ok(())
}

// Only Agent has a recycle bin. The Ticket process manages no agents and
// learns the other endpoint's membership rule from its own writer contract.
async fn independent_hosts(db: &Database) -> Test {
    let pair = || -> Result<_, Box<dyn std::error::Error>> {
        Ok(db
            .named_table::<Agent>("independent_agents")?
            .related(
                db.named_table::<Ticket>("independent_tickets")?,
                staffing()?,
            )?
            .into_tables())
    };
    let (agents, tickets) = pair()?;
    let (agents, tickets) = (Arc::new(agents), Arc::new(tickets));
    let admin = App::builder()
        .store_shared(agents.clone())
        .store_shared(tickets.clone())
        .with(archive::<Agent>())
        .build()?;
    admin.scope(agents.ensure_related(&tickets)).await??;
    let agent = new!(Agent {
        name: "Pat".into(),
        capacity: 1
    });
    let owner = admin.scope(agent.save()).await??;
    let owner = admin.scope(owner.archive()).await??;
    let writer = App::builder().store(pair()?.1).build()?;
    let proposal = new!(Ticket {
        subject: "Needs a live owner".into(),
        assigned: true,
        assignee: Some(owner.id),
        reporter: None
    });
    let Err(denied) = writer.scope(proposal.save()).await? else {
        panic!("separate writer accepted an archived parent")
    };
    assert!(matches!(denied.reason, Error::Rejected(codes) if codes == ["missing_parent"]));
    // This host has no Agent binding. The Ticket writer must
    // still learn the parent's retention rule from its installed contract.
    let draft = || {
        new!(Ticket {
            subject: "Pending".into(),
            assigned: false,
            assignee: None,
            reporter: None
        })
    };
    let mut edit = writer.scope(draft().save()).await??;
    let mut other = writer.scope(draft().save()).await??;
    other.subject = "Reviewed".into();
    edit.assignee = Some(owner.id);
    let refused = writer
        .scope(transaction(async {
            other.save().await?;
            edit.save().await?;
            Ok(())
        }))
        .await?;
    assert!(
        matches!(refused,
            Err(Error::Rejected(codes)) if codes == ["missing_parent"]),
        "transaction accepted an archived parent"
    );
    assert_eq!(
        writer
            .scope(Ticket::get(other.id).require())
            .await??
            .subject,
        "Pending"
    );
    assert_eq!(
        writer
            .scope(Ticket::get(edit.id).require())
            .await??
            .assignee,
        None
    );
    admin.scope(owner.restore()).with(Restore).await??;
    writer
        .scope(transaction(async {
            other.save().await?;
            edit.save().await?;
            Ok(())
        }))
        .await??;
    assert_eq!(
        writer
            .scope(Ticket::get(other.id).require())
            .await??
            .subject,
        "Reviewed"
    );
    assert_eq!(
        writer
            .scope(Ticket::get(edit.id).require())
            .await??
            .assignee,
        edit.assignee
    );
    // The inactive reference above leaves the only slot available.
    writer.scope(denied.proposal.save()).await??;
    Ok(())
}
