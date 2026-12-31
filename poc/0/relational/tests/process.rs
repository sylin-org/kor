#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

mod support;

use kor::prelude::*;
use kor_data::{Error, Manage, Record};
use kor_data_relational::Database;
use p1_domain::{Todo, TodoId};
use std::{fs, path::Path};
use support::Test;

#[test]
fn child() -> Test {
    support::run(participant)
}

async fn participant(db: Database, dir: &Path, role: &str) -> Test {
    let table = db.named_table::<Todo>("process_items")?;
    if role == "create" {
        table.ensure().await?;
    }
    let app = kor::App::builder().store(table).build()?;
    app.scope(async {
        let key = dir.join("id");
        if role == "create" {
            let draft = new!(Todo {
                title: "Draft".into(),
                done: false
            });
            let saved = draft.save().await?;
            fs::write(key, saved.id.0.to_string())?;
            return Test::Ok(());
        }

        let id = TodoId(linqr::Uuid::parse_str(&fs::read_to_string(key)?).unwrap());
        let mut todo = Todo::require(id).await?;
        assert_eq!(todo.id, id);
        if role == "observe" {
            assert_eq!(todo.title, support::winner(dir)?);
            assert!(todo.done);
            return Ok(());
        }

        // Neither editor may write until both have loaded the original row.
        assert_eq!(todo.title, "Draft");
        assert!(!todo.done);
        support::ready(dir, role)?;
        todo.title = role.into();
        todo.done = true;
        match todo.save().await {
            Ok(()) => support::report(dir, role, true)?,
            Err(Error::Conflict) => {
                support::report(dir, role, false)?;
                assert!(matches!(todo.save().await, Err(Error::Conflict)));
            }
            Err(error) => return Err(error.into()),
        }
        assert_eq!(todo.id, id);
        assert_eq!(todo.title, role);
        assert!(todo.done);
        Ok(())
    })
    .await??;
    Ok(())
}
