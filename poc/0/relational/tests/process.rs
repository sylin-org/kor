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
            fs::write(key, saved.id.to_string())?;
            fs::write(dir.join("copy"), TodoId::fresh().to_string())?;
            return Test::Ok(());
        }

        let id: Id<Todo> = fs::read_to_string(key)?.parse()?;
        let copy: Id<Todo> = fs::read_to_string(dir.join("copy"))?.parse()?;
        let mut todo = Todo::get(id).require().await?;
        assert_eq!(todo.id, id);
        assert_eq!(todo.title, "Draft");
        assert!(!todo.done);
        if role == "observe" {
            let inserted = support::winner(dir)?;
            let saved = Todo::get(copy).require().await?;
            assert_eq!(saved.title, support::peer(inserted));
            assert!(saved.done);
            assert_eq!(Todo::records().count().await?, 2);
            return Ok(());
        }

        // Both editors read the same draft before trying to create its copy.
        assert!(Todo::get(copy).await?.is_none());
        support::ready(dir, role)?;
        todo.id = copy;
        todo.title = role.into();
        todo.done = true;
        match todo.insert().await {
            Ok(_) => support::report(dir, role, true)?,
            Err(refused) => {
                assert!(matches!(refused.reason, Error::Conflict));
                support::report(dir, role, false)?;
                let retry = refused.proposal.insert().await.err().unwrap();
                assert!(matches!(retry.reason, Error::Conflict));
                assert_eq!(Todo::get(copy).require().await?.title, support::peer(role));
                // The same proposal can replace the copy with an ordinary save.
                retry.proposal.save().await?;
            }
        }
        assert_eq!(todo.id, copy);
        assert_eq!(todo.title, role);
        assert!(todo.done);
        Ok(())
    })
    .await??;
    Ok(())
}
