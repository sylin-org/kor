#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Record, Refused, rules, transaction};
use kor_data_relational::{Audit, Database, Error as SqlError, SchemaChange};
use linqr::{Under, guard::Permit, policy::Policy};
use p1_archive::{Archive, ArchiveRecord, InspectArchive, Restore, archive};
use p1_branches::{Account, Directory, branches};
use p1_staffing::{Agent, Ticket, staffing};
use std::{num::NonZeroUsize, sync::Arc};

mod observe;

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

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
    transaction_contract(&db).await?;
    for (name, scoped, retained) in [
        ("ordinary", false, false),
        ("branches", true, false),
        ("bin", false, true),
        ("branch_bin", true, true),
    ] {
        exercise(&db, name, scoped, retained).await?;
    }
    Ok(())
}

async fn exercise(db: &Database, name: &str, scoped: bool, retained: bool) -> Test {
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    let sessions = Arc::new(AtomicUsize::new(0));
    let count = sessions.clone();
    let db = db.clone().wrap_sessions(move |real| {
        count.fetch_add(1, SeqCst);
        observe::Observed(real)
    });
    let pair = || -> Result<_, Box<dyn std::error::Error>> {
        Ok(db.named_table::<Agent>(format!("{name}_agents"))?.related(
            db.named_table::<Ticket>(format!("{name}_tickets"))?,
            staffing()?,
        )?)
    };
    let (agents, tickets) = pair()?.into_tables();
    let (agents, tickets) = (Arc::new(agents), Arc::new(tickets));
    let desk = || {
        let mut app = App::builder()
            .store_shared(agents.clone())
            .store_shared(tickets.clone());
        if scoped {
            app = app.with(branches::<Agent>()).with(branches::<Ticket>());
        }
        if retained {
            app = app.with(archive::<Agent>()).with(archive::<Ticket>());
        }
        app
    };
    let app = desk().build()?;
    let team = Directory::new([("Sam", "East"), ("Jo", "West")]);
    let east = team.membership("Sam", "East").unwrap();
    let account = Account("Desk".into());
    let old = app.run(rules::<Ticket>)??;
    let next = Policy::<Ticket>::new().must("reserved", "Choose another subject", |t| {
        t.subject != "Reserved"
    })?;

    // No account, branch membership or bin inspection grant during administration.
    app.scope(async {
        if scoped {
            assert!(matches!(
                Ticket::records().count().await,
                Err(Error::Scope(_))
            ));
        }
        assert_eq!(tickets.verify().await, Err(SqlError::Schema));
        assert_eq!(
            agents.ensure_related(&tickets).await?,
            SchemaChange::Created
        );
        let before = sessions.load(SeqCst);
        agents.verify().await?;
        assert_eq!(sessions.load(SeqCst) - before, 1);
        agents.verify_with(rules::<Agent>()?.as_ref()).await?;
        assert_eq!(sessions.load(SeqCst) - before, 2);
        tickets.verify_with(&old).await?;
        assert_eq!(
            tickets.verify_with(&next).await,
            Err(SqlError::Incompatible)
        );
        Test::Ok(())
    })
    .await??;

    let west = ticket("A west", None);
    let west_id = west.id;
    if scoped {
        app.scope(west.save())
            .with(account.clone())
            .with(team.membership("Jo", "West").unwrap())
            .await??;
    }
    let (mut edit, pending) = app
        .scope(serve(west_id, retained))
        .with(account.clone())
        .with(east.clone())
        .await??;

    app.scope(async {
        assert_eq!(pair()?.audit().await?, Audit::default());
        tickets.change_rules(&old, &next).await?;
        assert_eq!(
            tickets.change_rules(&old, &next).await,
            Err(SqlError::Incompatible)
        );
        assert_eq!(tickets.verify_with(&old).await, Err(SqlError::Incompatible));
        tickets.verify_with(&next).await?;
        Test::Ok(())
    })
    .await??;

    let filed_id = pending.as_ref().map(|filed| filed.id);
    // The old host must fail even for an edit that satisfies the new rule.
    app.scope(async {
        edit.subject = "Allowed".into();
        assert!(matches!(edit.save().await, Err(e) if matches!(e.reason, Error::Incompatible)));
        if let Some(filed) = pending {
            assert!(
                matches!(filed.restore().await, Err(e) if matches!(e.reason, Error::Incompatible))
            );
        }
        Test::Ok(())
    })
    .with(account.clone())
    .with(east.clone())
    .with(Restore)
    .await??;

    let revised = desk().with(next).build()?;
    assert_eq!(
        revised.scope(agents.ensure_related(&tickets)).await??,
        SchemaChange::Unchanged
    );
    revised
        .scope(async {
            let mut current = Ticket::get(edit.id).require().await?;
            assert_eq!(current.subject, "Edited");
            current.subject = "Reserved".into();
            assert!(matches!(
                current.save().await,
                Err(Refused { reason: Error::Rejected(codes), .. }) if codes == ["reserved"]
            ));
            if let Some(id) = filed_id {
                let archived = Ticket::archived().find(id).await?.unwrap();
                archived.restore().await?;
                assert!(Ticket::archived().find(id).await?.is_none());
                assert_eq!(Ticket::get(id).require().await?.subject, "B filed");
            }
            Test::Ok(())
        })
        .with(account)
        .with(east)
        .with(InspectArchive)
        .with(Restore)
        .await??;
    assert_eq!(revised.scope(pair()?.audit()).await??, Audit::default());
    Ok(())
}

async fn serve(west_id: Id<Ticket>, retained: bool) -> Test<(Ticket, Option<Ticket>)> {
    let mut agent = new!(Agent {
        name: "Sam".into(),
        capacity: 2
    })
    .save()
    .await?;
    let filed = ticket("B filed", Some(agent.id));
    let filed_id = filed.id;
    let pending = if retained {
        Some(filed.save().await?.archive().await?)
    } else {
        None
    };
    let private = ticket("C private", Some(agent.id)).save().await?;
    let visible = ticket("D visible", Some(agent.id)).save().await?;
    let last = ticket("E last", None).save().await?;

    // A, B and C must each disappear before pagination. One key per
    // statement makes the batch exercise every restriction repeatedly.
    let permit = Permit::from(Ticket::rule(|t| t.subject != "C private"));
    let live = || Ticket::records().under(&permit);
    assert_eq!(live().count().await?, 2, "count lost a required predicate");
    assert!(live().find(private.id).await?.is_none());
    assert!(live().find(filed_id).await?.is_none());
    assert!(live().find(west_id).await?.is_none());
    let mut edit = live().find(visible.id).await?.unwrap();
    assert_eq!(edit.subject, "D visible");
    assert_eq!(
        live()
            .order_by(|t| t.subject)
            .select(|t| t.subject)
            .all()
            .await?,
        ["D visible", "E last"]
    );
    assert_eq!(
        live()
            .order_by(|t| t.subject)
            .skip(1)
            .take(1)
            .select(|t| t.subject)
            .all()
            .await?,
        ["E last"]
    );
    let keys = [
        visible.id, west_id, filed_id, private.id, last.id, visible.id,
    ];
    let batch = Ticket::get(keys).mapped().under(&permit).await?;
    let rows: Vec<_> = batch
        .entries()
        .iter()
        .map(|row| row.value.as_ref().map(|t| t.subject.as_str()))
        .collect();
    assert_eq!(rows, [Some("D visible"), None, None, None, Some("E last")]);

    // The hidden assignment still counts. No partial edit may escape a
    // transaction that needs a final-state relationship check.
    agent.capacity = 1;
    assert!(matches!(
        agent.save().await,
        Err(Refused { reason: Error::Rejected(codes), .. }) if codes == ["over_limit"]
    ));
    edit.subject = "Edited".into();
    edit.assigned = false;
    agent.capacity = 0;
    let refused = transaction(async {
        agent.save().await?;
        edit.save().await?;
        Ok(())
    })
    .await;
    assert!(
        matches!(refused,
            Err(Error::Rejected(codes)) if codes == ["over_limit"]),
        "a transaction ignored the private assignment"
    );
    assert_eq!(Agent::get(agent.id).require().await?.capacity, 2);
    assert_eq!(Ticket::get(edit.id).require().await?.subject, "D visible");
    agent.capacity = 1;
    transaction(async {
        agent.save().await?;
        edit.save().await?;
        Ok(())
    })
    .await?;
    assert_eq!(Agent::get(agent.id).require().await?.capacity, 1);
    // Leave space for restoring the archived ticket after the rule change.
    agent.capacity = 2;
    agent.save().await?;
    Ok((edit, pending))
}

// These two models have no relationship. The second writer's contract
// changes after verification and the first update must roll back with it.
async fn transaction_contract(db: &Database) -> Test {
    let agents = Arc::new(db.named_table::<Agent>("group_people")?);
    let tickets = Arc::new(db.named_table::<Ticket>("group_requests")?);
    let app = App::builder()
        .with(branches::<Agent>())
        .with(branches::<Ticket>())
        .with(archive::<Ticket>())
        .store_shared(agents.clone())
        .store_shared(tickets.clone())
        .build()?;
    app.scope(agents.ensure_managed()).await??;
    app.scope(tickets.ensure_managed()).await??;
    let account = Account("Desk".into());
    let east = Directory::new([("Sam", "East")])
        .membership("Sam", "East")
        .unwrap();
    let (mut member, mut request) = app
        .scope(async {
            let member = new!(Agent {
                name: "Sam".into(),
                capacity: 1
            })
            .save()
            .await?;
            let request = ticket("Open", None).save().await?;
            Test::<_>::Ok((member, request))
        })
        .with(account.clone())
        .with(east.clone())
        .await??;
    let old = app.run(rules::<Ticket>)??;
    let next =
        Policy::<Ticket>::new().must("open", "Keep this ticket open", |t| t.subject != "Closed")?;
    app.scope(tickets.verify_with(&old)).await??;
    app.scope(tickets.change_rules(&old, &next)).await??;
    member.capacity = 2;
    request.subject = "Pending".into();
    app.scope(async {
        assert!(
            matches!(
                transaction(async {
                    member.save().await?;
                    request.save().await?;
                    Ok(())
                })
                .await,
                Err(Error::Incompatible)
            ),
            "transaction used a superseded writer contract"
        );
        assert_eq!(Agent::get(member.id).require().await?.capacity, 1);
        assert_eq!(Ticket::get(request.id).require().await?.subject, "Open");
        Test::Ok(())
    })
    .with(account.clone())
    .with(east.clone())
    .await??;
    app.scope(tickets.change_rules(&next, &old)).await??;
    app.scope(async {
        transaction(async {
            member.save().await?;
            request.save().await?;
            Ok(())
        })
        .await?;
        assert_eq!(Agent::get(member.id).require().await?.capacity, 2);
        assert_eq!(Ticket::get(request.id).require().await?.subject, "Pending");
        Test::Ok(())
    })
    .with(account)
    .with(east)
    .await??;
    Ok(())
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
    let roster = Arc::new(pair()?.0);
    let editor = App::builder().store_shared(roster.clone()).build()?;
    let old = editor.run(rules::<Agent>)??;
    let next =
        Policy::<Agent>::new().must("limit", "Assign at most 10 tickets", |a| a.capacity <= 10)?;
    editor.scope(roster.verify_with(&old)).await??;
    editor.scope(roster.change_rules(&old, &next)).await??;
    editor.scope(roster.verify_with(&next)).await??;
    assert_eq!(
        editor.scope(roster.verify_with(&old)).await?,
        Err(SqlError::Incompatible)
    );

    // Reopen with the new parent policy. Its writer still has to honor the
    // archived state of the children, even though this app cannot read them.
    let editor = App::builder().store(pair()?.0).with(next).build()?;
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
    assert!(matches!(
        editor.scope(agent.save()).await?,
        Err(Refused { reason: Error::Rejected(codes), .. }) if codes == ["over_limit"]
    ));
    assert_eq!(
        editor
            .scope(Agent::get(agent.id).require())
            .await??
            .capacity,
        1
    );
    Ok(())
}
