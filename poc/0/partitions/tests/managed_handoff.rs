#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Record, on_enter};
use kor_data_relational::{Database, Error as SqlError, Related, SchemaChange, Table};
use linqr::policy::Policy;
use p1_archive::{Archive, ArchiveRecord, InspectArchive, Restore, archive, in_archive};
use p1_branches::{Account, Directory, branches};
use p1_domain::{TicketId, Todo, TodoId};
use p1_staffing::{Agent, AgentId, Ticket, staffing};
use std::sync::Arc;

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let a = p1_relational::scratch()?;
    let b = p1_relational::scratch()?;
    block_on(transfer(
        p1_relational::sqlite(a.path()),
        p1_relational::sqlite(b.path()),
    ))?;
    a.close()?;
    b.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(async {
        let target = p1_relational::isolated_postgres("managed_import").await?;
        #[cfg(feature = "sqlite")]
        {
            let a = p1_relational::scratch()?;
            transfer(p1_relational::sqlite(a.path()), target).await?;
            a.close()?;
        }
        #[cfg(not(feature = "sqlite"))]
        transfer(
            p1_relational::isolated_postgres("managed_export").await?,
            target,
        )
        .await?;
        Ok(())
    })
}

#[entity]
struct Card {
    id: i64,
    #[unique("account")]
    email: String,
}

#[entity]
struct Notice {
    id: i64,
    sent: bool,
}

fn roster(db: &Database) -> Test<Related<Agent, Ticket>> {
    Ok(db.tables(staffing()?)?)
}

fn notices(db: &Database) -> Test<Table<Notice>> {
    Ok(db
        .table::<Notice>()?
        .with(on_enter("send", Notice::rule(|n| n.sent)))?)
}

async fn host(db: &Database, expected: SchemaChange) -> Test<App> {
    let (agents, tickets) = roster(db)?.into_tables();
    let (agents, tickets) = (Arc::new(agents), Arc::new(tickets));
    let cards = Arc::new(db.table::<Card>()?);
    let jobs = Arc::new(notices(db)?);
    let todos = Arc::new(db.table::<Todo>()?);
    let app = App::builder()
        .with(branches::<Agent>())
        .with(branches::<Ticket>())
        .with(branches::<Card>())
        .with(archive::<Agent>())
        .with(archive::<Ticket>())
        .with(archive::<Card>())
        .with(
            Policy::<Ticket>::new().must("subject", "Choose another subject", |t| {
                t.subject != "Reserved"
            })?,
        )
        .store_shared(agents.clone())
        .store_shared(tickets.clone())
        .store_shared(cards.clone())
        .store_shared(jobs.clone())
        .store_shared(todos.clone())
        .build()?;
    // Administration needs declarations, never an individual branch's membership.
    app.scope(async {
        assert_eq!(agents.ensure_related(&tickets).await?, expected);
        assert_eq!(cards.ensure_managed().await?, expected);
        assert_eq!(jobs.ensure_managed().await?, expected);
        assert_eq!(todos.ensure().await?, expected);
        assert_eq!(in_archive(todos.ensure()).await??, expected);
        assert_eq!(roster(db)?.audit().await?, Default::default());
        Test::Ok(())
    })
    .await??;
    Ok(app)
}

async fn transfer(source: Database, target: Database) -> Test {
    let old = host(&source, SchemaChange::Created).await?;
    let directory = Directory::new([("Sam", "East"), ("Sam", "West")]);
    let member = |branch| directory.membership("Sam", branch).unwrap();
    let account = || Account("Desk\0A".into());
    let owner = AgentId::fresh();
    let active = TicketId::fresh();
    let held = TicketId::fresh();
    for branch in ["East", "West"] {
        old.scope(async {
            Agent {
                id: owner,
                name: branch.into(),
                capacity: 1,
            }
            .save()
            .await?;
            let task = |id| Ticket {
                id,
                subject: branch.into(),
                assigned: true,
                assignee: Some(owner),
                reporter: None,
            };
            task(held).save().await?.archive().await?;
            task(active).save().await?;
            Card {
                id: 1,
                email: branch.into(),
            }
            .save()
            .await?
            .archive()
            .await?;
            Test::Ok(())
        })
        .with(account())
        .with(member(branch))
        .await??;
    }
    old.scope(Notice { id: 9, sent: true }.save()).await??;
    let id = TodoId::fresh();
    let todo = |title: &str| Todo {
        id,
        title: title.into(),
        done: false,
    };
    old.scope(todo("Today").save()).await??;
    old.scope(in_archive(todo("Last year").save())).await???;
    // Include every model but leave out one physical partition.
    // The refusal must precede destination reservation and source retirement.
    old.scope(async {
        let partial = source
            .handoff_to(&target)
            .include_related(roster(&source)?)?
            .include(source.table::<Card>()?)?
            .include(notices(&source)?)?
            .include(source.table::<Todo>()?)?;
        assert_eq!(
            partial.transfer().await,
            Err(SqlError::IncompleteCoverage),
            "retired a catalog without its archive partition"
        );
        assert!(target.run(|s| s.columns("__kor_writers")).await?.is_empty());
        Test::Ok(())
    })
    .await??;
    let mut notice = old.scope(Notice::get(9).require()).await??;
    notice.sent = false;
    old.scope(notice.save()).await??;
    old.scope(async {
        let plan = source
            .handoff_to(&target)
            .include_related(roster(&source)?)?
            .include(source.table::<Card>()?)?
            .include(notices(&source)?)?
            .include(source.table::<Todo>()?)?;
        in_archive(async { plan.include(source.table::<Todo>()?) })
            .await??
            .transfer()
            .await?;
        Test::Ok(())
    })
    .await??;
    assert!(matches!(
        old.scope(notice.save()).await?,
        Err(e) if matches!(e.reason, Error::Incompatible)
    ));

    let next = host(&target, SchemaChange::Unchanged).await?;
    assert_eq!(next.scope(Todo::get(id).require()).await??.title, "Today");
    assert_eq!(
        next.scope(in_archive(Todo::get(id).require()))
            .await???
            .title,
        "Last year"
    );
    let pending = notices(&target)?.outbox()?.pending().await?;
    assert_eq!(pending.len(), 1);
    assert_eq!((pending[0].key, pending[0].revision), (9, 1));
    assert!(!next.scope(Notice::get(9).require()).await??.sent);
    let columns = target.run(|s| s.columns("tickets")).await?;
    assert!(!columns.iter().any(|c| c.name == "__kor_revision"));

    for branch in ["East", "West"] {
        next.scope(async {
            assert_eq!(Agent::get(owner).require().await?.name, branch);
            let live = Ticket::get(active).require().await?;
            assert_eq!(live.subject, branch);
            assert!(Ticket::get(held).await?.is_none());
            let archived = Ticket::archived().find(held).await?.unwrap();
            assert_eq!(archived.subject, branch);
            let Err(full) = archived.restore().await else {
                panic!("transferred rule lost its capacity check")
            };
            assert!(matches!(full.reason, Error::Rejected(codes) if codes == ["over_limit"]));
            live.archive().await?;
            full.proposal.restore().await?;
            let other = if branch == "East" { "West" } else { "East" };
            let duplicate = Card {
                id: 2,
                email: other.into(),
            };
            assert!(
                matches!(duplicate.save().await, Err(e) if matches!(e.reason, Error::Conflict))
            );
            let card = Card::archived().find(1).await?.unwrap();
            assert_eq!(card.email, branch);
            card.restore().await?;
            Test::Ok(())
        })
        .with(account())
        .with(member(branch))
        .with(InspectArchive)
        .with(Restore)
        .await??;
    }
    Ok(())
}
