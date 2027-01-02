#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Record};
use kor_data_relational::{Database, Error as RelationalError, SchemaChange};
use linqr::policy::Policy;
use p1_records::{Account, account, accounts};
use p1_staffing::{Agent, AgentId, Ticket, staffing};

type Test = Result<(), Box<dyn std::error::Error>>;

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    let open = || p1_relational::sqlite(dir.path());
    block_on(contract(open(), open()))?;
    dir.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(contract(
        p1_relational::postgres(),
        p1_relational::postgres(),
    ))
}

fn agent(id: AgentId, capacity: u64) -> Agent {
    Agent {
        id,
        name: "Sam".into(),
        capacity,
    }
}

fn ticket(owner: AgentId, assigned: bool) -> Ticket {
    new!(Ticket {
        subject: "Return".into(),
        assigned,
        assignee: Some(owner),
        reporter: None
    })
}

async fn contract(db: Database, independent: Database) -> Test {
    let agents = || db.named_table::<Agent>("legacy_agents");
    let tickets = || db.named_table::<Ticket>("legacy_tickets");
    // A matching location alone cannot establish a shared transaction.
    assert!(matches!(
        agents()?.related(
            independent.named_table::<Ticket>("legacy_tickets")?,
            staffing()?
        ),
        Err(RelationalError::Incompatible)
    ));
    let roster = agents()?.related(
        db.clone().named_table::<Ticket>("legacy_tickets")?,
        staffing()?,
    )?;
    let parents = accounts::<Agent>().store(agents()?).build()?;
    let children = accounts::<Ticket>().store(tickets()?).build()?;
    let admin = accounts::<Agent>()
        .with(account::<Ticket>())
        .store(agents()?)
        .store(tickets()?)
        .build()?;
    admin.scope(agents()?.ensure()).await??;
    admin.scope(tickets()?.ensure()).await??;
    let unchanged = || async {
        // Each bare ensure compares the original writer requirements byte for byte.
        assert_eq!(
            admin.scope(agents()?.ensure()).await??,
            SchemaChange::Unchanged
        );
        assert_eq!(
            admin.scope(tickets()?.ensure()).await??,
            SchemaChange::Unchanged
        );
        Test::Ok(())
    };

    let full = AgentId::fresh();
    let missing = AgentId::fresh();
    let customers = [Account("north"), Account("west")];
    parents.scope(agent(missing, 10).save()).await??;
    for account in customers {
        parents.scope(agent(full, 1).save()).with(account).await??;
        children
            .scope(async {
                for _ in 0..3 {
                    ticket(full, true).save().await?;
                }
                // Resolved tickets retain their references. An agent in the
                // default account cannot satisfy either account's references.
                ticket(missing, false).save().await?;
                ticket(missing, false).save().await?;
                Test::Ok(())
            })
            .with(account)
            .await??;
    }

    let audit = admin.scope(roster.audit()).await??;
    assert_eq!((audit.missing_parents, audit.over_limit), (2, 2));
    assert!(matches!(
        admin.scope(roster.adopt()).await?,
        Err(RelationalError::MissingParent)
    ));
    unchanged().await?;
    for account in customers {
        parents
            .scope(agent(missing, 0).save())
            .with(account)
            .await??;
        children
            .scope(ticket(missing, false).save())
            .with(account)
            .await??;
    }

    let audit = admin.scope(roster.audit()).await??;
    assert_eq!((audit.missing_parents, audit.over_limit), (0, 2));
    assert!(matches!(
        admin.scope(roster.adopt()).await?,
        Err(RelationalError::OverLimit)
    ));
    unchanged().await?;
    for account in customers {
        parents
            .scope(agent(full, 3).upsert())
            .with(account)
            .await??;
        children
            .scope(ticket(full, false).save())
            .with(account)
            .await??;
    }

    let audit = admin.scope(roster.audit()).await??;
    assert_eq!((audit.missing_parents, audit.over_limit), (0, 0));
    // An ordinary startup cannot silently upgrade even a clean pair.
    assert!(matches!(
        admin.scope(roster.ensure()).await?,
        Err(RelationalError::Incompatible)
    ));
    unchanged().await?;
    admin.scope(roster.adopt()).await??;

    // These writes would both be valid under the new rule. Only the old
    // writer contract prevents them from committing.
    let parent = parents
        .scope(agent(full, 4).upsert())
        .with(customers[0])
        .await?
        .err()
        .unwrap();
    assert!(matches!(parent.reason, Error::Incompatible));
    let child = children
        .scope(ticket(full, false).save())
        .with(customers[0])
        .await?
        .err()
        .unwrap();
    assert!(matches!(child.reason, Error::Incompatible));

    admin
        .scope(agents()?.related(tickets()?, staffing()?)?.ensure())
        .await??;
    let (agents, tickets) = roster.into_tables();
    let app = accounts::<Agent>()
        .with(account::<Ticket>())
        .store(agents)
        .store(tickets)
        .build()?;
    app.scope(async {
        let mut owner = Agent::get(full).require().await?;
        assert_eq!(owner.capacity, 3);
        let refused = ticket(full, true).save().await.err().unwrap();
        assert!(matches!(refused.reason, Error::Rejected(_)));
        owner.capacity = 4;
        owner.save().await?;
        refused.proposal.save().await?;
        Test::Ok(())
    })
    .with(customers[0])
    .await??;
    mismatched_requirements(&db).await?;
    local_rules(&db).await
}

async fn mismatched_requirements(db: &Database) -> Test {
    let agents = || db.named_table::<Agent>("regional_agents");
    let tickets = || db.named_table::<Ticket>("regional_tickets");
    let by_subject = |subject: &str| {
        Agent::limit(
            Ticket::rule(|t| t.subject == subject),
            |t| t.assignee,
            |a| a.capacity,
        )
    };
    agents()?
        .related(tickets()?, by_subject("Returns")?)?
        .ensure()
        .await?;
    // Identical predicate shape, different captured value.
    let different = agents()?.related(tickets()?, by_subject("Repairs")?)?;
    assert!(matches!(
        different.ensure().await,
        Err(RelationalError::Incompatible)
    ));

    let reporter = Agent::limit(
        Ticket::rule(|t| t.subject == "Returns"),
        |t| t.reporter,
        |a| a.capacity,
    )?;
    assert!(matches!(
        agents()?.related(tickets()?, reporter)?.ensure().await,
        Err(RelationalError::Incompatible)
    ));

    let elsewhere = db.named_table::<Agent>("remote_agents")?;
    let remote = || db.named_table::<Ticket>("remote_tickets");
    elsewhere
        .related(remote()?, by_subject("Returns")?)?
        .ensure()
        .await?;
    let crossed = agents()?.related(remote()?, by_subject("Returns")?)?;
    assert!(matches!(
        crossed.ensure().await,
        Err(RelationalError::Incompatible)
    ));
    Ok(())
}

async fn local_rules(db: &Database) -> Test {
    // A local rule on the second table must also leave the first one alone.
    let legacy = || db.named_table::<Agent>("local_agents");
    let guarded = || db.named_table::<Ticket>("local_tickets");
    let policy = Policy::<Ticket>::new().must("reserved", "Choose another subject.", |t| {
        t.subject != "Reserved"
    })?;
    legacy()?.ensure().await?;
    guarded()?.ensure_with(&policy).await?;
    let pair = legacy()?.related(guarded()?, staffing()?)?;
    assert!(matches!(
        pair.adopt().await,
        Err(RelationalError::Incompatible)
    ));
    assert_eq!(legacy()?.ensure().await?, SchemaChange::Unchanged);
    assert_eq!(
        guarded()?.ensure_with(&policy).await?,
        SchemaChange::Unchanged
    );

    let original = Policy::<Agent>::new();
    pair.adopt_with(&original, &policy).await?;
    let (agents, tickets) = pair.into_tables();
    let incomplete = App::builder().store(agents).store(tickets).build()?;
    let id = AgentId::fresh();
    incomplete.scope(agent(id, 1).save()).await??;
    let refused = incomplete
        .scope(ticket(id, true).save())
        .await?
        .err()
        .unwrap();
    assert!(matches!(refused.reason, Error::Incompatible));

    // Change just the parent policy. Both ends still enforce the shared limit.
    let (agents, tickets) = legacy()?.related(guarded()?, staffing()?)?.into_tables();
    let ceiling =
        Policy::<Agent>::new().must("ceiling", "At most five slots.", |a| a.capacity <= 5)?;
    agents.change_rules(&original, &ceiling).await?;
    let stale = incomplete
        .scope(agent(id, 2).upsert())
        .await?
        .err()
        .unwrap();
    assert!(matches!(stale.reason, Error::Incompatible));
    let current = App::builder()
        .store(agents)
        .store(tickets)
        .with(ceiling)
        .with(policy)
        .build()?;
    current
        .scope(async {
            let mut reserved = ticket(id, true);
            reserved.subject = "Reserved".into();
            let rejected = reserved.save().await.err().unwrap();
            assert!(matches!(rejected.reason, Error::Rejected(codes) if codes == ["reserved"]));
            refused.proposal.save().await?;
            let mut owner = Agent::get(id).require().await?;
            for (capacity, code) in [(6, "ceiling"), (0, "over_limit")] {
                owner.capacity = capacity;
                let refused = owner.save().await.err().unwrap();
                assert!(matches!(refused.reason, Error::Rejected(codes) if codes == [code]));
                assert_eq!(refused.proposal.capacity, capacity);
            }
            let extra = ticket(id, true).save().await.err().unwrap();
            assert!(matches!(extra.reason, Error::Rejected(codes) if codes == ["over_limit"]));
            assert_eq!(Agent::get(id).require().await?.capacity, 1);
            Test::Ok(())
        })
        .await??;
    Ok(())
}
