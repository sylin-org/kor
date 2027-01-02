#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

mod support;

use kor::{App, prelude::*};
use kor_data::{Error, Manage, Record};
use kor_data_relational::Database;
use p1_staffing::{Agent, AgentId, Ticket, staffing};
use std::{fs, path::Path};
use support::Test;

// One process only manages agents. Its writer must still enforce the
// declared relationship when the other process assigns the first ticket.
#[test]
fn child() -> Test {
    support::run(participant)
}

async fn participant(db: Database, dir: &Path, role: &str) -> Test {
    let roster = db
        .named_table::<Agent>("leavers")?
        .related(db.named_table::<Ticket>("new_assignments")?, staffing()?)?;
    let key = dir.join("owner");
    if role == "create" {
        roster.ensure().await?;
        let app = App::builder().store(roster.into_tables().0).build()?;
        let owner = app
            .scope(
                new!(Agent {
                    name: "Sam".into(),
                    capacity: 1
                })
                .save(),
            )
            .await??;
        fs::write(key, owner.id.to_string())?;
        return Ok(());
    }

    let id: AgentId = fs::read_to_string(key)?.parse()?;
    let (agents, tickets) = roster.into_tables();
    if role == "observe" {
        let app = App::builder().store(agents).store(tickets).build()?;
        let owner = app.scope(Agent::get(id)).await??;
        let rows = app.scope(Ticket::records().all()).await??;
        if support::winner(dir)? == "north" {
            assert!(owner.is_none() && rows.is_empty());
        } else {
            assert_eq!(owner.unwrap().id, id);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].assignee, Some(id));
        }
        return Ok(());
    }

    let result = if role == "north" {
        let app = App::builder().store(agents).build()?;
        let row = app.scope(Agent::get(id).require()).await??;
        support::ready(dir, role)?;
        app.scope(row.delete()).await?.map_err(|e| e.reason)
    } else {
        let app = App::builder().store(tickets).build()?;
        let draft = new!(Ticket {
            subject: "First assignment".into(),
            assigned: true,
            assignee: Some(id),
            reporter: None
        });
        support::ready(dir, role)?;
        app.scope(draft.save())
            .await?
            .map(drop)
            .map_err(|e| e.reason)
    };
    assert!(
        matches!(result, Ok(()) | Err(Error::Conflict | Error::Rejected(_))),
        "{result:?}"
    );
    support::report(dir, role, result.is_ok())?;
    Ok(())
}
