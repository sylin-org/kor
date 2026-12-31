#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Record, rules};
use kor_data_relational::{Database, Error as SqlError, SchemaChange};
use linqr::{guard::Permit, policy::Policy};
use p1_archive::{ArchiveRecord, Restore, archive};
use p1_branches::{Account, Directory, branches};
use p1_staffing::{Agent, Ticket, staffing};
use std::{num::NonZeroUsize, sync::Arc};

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

fn ticket(subject: &str, assignee: Option<Id<Agent>>) -> Ticket {
    new!(Ticket {
        subject: subject.into(),
        assigned: assignee.is_some(),
        assignee,
        reporter: None
    })
}

async fn contract(db: Database) -> Test {
    parent_only_writer(&db).await?;

    let db = db.keys_per_query(NonZeroUsize::MIN);
    let pair = || -> Result<_, Box<dyn std::error::Error>> {
        Ok(db
            .named_table::<Agent>("branch_bin_agents")?
            .related(db.named_table::<Ticket>("branch_bin_tickets")?, staffing()?)?)
    };
    let (agents, tickets) = pair()?.into_tables();
    let (agents, tickets) = (Arc::new(agents), Arc::new(tickets));
    let app = App::builder()
        .with(branches::<Agent>())
        .with(branches::<Ticket>())
        .with(archive::<Agent>())
        .with(archive::<Ticket>())
        .context(Account("Desk".into()))
        .store_shared(agents.clone())
        .store_shared(tickets.clone())
        .build()?;
    app.scope(agents.ensure_related(&tickets)).await??;

    let team = Directory::new([("Sam", "East"), ("Jo", "West")]);
    let west = app
        .scope(ticket("West", None).save())
        .with(team.membership("Jo", "West").unwrap())
        .await??;
    app.scope(async {
        let agent = new!(Agent {
            name: "Sam".into(),
            capacity: 1
        })
        .save()
        .await?;
        let filed = ticket("Filed", Some(agent.id))
            .save()
            .await?
            .archive()
            .await?;
        let private = ticket("Private", None).save().await?;
        let visible = ticket("Visible", Some(agent.id)).save().await?;

        // Separate statements must each enforce branch, retention and permit.
        let permit = Permit::from(Ticket::rule(|t| t.subject != "Private"));
        let keys = [visible.id, west.id, filed.id, private.id, visible.id];
        let batch = Ticket::find_many(keys).under(&permit).await?;
        let rows: Vec<_> = batch
            .iter()
            .map(|row| row.as_ref().map(|t| t.subject.as_str()))
            .collect();
        assert_eq!(rows, [Some("Visible"), None, None, None, Some("Visible")]);
        Test::Ok(())
    })
    .with(team.membership("Sam", "East").unwrap())
    .await??;

    // Until M0.3f shares the managed layout, administration must refuse
    // this store without replacing the installed writer contract.
    app.scope(async {
        let old = rules::<Ticket>()?;
        let next = Policy::<Ticket>::new().must("reserved", "Choose another subject", |t| {
            t.subject != "Reserved"
        })?;
        assert_eq!(agents.verify().await, Err(SqlError::Schema));
        assert_eq!(tickets.verify_with(&old).await, Err(SqlError::Schema));
        assert_eq!(pair()?.audit().await, Err(SqlError::Schema));
        assert_eq!(
            tickets.change_rules(&old, &next).await,
            Err(SqlError::Schema)
        );
        assert_eq!(
            agents.ensure_related(&tickets).await?,
            SchemaChange::Unchanged
        );
        Test::Ok(())
    })
    .await?
}

// The capacity editor has no Ticket store or Archive registration. It must
// still count the live assignments specified by the installed contract.
async fn parent_only_writer(db: &Database) -> Test {
    let pair = || -> Result<_, Box<dyn std::error::Error>> {
        Ok(db
            .named_table::<Agent>("capacity_editor")?
            .related(
                db.named_table::<Ticket>("retained_assignments")?,
                staffing()?,
            )?
            .into_tables())
    };
    let (agents, tickets) = pair()?;
    let (agents, tickets) = (Arc::new(agents), Arc::new(tickets));
    let desk = App::builder()
        .store_shared(agents.clone())
        .store_shared(tickets.clone())
        .with(archive::<Ticket>())
        .build()?;
    desk.scope(agents.ensure_related(&tickets)).await??;
    let editor = App::builder().store(pair()?.0).build()?;
    let mut agent = editor
        .scope(
            new!(Agent {
                name: "Pat".into(),
                capacity: 1
            })
            .save(),
        )
        .await??;
    let assignment = desk
        .scope(ticket("Assigned", Some(agent.id)).save())
        .await??;
    let filed = desk.scope(assignment.archive()).await??;

    agent.capacity = 0;
    editor.scope(agent.save()).await??;
    agent.capacity = 1;
    editor.scope(agent.save()).await??;
    desk.scope(filed.restore()).with(Restore).await??;
    agent.capacity = 0;
    assert!(
        matches!(editor.scope(agent.save()).await?, Err(Error::Rejected(codes)) if codes == ["over_limit"])
    );
    assert_eq!(editor.scope(Agent::require(agent.id)).await??.capacity, 1);
    Ok(())
}
