#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use futures_lite::future::{poll_once, zip};
use kor::{App, Scope, ScopeError, prelude::*};
use kor_data::{Container, Error, Manage, Record};
mod observe;
use kor_data_relational::{Database, SchemaChange};
use observe::Observed;
use p1_branches::{Account, Directory, Membership, branches};
use p1_domain::{
    Country,
    support::{Stage, Ticket},
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering::SeqCst},
};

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

fn ticket(subject: &str) -> Ticket {
    new!(Ticket {
        subject: subject.into(),
        description: String::new(),
        priority: 9,
        stage: Stage::Triage,
        assignee: None
    })
}

async fn work(id: Id<Ticket>, subjects: &[&str]) -> Test {
    assert_eq!(Country::get("BR").require().await?.name, "Brazil");
    Ticket {
        id,
        ..ticket(subjects[0])
    }
    .save()
    .await?;
    for subject in &subjects[1..] {
        ticket(subject).save().await?;
    }
    assert_eq!(Ticket::get(id).require().await?.subject, subjects[0]);
    let urgent = || Ticket::query(|t| t.needs_attention());
    assert_eq!(urgent().count().await?, subjects.len());
    let titles = urgent()
        .order_by(|t| t.subject)
        .select(|t| t.subject)
        .all()
        .await?;
    assert_eq!(titles, subjects, "scoped projection");
    Ok(())
}

async fn contract(db: Database) -> Test {
    let sessions = Arc::new(AtomicUsize::new(0));
    let opened = sessions.clone();
    let db = db
        .keys_per_query(std::num::NonZeroUsize::MIN)
        .wrap_sessions(move |real| {
            opened.fetch_add(1, SeqCst);
            Observed(real)
        });
    let tickets = || db.named_table::<Ticket>("branch_tickets").map(Arc::new);
    let table = tickets()?;
    let catalog = db.named_table::<Country>("branch_catalog")?;
    catalog.ensure().await?;
    let app = App::builder()
        .with(branches::<Ticket>())
        .store_shared(table.clone())
        .store(catalog)
        .build()?;
    assert_eq!(
        app.scope(table.ensure_managed()).await??,
        SchemaChange::Created
    );
    let directory = Directory::new([("Sam", "East"), ("Jo", "West")]);
    assert!(directory.membership("Sam", "West").is_none());
    let east = directory.membership("Sam", "East").unwrap();
    let west = directory.membership("Jo", "West").unwrap();
    let account = Account("Desk".into());
    let id = ticket("Original").id;

    // A shared catalog needs no branch. Missing either required fact
    // stops a ticket operation before opening a native session.
    app.scope(
        Country {
            code: "BR".into(),
            name: "Brazil".into(),
        }
        .save(),
    )
    .await??;
    let before = sessions.load(SeqCst);
    assert!(before > 0);
    assert!(matches!(
        app.scope(Ticket::records().count()).await?,
        Err(Error::Scope(ScopeError::Missing { .. }))
    ));
    assert!(matches!(
        app.scope(Ticket::get(id)).with(account.clone()).await?,
        Err(Error::Scope(ScopeError::Missing { .. }))
    ));
    let missing = app
        .scope(ticket("Missing account").save())
        .with(east.clone());
    assert!(matches!(
        missing.await?,
        Err(refused) if matches!(refused.reason, Error::Scope(ScopeError::Missing { .. }))
    ));
    assert_eq!(sessions.load(SeqCst), before);

    let (left, right) = zip(
        app.scope(work(id, &["East"]))
            .with(account.clone())
            .with(east.clone()),
        app.scope(work(id, &["West", "West extra"]))
            .with(account.clone())
            .with(west.clone()),
    )
    .await;
    left??;
    right??;
    app.scope(work(id, &["Other account"]))
        .with(Account("Field".into()))
        .with(
            Directory::new([("Kim", "East")])
                .membership("Kim", "East")
                .unwrap(),
        )
        .await??;

    app.scope(async {
        let missing = ticket("Missing").id;
        let batch = Ticket::get([id, missing, id]).mapped().await?;
        assert_eq!(batch.missing_keys().collect::<Vec<_>>(), [&missing]);
        let mut edit = batch.into_values().next().unwrap();
        assert_eq!(edit.subject, "East");
        edit.subject = "Corrected West".into();
        app.scope(async {
            assert_eq!(Ticket::get(id).require().await?.subject, "West");
            edit.save().await?;
            assert_eq!(
                Ticket::get(id).require().await?.subject,
                "Corrected West",
                "save ignored the current branch"
            );
            Test::Ok(())
        })
        .with(west.clone())
        .await??;
        assert_eq!(Ticket::get(id).require().await?.subject, "East");
        assert_eq!(
            Ticket::query(|t| t.needs_attention())
                .select(|t| t.subject)
                .all()
                .await?,
            ["East"],
            "scoped projection"
        );
        assert_eq!(Ticket::records().count().await?, 1, "scoped count");

        assert_eq!(Scope::get::<Membership>()?.branch(), "East");
        let canceled = app
            .scope(async {
                assert_eq!(Scope::get::<Membership>().unwrap().branch(), "West");
                std::future::pending::<()>().await;
            })
            .with(west.clone());
        assert!(poll_once(canceled).await.is_none());
        assert_eq!(Ticket::get(id).require().await?.subject, "East");
        edit.subject = "Corrected East".into();
        edit.save().await?;
        Test::Ok(())
    })
    .with(account.clone())
    .with(east.clone())
    .await??;
    drop(app);

    // Removing the contributor cannot turn a scoped table into a plain one,
    // even if the second host goes straight to a read or a replacement.
    let plain = App::builder().store_shared(tickets()?).build()?;
    assert!(plain.scope(Ticket::get(id)).await?.is_err());
    let overwrite = Ticket {
        id,
        ..ticket("Overwrite")
    };
    assert!(plain.scope(overwrite.upsert()).await?.is_err());
    let table = tickets()?;
    let reopened = App::builder()
        .with(Container::<Ticket>::discriminator(
            "branch",
            p1_branches::branch,
        ))
        .with(Container::<Ticket>::discriminator(
            "account",
            p1_branches::account,
        ))
        .store_shared(table.clone())
        .build()?;
    assert_eq!(
        reopened.scope(table.ensure_managed()).await??,
        SchemaChange::Unchanged
    );
    for (branch, expected) in [(east, "Corrected East"), (west, "Corrected West")] {
        let value = reopened
            .scope(Ticket::get(id).require())
            .with(account.clone())
            .with(branch)
            .await??;
        assert_eq!(value.subject, expected);
    }

    let fresh = db.named_table::<Ticket>("unpartitioned_tickets")?;
    fresh.ensure().await?;
    let ordinary = App::builder().store(fresh).build()?;
    let saved = ordinary.scope(ticket("Shared").save()).await??;
    assert_eq!(
        ordinary
            .scope(Ticket::get(saved.id).require())
            .await??
            .subject,
        "Shared"
    );
    Ok(())
}
