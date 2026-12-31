#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{
    App,
    prelude::*,
    watch::Change::{Entered, Exited},
};
use kor_data::{Manage, Record, WatchQuery};
use kor_data_relational::Database;
use linqr::{Under, guard::Permit};
use p1_archive::{Archive, ArchiveRecord, InspectArchive, Restore, archive};
use p1_branches::{Account, Directory, branches};
use p1_domain::Ticket;
use std::{
    sync::{Arc, mpsc},
    time::Duration,
};

type Test = Result<(), Box<dyn std::error::Error>>;
const WAIT: Duration = Duration::from_secs(20);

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
        assigned: true,
        assignee: None,
        reporter: None
    })
}

async fn contract(db: Database) -> Test {
    let table = Arc::new(
        db.observe_every(Duration::from_millis(30))?
            .named_table::<Ticket>("live_archive")?,
    );
    let app = App::builder()
        .with(branches::<Ticket>())
        .with(archive::<Ticket>())
        .context(Account("Desk".into()))
        .store_shared(table.clone())
        .build()?;
    app.scope(table.ensure_managed()).await??;
    let team = Directory::new([("Sam", "East"), ("Jo", "West")]);
    app.scope(ticket("West").save())
        .with(team.membership("Jo", "West").unwrap())
        .await??;
    app.scope(async {
        let private = ticket("Private").save().await?;
        let item = ticket("East").save().await?;
        let permit = Permit::from(Ticket::rule(|t| t.subject != "Private"));
        let live = || Ticket::records().under(&permit).query(|t| t.assigned);
        let bin = || Ticket::archived().under(&permit).query(|t| t.assigned);
        let subjects = live().watch().select(|t| t.subject.clone());
        let retained = bin().watch().select(|t| t.subject.clone());
        let (entered, arrivals) = mpsc::channel();
        let (left, departures) = mpsc::channel();
        let (filed, archived) = mpsc::channel();
        let (back, restored) = mpsc::channel();
        let present = subjects.on(Entered, move |t| entered.send(t.clone()).unwrap())?;
        let gone = subjects.on(Exited, move |t| left.send(t.clone()).unwrap())?;
        let filed = retained.on(Entered, move |t| filed.send(t.clone()).unwrap())?;
        let back = retained.on(Exited, move |t| back.send(t.clone()).unwrap())?;
        assert_eq!(present.initial()?, ["East"]);
        assert!(filed.initial()?.is_empty());

        private.archive().await?;
        let item = item.archive().await?;
        assert_eq!(departures.recv_timeout(WAIT)?, "East");
        assert_eq!(archived.recv_timeout(WAIT)?, "East");
        assert!(live().all().await?.is_empty());
        assert!(gone.current()?.is_empty());
        assert_eq!(filed.current()?, bin().select(|t| t.subject).all().await?);

        item.restore().await?;
        assert_eq!(arrivals.recv_timeout(WAIT)?, "East");
        assert_eq!(restored.recv_timeout(WAIT)?, "East");
        assert_eq!(
            present.current()?,
            live().select(|t| t.subject).all().await?
        );
        assert!(bin().all().await?.is_empty());
        assert!(back.current()?.is_empty());
        Test::Ok(())
    })
    .with(team.membership("Sam", "East").unwrap())
    .with(InspectArchive)
    .with(Restore)
    .await??;
    Ok(())
}
