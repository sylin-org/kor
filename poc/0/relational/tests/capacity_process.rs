#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

mod support;

use kor::{App, prelude::*};
use kor_data::{Error, Manage, Record};
use kor_data_relational::Database;
use p1_staffing::{Agent, AgentId, Ticket, staffing};
use std::{fs, path::Path};
use support::Test;

#[test]
fn child() -> Test {
    support::run(participant)
}

async fn participant(db: Database, dir: &Path, role: &str) -> Test {
    let roster = db.tables(staffing()?)?;
    if role == "create" {
        roster.ensure().await?;
    }
    let (agents, tickets) = roster.into_tables();
    let app = App::builder().store(agents).store(tickets).build()?;
    app.scope(async {
        let key = dir.join("agent");
        if role == "create" {
            let agent = new!(Agent {
                name: "Taylor".into(),
                capacity: 1
            })
            .save()
            .await?;
            fs::write(key, agent.id.0.to_string())?;
            return Test::Ok(());
        }

        let id = AgentId(linqr::Uuid::parse_str(&fs::read_to_string(key)?).unwrap());
        assert_eq!(Agent::require(id).await?.capacity, 1);
        let rows = Ticket::records().all().await?;
        if role == "observe" {
            let winner = support::winner(dir)?;
            let proposed = |writer: &str| fs::read_to_string(dir.join(format!("{writer}.id")));
            assert_ne!(proposed("north")?, proposed("south")?);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].id.0.to_string(), proposed(winner)?);
            assert_eq!(rows[0].subject, winner);
            assert_eq!(rows[0].assignee, Some(id));
            assert!(rows[0].assigned);
            return Ok(());
        }

        // Both writers see the last slot free, then insert different rows.
        assert!(rows.is_empty());
        let draft = new!(Ticket {
            subject: role.into(),
            assigned: true,
            assignee: Some(id),
            reporter: None
        });
        let ticket_id = draft.id;
        fs::write(dir.join(format!("{role}.id")), ticket_id.0.to_string())?;
        support::ready(dir, role)?;
        match draft.save().await {
            Ok(saved) => {
                assert_eq!(saved.id, ticket_id);
                support::report(dir, role, true)?;
            }
            Err(refused) => {
                assert!(matches!(
                    refused.reason,
                    Error::Conflict | Error::Rejected(_)
                ));
                assert_eq!(refused.proposal.id, ticket_id);
                assert_eq!(refused.proposal.subject, role);
                assert_eq!(refused.proposal.assignee, Some(id));
                assert!(refused.proposal.assigned);
                assert!(refused.proposal.reporter.is_none());
                support::report(dir, role, false)?;
                let Err(retry) = refused.proposal.save().await else {
                    panic!("the first writer already took the last slot");
                };
                assert!(matches!(retry.reason, Error::Rejected(_)));
                assert_eq!(retry.proposal.id, ticket_id);
            }
        }
        Ok(())
    })
    .await?
}
