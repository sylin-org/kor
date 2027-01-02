#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, linqr::guard::Permit, prelude::*};
use kor_data::{Conflict, Error, Manage, Record, Store, Stores, transaction};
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
            // Both edits belong to East. The chosen stores use the same
            // adapter but cannot share one transaction.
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
                    transaction(async {
                        remote.save().await?;
                        ticket.save().await?;
                        Ok(())
                    })
                    .await,
                    Err(Error::SplitTransaction)
                ),
                "accepted two transaction owners"
            );
            // The first save is real. The second must refuse before it
            // opens another database, and the first update must roll back.
            assert_eq!(
                events.try_iter().collect::<Vec<_>>(),
                [Opened("other"), Begin, Wrote(1), Rollback]
            );
            assert_eq!(remote.capacity, 3);
            assert_eq!(ticket.subject, "Approved");
            assert_eq!(Agent::get(remote.id).require().await?.capacity, 1);
            assert_eq!(Ticket::get(id).require().await?.subject, "Draft");

            app.scope(async {
                // Choose one store for both proposals. The member exists
                // only in the other store, so a strict insert can succeed.
                remote.name = "Sam".into();
                remote.capacity = 2;
                transaction(async {
                    remote.insert().await?;
                    ticket.save().await?;
                    Ok(())
                })
                .await?;
                let mut agent = Agent::get(remote.id).require().await?;
                assert_eq!(agent.name, "Sam");
                assert_eq!(Ticket::get(id).require().await?.subject, "Approved");

                let mut rival = Ticket::get(id).require().await?;
                rival.subject = "Revised".into();
                rival.save().await?;
                agent.capacity = 4;
                events.try_iter().for_each(drop);
                assert!(matches!(
                    transaction(async {
                        agent.save().await?;
                        ticket.insert().await?;
                        Ok(())
                    })
                    .await,
                    Err(Error::Conflict)
                ));
                // The first update actually landed on the session before the
                // duplicate insert failed. Neither may escape.
                assert_eq!(
                    events.try_iter().collect::<Vec<_>>(),
                    [Opened("main"), Begin, Wrote(1), Wrote(0), Rollback]
                );
                assert_eq!(agent.capacity, 4);
                assert_eq!(ticket.subject, "Approved");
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
                assert_eq!(Agent::get(agent.id).require().await?.capacity, 2);
                assert_eq!(Ticket::get(id).require().await?.subject, "Revised");

                // Switch from insert to save to overwrite the existing ticket.
                events.try_iter().for_each(drop);
                transaction(async {
                    agent.save().await?;
                    ticket.save().await?;
                    Ok(())
                })
                .await?;
                assert_eq!(
                    events.try_iter().collect::<Vec<_>>(),
                    [Opened("main"), Begin, Wrote(1), Wrote(1), Commit]
                );
                assert_eq!(Agent::get(agent.id).require().await?.capacity, 4);
                assert_eq!(Ticket::get(id).require().await?.subject, "Approved");
                agent.capacity = 5;
                ticket.subject = "Final".into();
                transaction(async {
                    agent.save().await?;
                    ticket.save().await?;
                    Ok(())
                })
                .await?;
                assert_eq!(Agent::get(agent.id).require().await?.capacity, 5);
                Test::Ok(())
            })
            .with(MAIN)
            .await??;
            assert_eq!(Ticket::get(id).require().await?.subject, "Final");
            assert_eq!(Agent::get(remote.id).require().await?.capacity, 1);
            assert!(app.scope(Ticket::get(id)).with(OTHER).await??.is_none());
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
            let mut agent = Agent::get(member).require().await?;
            let mut ticket = Ticket::get(request).require().await?;
            events.try_iter().for_each(drop);
            assert!(matches!(
                transaction(async {
                    agent.save().await?;
                    ticket.save().await?;
                    Ok(())
                })
                .await,
                Err(Error::SplitTransaction)
            ));
            assert_eq!(
                events.try_iter().collect::<Vec<_>>(),
                [Opened("other"), Begin, Wrote(1), Rollback]
            );
            // Handle a refused second save locally. The first database is
            // still usable and the proposal can be corrected in place.
            agent.capacity = 2;
            ticket.subject = "Optional".into();
            transaction(async {
                agent.save().await?;
                let Err(refused) = ticket.save().await else {
                    panic!("expected another database")
                };
                assert!(matches!(refused.reason, Error::SplitTransaction));
                agent.capacity = 3;
                agent.save().await?;
                Ok(())
            })
            .on_error(|_| panic!("a handled refusal escaped the body"))
            .await?;
            assert_eq!(
                events.try_iter().collect::<Vec<_>>(),
                [Opened("other"), Begin, Wrote(1), Wrote(1), Commit]
            );
            assert_eq!(Agent::get(member).require().await?.capacity, 3);
            assert_eq!(Ticket::get(request).require().await?.subject, "Final");
            assert_eq!(ticket.subject, "Optional");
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
            let mut agent = Agent::get(member).require().await?;
            let mut ticket = Ticket::get(request).require().await?;
            ticket.subject = "Signed".into();
            let outcome: kor_data::Outcome<()> = local
                .scope(transaction(async {
                    ticket.save().await?;
                    assert_eq!(Ticket::get(request).require().await?.subject, "Signed");
                    kor_data::rollback("Review first")
                }))
                .with(MAIN)
                .await??;
            assert!(matches!(outcome, kor_data::Outcome::RolledBack(_)));
            assert_eq!(
                Ticket::get(request).require().await?.subject,
                "Final",
                "rollback leaked the edit"
            );
            assert_eq!(ticket.subject, "Signed");
            agent.capacity = 6;
            local
                .scope(transaction(async {
                    agent.save().await?;
                    ticket.save().await?;
                    Ok(())
                }))
                .with(MAIN)
                .await??;
            assert_eq!(Ticket::get(request).require().await?.subject, "Signed");
            assert_eq!(Agent::get(member).require().await?.capacity, 6);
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
    Wrote(usize),
    Rollback,
    Commit,
}

struct Observed(Box<dyn Session>, mpsc::Sender<Event>);

impl Session for Observed {
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, SqlError> {
        self.0.query(sql, params)
    }

    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, SqlError> {
        let result = self.0.execute(sql, params);
        if sql.starts_with("INSERT INTO ") {
            self.1
                .send(Event::Wrote(result.as_ref().map_or(0, |n| *n as usize)))
                .unwrap();
        }
        let count = result?;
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
