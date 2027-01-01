#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

mod support;

use kor::{App, prelude::*};
use kor_data::{Error as SaveError, Manage, Pending, Record, Tenant, on_enter};
use kor_data_relational::{Column, Database, Error, Session, Value};
use p1_staffing::{Agent, Ticket, staffing};
use std::path::Path;
use support::Test;

const TENANT: Tenant = Tenant(41);

#[test]
fn child() -> Test {
    support::run(participant)
}

async fn participant(db: Database, dir: &Path, role: &str) -> Test {
    let db = db.with_legacy_tenants();
    let db = if role == "create" {
        db.wrap_sessions(|real| FailEnqueue {
            real,
            updated: false,
        })
    } else {
        db
    };
    let tickets = db
        .named_table::<Ticket>("job_tickets")?
        .with(on_enter("notify", Ticket::assigned()))?;
    let roster = db
        .named_table::<Agent>("job_agents")?
        .related(tickets, staffing()?)?;
    if role == "create" {
        roster.ensure().await?;
    }
    let (agents, tickets) = roster.into_tables();
    let outbox = tickets.outbox()?;
    let app = App::builder().store(agents).store(tickets).build()?;
    app.scope(async {
        if role == "create" {
            seed_and_fail().await?;
            assert!(outbox.pending().await?.is_empty());
            return Test::Ok(());
        }

        let mut tickets = Ticket::records().all().await?;
        assert_eq!(tickets.len(), 2);
        if role == "observe" {
            let winner = support::winner(dir)?;
            let mut assigned = tickets.iter().filter(|ticket| ticket.assigned);
            let ticket = assigned.next().expect("one assignment committed");
            assert_eq!(ticket.subject, winner);
            assert!(assigned.next().is_none());
            assert_eq!(
                outbox.pending().await?,
                [Pending {
                    name: "notify".into(),
                    tenant: TENANT,
                    key: ticket.id,
                    revision: 2,
                }]
            );
            return Ok(());
        }

        // Both writers start from unassigned tickets and an empty outbox.
        assert!(tickets.iter().all(|ticket| !ticket.assigned));
        assert!(outbox.pending().await?.is_empty());
        let ticket = tickets.iter_mut().find(|t| t.subject == role).unwrap();
        ticket.assigned = true;
        support::ready(dir, role)?;
        match ticket.save().await.map_err(|refused| refused.reason) {
            Ok(_) => support::report(dir, role, true)?,
            Err(SaveError::Conflict | SaveError::Rejected(_)) => {
                support::report(dir, role, false)?;
                let refused = ticket.save().await.err().unwrap();
                assert!(matches!(refused.reason, SaveError::Rejected(_)));
            }
            Err(error) => return Err(error.into()),
        }
        Ok(())
    })
    .with(TENANT)
    .await?
}

async fn seed_and_fail() -> Test {
    let agent = new!(Agent {
        name: "Taylor".into(),
        capacity: 1
    })
    .save()
    .await?;
    for subject in ["north", "south"] {
        let mut ticket = new!(Ticket {
            subject: subject.into(),
            assigned: false,
            assignee: Some(agent.id),
            reporter: None
        })
        .save()
        .await?;
        // Whichever ticket wins later, its first committed edit must still be revision two.
        ticket.assigned = true;
        assert!(matches!(
            ticket.save().await.err().unwrap().reason,
            SaveError::Provider(reason) if reason.downcast_ref::<Error>() == Some(&INJECTED)
        ));
        assert!(!Ticket::require(ticket.id).await?.assigned);
    }
    Ok(())
}

// Let the real connection write both rows before forcing this transaction to roll back.
const INJECTED: Error = Error::Driver("interrupted after enqueue");

struct FailEnqueue {
    real: Box<dyn Session>,
    updated: bool,
}

impl Session for FailEnqueue {
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
        let rows = self.real.query(sql, params)?;
        if sql.starts_with(r#"INSERT INTO "job_tickets""#) && sql.contains("ON CONFLICT") {
            self.updated = rows == [vec![Value::I64(2)]];
        }
        Ok(rows)
    }

    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error> {
        let affected = self.real.execute(sql, params)?;
        if sql.starts_with(r#"INSERT INTO "__kor_work_job_tickets""#) {
            assert!(self.updated);
            assert_eq!(affected, 1);
            return Err(INJECTED);
        }
        Ok(affected)
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, Error> {
        self.real.columns(table)
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, Error> {
        self.real.unique_keys(table)
    }
}
