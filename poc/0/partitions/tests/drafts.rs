#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Outcome, Record, Refused, transaction};
use kor_data_relational::Database;
use linqr::policy::Policy;
use p1_domain::TicketId;
use p1_staffing::{Agent, AgentId, Ticket, staffing};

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
    let pair = db
        .named_table::<Agent>("new_agents")?
        .related(db.named_table::<Ticket>("new_tickets")?, staffing()?)?;
    let titles =
        Policy::<Ticket>::new().must("title", "Name the ticket", |t| t.subject != "Untitled")?;
    pair.ensure_with(&Policy::new(), &titles).await?;
    let (agents, tickets) = pair.into_tables();
    let app = App::builder()
        .with(titles)
        .store(agents)
        .store(tickets)
        .build()?;
    app.scope(assignments()).await?
}

async fn assignments() -> Test {
    let mut sam = new!(Agent {
        name: "Sam".into(),
        capacity: 0
    });
    let mut request = new!(Ticket {
        subject: "Access".into(),
        assigned: true,
        assignee: Some(AgentId::fresh()),
        reporter: None
    });
    let (owner, id) = (sam.id, request.id);
    // Reuse a retired key. The recreated agent must still satisfy the
    // relationship when both drafts commit together.
    let old = sam.save().await?;
    Agent::get(owner).require().await?.delete().await?;

    let missing = transaction(async {
        request.save().await?;
        sam.save().await?;
        Ok(())
    })
    .await
    .expect_err("saved a ticket without its assignee");
    assert!(
        matches!(missing, Error::Rejected(codes) if codes == ["missing_parent"]),
        "expected a missing parent"
    );
    assert_eq!((request.id, sam.id), (id, owner));
    request.assignee = Some(owner);
    let full = transaction(async {
        request.save().await?;
        sam.save().await?;
        Ok(())
    })
    .await
    .expect_err("assigned a ticket beyond the new agent's capacity");
    assert!(
        matches!(full, Error::Rejected(codes) if codes == ["over_limit"]),
        "expected a capacity refusal"
    );
    assert!(Agent::get(owner).await?.is_none());
    assert!(Ticket::get(id).await?.is_none());
    sam.capacity = 1;
    let Outcome::Committed((mut request, mut sam)) =
        transaction(async { Ok((request.save().await?, sam.save().await?)) })
            .await
            .expect("checked the child before creating its parent")
    else {
        panic!("parent and child unexpectedly rolled back")
    };
    assert_eq!((request.id, sam.id), (id, owner));
    assert!(matches!(
        old.save().await,
        Err(Refused { reason: Error::Rejected(codes), .. }) if codes == ["over_limit"]
    ));
    assert_eq!(Agent::get(owner).require().await?.capacity, 1);
    request.subject = "Access granted".into();
    request.save().await?;
    sam.capacity = 2;
    sam.save().await?;

    // The parent's insert must also roll back if the second key collides.
    let jo = new!(Agent {
        name: "Jo".into(),
        capacity: 1
    });
    let second = jo.id;
    let mut copy = request.duplicate();
    copy.assignee = Some(second);
    copy.id = TicketId::fresh();
    copy.subject = "Untitled".into();
    let denied = transaction(async {
        jo.insert().await?;
        copy.insert().await?;
        Ok(())
    })
    .await
    .expect_err("accepted a title the author disallowed");
    assert!(
        matches!(denied, Error::Rejected(codes) if codes == ["title"]),
        "expected the title rule to reject Untitled"
    );
    assert!(Agent::get(second).await?.is_none());
    assert!(Ticket::get(copy.id).await?.is_none());
    copy.id = id;
    copy.subject = "Another request".into();
    let duplicate = transaction(async {
        jo.insert().await?;
        copy.insert().await?;
        Ok(())
    })
    .await
    .expect_err("insert replaced an existing ticket");
    assert!(matches!(duplicate, Error::Conflict));
    assert!(
        Agent::get(second).await?.is_none(),
        "first insert escaped rollback"
    );
    let original = Ticket::get(id).require().await?;
    assert_eq!(original.subject, "Access granted");
    assert_eq!(original.assignee, Some(owner));
    assert_eq!((jo.id, copy.id), (second, id));
    copy.id = TicketId::fresh();
    let Outcome::Committed((jo, copy)) =
        transaction(async { Ok((jo.insert().await?, copy.insert().await?)) }).await?
    else {
        panic!("corrected request rolled back")
    };
    assert_eq!(jo.id, second);
    assert_eq!(Ticket::get(copy.id).require().await?.assignee, Some(second));
    Ok(())
}
