#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{App, WatchError, prelude::*, watch::Change::Entered};
use kor_data::{Conflict, Error, Manage, Record, WatchQuery};
use kor_data_relational::Database;
use linqr::{
    Under,
    entity::ColumnDef,
    guard::{AccessDecision, ColumnUsage, Guard, GuardContributor, GuardedError, Permit},
};
use p1_domain::support::{Stage, Ticket};
use std::time::Duration;

type Test = Result<(), Box<dyn std::error::Error>>;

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

#[view(Ticket)]
struct AttentionItem {
    subject: String,
}

struct Supervisor;
impl GuardContributor<()> for Supervisor {
    fn check_column(&self, column: &ColumnDef, _: ColumnUsage, _: &()) -> AccessDecision {
        if column.path == ["description"] {
            AccessDecision::Deny("Private description".into())
        } else {
            AccessDecision::Permit
        }
    }
}

async fn contract(db: Database) -> Test {
    let table = db
        .observe_every(Duration::from_millis(30))?
        .named_table::<Ticket>("supervisor_queue")?;
    table.ensure().await?;
    let app = App::builder().store(table).build()?;
    app.scope(async {
        let mut ticket = new!(Ticket {
            subject: "Account locked".into(),
            description: "Private details".into(),
            priority: 9,
            stage: Stage::Triage,
            assignee: None
        })
        .save()
        .await?;

        let supervisor = Permit::from_guard(Guard::new().with(Supervisor), ());
        let queue = || {
            Ticket::records()
                .under(&supervisor)
                .query(|t| t.needs_attention())
        };
        let items = queue().select(AttentionItem::project).all().await?;
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].subject, "Account locked");
        assert!(
            matches!(queue().all().await, Err(GuardedError::Denied(d)) if d.field == "description")
        );

        // An editor may have held a full observation before the audience
        // narrowed. Use the current permit for both sides of the answer.
        let mut peer = Ticket::require(ticket.id).await?;
        peer.description = "Private update".into();
        peer.save().await?;
        ticket.subject = "Account locked after reset".into();
        assert!(matches!(ticket.save().await, Err(Error::Conflict)));
        let Conflict::Compared { proposed, current } =
            ticket.compare(&supervisor, AttentionItem::project).await?
        else {
            panic!("the supervisor lost access to a permitted view")
        };
        assert_eq!(proposed.subject, "Account locked after reset");
        assert_eq!(current.subject, "Account locked");
        assert_eq!(
            ticket.compare(&supervisor, |t| t.description).await?,
            Conflict::Unavailable
        );

        // This selection runs after the watch's whole-record query. Refuse
        // before the local projection or a listener can see a private field.
        let watch = queue().watch().select(|t| t.subject.clone());
        let result = watch.on(Entered, |_| panic!("unauthorized delivery"));
        assert!(matches!(result, Err(WatchError::Revoked)));
        Test::Ok(())
    })
    .await?
}
