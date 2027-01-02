#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Record, Refused, rules};
use kor_data_relational::{Database, Error as SqlError, SchemaChange};
use linqr::policy::Policy;
use p1_domain::support::{Agent, Stage, Ticket};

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

#[view(Ticket)]
struct AttentionItem {
    id: Id<Ticket>,
    subject: String,
    priority: u8,
}

async fn create<T: Record>(value: T) -> Result<T, Refused<T>> {
    value.insert().await
}

async fn contract(db: Database) -> Test {
    let tickets = db.named_table::<Ticket>("support_queue")?;
    assert_eq!(tickets.ensure().await?, SchemaChange::Created);
    let host = App::builder().store(tickets).build()?;
    let sam = new!(Agent {
        name: "Sam".into(),
        on_shift: true,
        capacity: 1
    });
    let id = host
        .scope(async {
            let draft = new!(Ticket {
                subject: "Login failure".into(),
                description: "Cannot sign in".into(),
                priority: 9,
                stage: Stage::Assigned,
                assignee: None
            });
            let id = draft.id;
            let Err(refusal) = create(draft).await else {
                panic!("an assignment without an owner reached storage")
            };
            assert!(
                matches!(refusal.reason, Error::Rejected(codes) if codes == ["assigned_has_owner"])
            );
            let mut proposal = refusal.proposal;
            assert_eq!(proposal.id, id);
            proposal.stage = Stage::Triage;
            assert!(proposal.needs_attention());
            let saved = create(proposal).await?;
            assert_eq!(saved.id, id);

            let rows = Ticket::query(|t| t.needs_attention()).all().await?;
            let Ok([mut edit]): Result<[Ticket; 1], _> = rows.try_into() else {
                panic!("expected one urgent ticket")
            };
            assert_eq!(edit.id, id);
            let urgent = || Ticket::query(|t| t.needs_attention()).select(AttentionItem::project);
            let cards: Vec<AttentionItem> = urgent().all().await?;
            assert_eq!(cards.len(), 1);
            assert_eq!(cards[0].id, id);
            assert_eq!(cards[0].subject, "Login failure");
            assert_eq!(cards[0].priority, 9);

            edit.stage = Stage::Assigned;
            let refused = edit.save().await.err().unwrap();
            assert!(
                matches!(refused.reason, Error::Rejected(codes) if codes == ["assigned_has_owner"])
            );
            assert_eq!(refused.proposal.id, id);
            assert_eq!(edit.stage, Stage::Assigned);
            assert_eq!(urgent().all().await?.len(), 1);
            edit.assign(&sam);
            edit.save().await?;
            assert!(urgent().all().await?.is_empty());
            Ok::<_, Box<dyn std::error::Error>>(id)
        })
        .await??;
    drop(host);
    contributed(&db).await?;

    let table = db.named_table::<Ticket>("support_queue")?;
    assert_eq!(table.ensure().await?, SchemaChange::Unchanged);
    assert_eq!(
        table.verify_with(&Policy::new()).await,
        Err(SqlError::Incompatible)
    );
    let host = App::builder().store(table).build()?;
    host.scope(async {
        let mut edit = Ticket::get(id).require().await?;
        assert_eq!(edit.assignee, Some(sam.id));
        assert!(edit.assigned());
        edit.assignee = None;
        assert!(rules::<Ticket>()?.validate(&edit).is_err());
        assert!(matches!(
            edit.save().await.err().unwrap().reason,
            Error::Rejected(_)
        ));
        assert_eq!(Ticket::get(id).require().await?.assignee, Some(sam.id));
        Test::Ok(())
    })
    .await??;
    Ok(())
}

async fn contributed(db: &Database) -> Test {
    let table = std::sync::Arc::new(db.named_table::<Ticket>("ranked_queue")?);
    let rank = Policy::<Ticket>::new().must("rank", "Set priority", |t| t.priority > 0)?;
    let host = App::builder()
        .with(rank)
        .store_shared(table.clone())
        .build()?;
    let combined = host.run(rules::<Ticket>)??;
    assert_eq!(combined.len(), 2);
    assert_eq!(host.scope(table.ensure()).await??, SchemaChange::Created);
    table.verify_with(&combined).await?;
    assert_eq!(table.ensure().await, Err(SqlError::Incompatible));
    host.scope(async {
        let mut draft = new!(Ticket {
            subject: "Billing".into(),
            description: String::new(),
            priority: 0,
            stage: Stage::Assigned,
            assignee: None
        });
        for code in ["assigned_has_owner", "rank"] {
            let Err(refused) = draft.upsert().await else {
                panic!("an upsert skipped {code}")
            };
            assert!(
                matches!(refused.reason, Error::Rejected(codes) if codes.iter().any(|c| c == code))
            );
            draft = refused.proposal;
            draft.stage = Stage::Triage;
        }
        draft.priority = 1;
        draft.upsert().await?;
        Test::Ok(())
    })
    .await??;
    Ok(())
}
