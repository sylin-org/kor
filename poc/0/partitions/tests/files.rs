#![forbid(unsafe_code)]
#![cfg(all(feature = "files", feature = "sqlite"))]

use futures_executor::block_on;
use kor::{App, ScopeError, prelude::*};
use kor_data::{Manage, Record};
use kor_storage::{Library, Metadata, Objects, Version};
use kor_storage_file::Files;
use p1_branches::{Account, Directory, branches};
use p1_domain::support::{Stage, Ticket};
use p1_library::{Attach, Attachments, Error};
use std::{
    io::{self, Read},
    sync::mpsc,
};

type Test = Result<(), Box<dyn std::error::Error>>;
type Reports = Attachments<Ticket>;

struct Observed(Files, mpsc::Sender<Version>);

impl Objects for Observed {
    fn identity(&self) -> u128 {
        self.0.identity()
    }
    fn open(&self, version: Version) -> io::Result<Box<dyn Read + Send>> {
        self.1.send(version).unwrap();
        self.0.open(version)
    }
    fn publish(&self, version: Version, source: &mut dyn Read) -> io::Result<Metadata> {
        self.1.send(version).unwrap();
        self.0.publish(version, source)
    }
}

#[test]
fn one_declaration_separates_names_and_rows() -> Test {
    let home = p1_relational::scratch()?;
    let dir = p1_relational::scratch()?;
    block_on(async {
        let (sent, calls) = mpsc::channel();
        let files = Files::open(home.path()).await?;
        let library = Library::new(Observed(files, sent));
        let db = p1_relational::sqlite(dir.path());
        let table = std::sync::Arc::new(db.table::<Ticket>()?);
        let app = App::builder()
            .attachments::<Ticket>(library.clone())
            .with(branches::<Ticket>())
            .store_shared(table.clone())
            .build()?;
        app.scope(table.ensure_managed()).await??;
        let directory = Directory::new([("Sam", "East"), ("Sam", "West")]);
        let east = directory.membership("Sam", "East").unwrap();
        let west = directory.membership("Sam", "West").unwrap();
        let account = Account("Desk".into());
        let name = "report.pdf";
        let original = new!(Ticket {
            subject: "East".into(),
            description: String::new(),
            stage: Stage::Triage,
            priority: 9,
            assignee: None
        });
        let id = original.id;
        let mut published = Vec::new();
        for (branch, account, subject) in [
            (east.clone(), account.clone(), "East"),
            (west.clone(), account.clone(), "West"),
            (
                Directory::new([("Kim", "East")])
                    .membership("Kim", "East")
                    .unwrap(),
                Account("Field".into()),
                "Other",
            ),
        ] {
            let version = app
                .scope(async {
                    assert!(matches!(Reports::read(name).await, Err(Error::NotFound)));
                    let mut ticket = original.duplicate();
                    ticket.subject = subject.into();
                    let row = ticket.save().await?;
                    Ok::<_, Box<dyn std::error::Error>>(
                        Reports::publish(name, row.subject.as_bytes()).await?,
                    )
                })
                .with(account)
                .with(branch)
                .await??;
            assert_eq!(calls.try_recv()?, version);
            assert!(calls.try_recv().is_err());
            published.push(version);
        }
        let denied = app.scope(Reports::read(name)).with(account.clone()).await?;
        assert!(matches!(
            denied,
            Err(Error::Scope(ScopeError::Missing { .. }))
        ));
        let denied = app
            .scope(Reports::publish(name, b"wrong"))
            .with(east.clone())
            .await?;
        assert!(matches!(
            denied,
            Err(Error::Scope(ScopeError::Missing { .. }))
        ));
        assert!(
            calls.try_recv().is_err(),
            "missing membership accessed a file"
        );
        for (branch, version) in [(east.clone(), published[0]), (west, published[1])] {
            app.scope(async {
                assert_eq!(
                    Reports::read(name).await?,
                    Ticket::require(id).await?.subject.as_bytes()
                );
                assert_eq!(calls.try_recv()?, version);
                Test::Ok(())
            })
            .with(account.clone())
            .with(branch)
            .await??;
        }
        let revised = app
            .scope(Reports::publish(name, b"New"))
            .with(account)
            .with(east)
            .await??;
        assert_ne!(revised, published[0]);
        let reopened = kor_storage_file::open(home.path()).await?;
        assert_eq!(reopened.read(published[0]).await?, b"East");
        assert_eq!(reopened.read(published[1]).await?, b"West");
        assert_eq!(reopened.read(published[2]).await?, b"Other");
        assert_eq!(reopened.read(revised).await?, b"New");
        Test::Ok(())
    })?;
    home.close()?;
    dir.close()?;
    Ok(())
}
