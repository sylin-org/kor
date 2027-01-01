#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, linqr::guard::Permit, prelude::*};
use kor_data::{Conflict, Error, Manage, Record, Route, Store, Stores, save_together};
use kor_data_relational::{Column, Database, Error as SqlError, Session, Value};
use p1_branches::{Account, Directory, branches};
use p1_domain::{Agent, Ticket};
use std::sync::{Arc, mpsc};

type Test = Result<(), Box<dyn std::error::Error>>;
const MAIN: Store = Store::named("main");
const OTHER: Store = Store::named("other");

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let main = p1_relational::scratch()?;
    let other = p1_relational::scratch()?;
    block_on(contract(
        p1_relational::sqlite(main.path()),
        p1_relational::sqlite(other.path()),
    ))?;
    main.close()?;
    other.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(async {
        let other = p1_relational::isolated_postgres("other_desk").await?;
        contract(p1_relational::postgres(), other).await
    })
}

async fn contract(main: Database, other: Database) -> Test {
    use Event::*;
    let (send, events) = mpsc::channel();
    let observe = |db: Database, owner| {
        let send = send.clone();
        db.wrap_sessions(move |session| {
            send.send(Opened(owner)).unwrap();
            Observed(session, send.clone())
        })
    };
    let main = observe(main, "main");
    let other = observe(other, "other");
    let agents = Arc::new(main.named_table::<Agent>("team_members")?);
    let tickets = Arc::new(main.named_table::<Ticket>("team_requests")?);
    let other_agents = Arc::new(other.named_table::<Agent>("team_members")?);
    let other_tickets = Arc::new(other.named_table::<Ticket>("team_requests")?);
    let app = App::builder()
        .with(branches::<Agent>())
        .with(branches::<Ticket>())
        .stores(
            Stores::new()
                .at(MAIN, agents.clone())
                .at(OTHER, other_agents.clone())
                .prefer(OTHER),
        )
        .stores(
            Stores::new()
                .at(MAIN, tickets.clone())
                .at(OTHER, other_tickets.clone())
                .prefer(MAIN),
        )
        .build()?;
    app.scope(agents.ensure_managed()).await??;
    app.scope(tickets.ensure_managed()).await??;
    app.scope(other_agents.ensure_managed()).await??;
    app.scope(other_tickets.ensure_managed()).await??;

    let east = Directory::new([("Sam", "East")])
        .membership("Sam", "East")
        .unwrap();
    let (member, request) = app
        .scope(async {
            // Both edits belong to East and have valid receipts. The chosen
            // stores use the same adapter but cannot share one transaction.
            let mut remote = new!(Agent {
                name: "Jo".into(),
                capacity: 1
            })
            .save()
            .await?;
            let mut ticket = new!(Ticket {
                subject: "Draft".into(),
                assigned: false,
                assignee: None,
                reporter: None
            })
            .save()
            .await?;
            let id = ticket.id;
            remote.capacity = 3;
            ticket.subject = "Approved".into();
            events.try_iter().for_each(drop);
            assert!(
                matches!(
                    save_together([&mut remote, &mut ticket]).await,
                    Err(Error::SplitTransaction)
                ),
                "accepted two transaction owners"
            );
            assert!(
                events.try_iter().next().is_none(),
                "opened a session for a split command"
            );
            assert_eq!(remote.capacity, 3);
            assert_eq!(ticket.subject, "Approved");
            assert_eq!(Agent::require(remote.id).await?.capacity, 1);
            assert_eq!(Ticket::require(id).await?.subject, "Draft");

            app.scope(async {
                // A common destination does not authorize moving an observed edit.
                let mut agent = Agent {
                    id: remote.id,
                    name: "Sam".into(),
                    capacity: 2,
                }
                .save()
                .await?;
                events.try_iter().for_each(drop);
                assert!(matches!(
                    save_together([&mut remote, &mut ticket]).await,
                    Err(Error::RouteChanged)
                ));
                assert!(events.try_iter().next().is_none());

                let mut rival = Ticket::require(id).await?;
                rival.subject = "Revised".into();
                rival.save().await?;
                agent.capacity = 4;
                events.try_iter().for_each(drop);
                assert!(matches!(
                    save_together([&mut agent, &mut ticket]).await,
                    Err(Error::Conflict)
                ));
                // The first update actually landed on the session before the
                // second one lost its revision check. Neither may escape.
                assert_eq!(
                    events.try_iter().collect::<Vec<_>>(),
                    [Opened("main"), Begin, Updated(1), Updated(0), Rollback]
                );
                assert_eq!(agent.capacity, 4);
                assert_eq!(ticket.subject, "Approved");
                assert_eq!(
                    ticket.route(),
                    Route::Model(MAIN),
                    "published before commit"
                );
                // Both edits survived. Each comparison uses its own reader's
                // grant, even though the edits shared a transaction.
                let reader = Permit::from(Ticket::rule(|t| !t.assigned));
                assert_eq!(
                    ticket.compare(&reader, |t| t.subject).await?,
                    Conflict::Compared {
                        proposed: "Approved".into(),
                        current: "Revised".into()
                    }
                );
                let restricted = Permit::from(Agent::rule(|a| a.name == "Jo"));
                assert_eq!(
                    agent.compare(&restricted, |a| a.capacity).await?,
                    Conflict::Unavailable
                );
                assert_eq!(Agent::require(agent.id).await?.capacity, 2);
                let mut fresh = Ticket::require(id).await?;
                assert_eq!(fresh.subject, "Revised");

                // Reuse the first observation after rollback, then both after commit.
                fresh.subject.clone_from(&ticket.subject);
                events.try_iter().for_each(drop);
                save_together([&mut agent, &mut fresh]).await?;
                assert_eq!(fresh.route(), Route::Explicit(MAIN));
                assert_eq!(
                    events.try_iter().collect::<Vec<_>>(),
                    [Opened("main"), Begin, Updated(1), Updated(1), Commit]
                );
                assert_eq!(Agent::require(agent.id).await?.capacity, 4);
                assert_eq!(Ticket::require(id).await?.subject, "Approved");
                agent.capacity = 5;
                fresh.subject = "Final".into();
                save_together([&mut agent, &mut fresh]).await?;
                assert_eq!(Agent::require(agent.id).await?.capacity, 5);
                Test::Ok(())
            })
            .with(MAIN)
            .await??;
            assert_eq!(Ticket::require(id).await?.subject, "Final");
            assert_eq!(Agent::require(remote.id).await?.capacity, 1);
            assert!(app.scope(Ticket::find(id)).with(OTHER).await??.is_none());
            Ok::<_, Box<dyn std::error::Error>>((remote.id, id))
        })
        .with(Account("Desk".into()))
        .with(east.clone())
        .await??;

    // Identical public names still cannot unite separate transaction owners.
    let alias = App::builder()
        .with(branches::<Agent>())
        .with(branches::<Ticket>())
        .stores(Stores::new().at(MAIN, other_agents))
        .stores(Stores::new().at(MAIN, tickets.clone()))
        .build()?;
    alias
        .scope(async {
            let mut agent = Agent::require(member).await?;
            let mut ticket = Ticket::require(request).await?;
            assert_eq!(agent.route(), ticket.route());
            events.try_iter().for_each(drop);
            assert!(matches!(
                save_together([&mut agent, &mut ticket]).await,
                Err(Error::SplitTransaction)
            ));
            assert!(events.try_iter().next().is_none());
            Test::Ok(())
        })
        .with(Account("Desk".into()))
        .with(east.clone())
        .await??;

    let local = App::builder()
        .with(branches::<Agent>())
        .with(branches::<Ticket>())
        .stores(Stores::new().at(MAIN, agents))
        .stores(Stores::new().at(MAIN, tickets))
        .build()?;
    local
        .scope(async {
            let mut agent = Agent::require(member).await?;
            let mut ticket = Ticket::require(request).await?;
            assert_eq!(ticket.route(), Route::Only(MAIN));
            ticket.subject = "Signed".into();
            MAIN.scope(save_together([&mut agent, &mut ticket]))
                .await??;
            assert_eq!(
                ticket.route(),
                Route::Explicit(MAIN),
                "lost the committed route"
            );
            assert_eq!(agent.route(), Route::Explicit(MAIN));
            Test::Ok(())
        })
        .with(Account("Desk".into()))
        .with(east)
        .await??;
    Ok(())
}

#[derive(Debug, PartialEq)]
enum Event {
    Opened(&'static str),
    Begin,
    Updated(usize),
    Rollback,
    Commit,
}

struct Observed(Box<dyn Session>, mpsc::Sender<Event>);

impl Session for Observed {
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, SqlError> {
        let rows = self.0.query(sql, params)?;
        if sql.starts_with("UPDATE ") {
            self.1.send(Event::Updated(rows.len())).unwrap();
        }
        Ok(rows)
    }

    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, SqlError> {
        let count = self.0.execute(sql, params)?;
        match sql {
            "COMMIT" => self.1.send(Event::Commit).unwrap(),
            "ROLLBACK" => self.1.send(Event::Rollback).unwrap(),
            _ if sql.starts_with("BEGIN ") => self.1.send(Event::Begin).unwrap(),
            _ => {}
        }
        Ok(count)
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, SqlError> {
        self.0.columns(table)
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, SqlError> {
        self.0.unique_keys(table)
    }
}
