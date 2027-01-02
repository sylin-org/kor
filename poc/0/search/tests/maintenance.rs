#![forbid(unsafe_code)]

use futures_executor::block_on;
use futures_lite::future::yield_now;
use kor::{App, prelude::*};
use kor_ai::{Embed, Vector};
use kor_data::{Container, Manage, Record, while_matching};
use kor_data_relational::Error as SqlError;
use linqr::{Under, guard::Permit};
use p1_domain::{Todo, TodoId};
use p1_relational::{scratch, sqlite};
use std::{
    env,
    future::poll_fn,
    path::Path,
    process::Command,
    sync::{Arc, Mutex},
    task::Poll,
};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn work() -> kor_data::Reaction<Todo> {
    while_matching("warm", Todo::pending())
}

// The host owns a dedicated binding and keeps its administrative outbox
// private. A delayed key only suggests which permitted text to read again.
// No result is published under that key or the revision seen by the reader.
async fn warm(engine: &search::Engine, key: TodoId, permit: &Permit<'_, Todo>) -> Test<bool> {
    let title = Todo::records()
        .under(permit)
        .under(&Todo::pending())
        .query(|todo| todo.id == key)
        .select(|todo| todo.title)
        .first()
        .await?;
    let Some(title) = title else {
        return Ok(false);
    };
    engine.point(&title).await?;
    Ok(true)
}

#[derive(Clone, Default)]
struct Model(Arc<Mutex<Vec<String>>>);

impl Embed for Model {
    async fn embed<const N: usize>(&self, text: &str) -> Result<Vector<N>, kor_ai::Error> {
        {
            let mut calls = self.0.lock().unwrap();
            calls.push(text.to_owned());
            if calls.len() == 1 {
                return Err(kor_ai::Error::Unavailable);
            }
        }
        // Pause after the model has received the input.
        yield_now().await;
        Ok(Vector::new([1.; N]))
    }
}

#[test]
fn warm_after_restart() -> Test {
    if let Some(dir) = env::var_os("KOR_SEARCH_WRITER_DIR") {
        return block_on(async {
            // The writer process has no model and starts no worker.
            let table = sqlite(Path::new(&dir)).table::<Todo>()?.with(work())?;
            table.ensure().await?;
            let app = App::builder().store(table).build()?;
            let draft = new!(Todo {
                title: "Draft".into(),
                done: false
            });
            app.scope(draft.save()).await??;
            Ok(())
        });
    }

    let dir = scratch()?;
    let writer = Command::new(env::current_exe()?)
        .args(["--exact", "warm_after_restart"])
        .env("KOR_SEARCH_WRITER_DIR", dir.path())
        .status()?;
    assert!(writer.success());
    block_on(resume(dir.path()))?;
    dir.close()?;
    Ok(())
}

async fn resume(dir: &Path) -> Test {
    let db = sqlite(dir);
    let table = db.table::<Todo>()?.with(work())?;
    table.ensure().await?;
    let queue = table.outbox()?;
    let first = queue.pending().await?;
    let [job] = first.as_slice() else {
        panic!("expected one committed request after restart")
    };
    assert_eq!(job.name, "warm");
    let id = job.key;

    // Removing the worker is fine. Removing the installed writer obligation
    // requires a migration even if the application uses the same model.
    let plain = db.table::<Todo>()?;
    assert_eq!(plain.ensure().await, Err(SqlError::Schema));
    let without = App::builder().store(plain).build()?;
    let edit = Todo {
        id,
        title: "Unpublished".into(),
        done: true,
    };
    let refused = without.scope(edit.save()).await?.err().unwrap();
    assert!(
        matches!(refused.reason, kor_data::Error::Provider(e) if e.downcast_ref() == Some(&SqlError::Schema))
    );
    assert_eq!(queue.pending().await?, first);

    let app = App::builder().store(table).build()?;
    app.scope(async {
        let mut todo = Todo::get(id).require().await?;
        assert_eq!(todo.title, "Draft");
        todo.title = "Pack".into();
        todo.save().await?;
        let latest = queue.pending().await?;
        assert_eq!(latest.len(), 1);
        assert_eq!(latest[0].key, id);
        assert!(latest[0].revision > job.revision);

        let model = Model::default();
        let engine = search::using::<3>(model.clone()).memoize(8);
        let revoked = Permit::from(Todo::rule(|t| t.id != id));
        let allowed = Permit::from(Todo::rule(|t| t.id == id));
        assert!(!warm(&engine, job.key, &revoked).await?);
        assert!(model.0.lock().unwrap().is_empty());

        let failure = warm(&engine, job.key, &allowed).await.unwrap_err();
        assert_eq!(failure.downcast_ref(), Some(&kor_ai::Error::Unavailable));
        assert_eq!(queue.pending().await?, latest);
        assert!(warm(&engine, job.key, &allowed).await?);
        engine.point("Pack").await?;
        assert_eq!(*model.0.lock().unwrap(), ["Pack", "Pack"]);
        // Success leaves the request intact. Another scan still needs
        // authorization even when the text would already be cached.
        assert_eq!(queue.pending().await?, latest);
        assert!(!warm(&engine, id, &revoked).await?);

        todo.done = true;
        todo.save().await?;
        assert!(queue.pending().await?.is_empty());
        assert!(!warm(&engine, id, &allowed).await?);

        todo.done = false;
        todo.title = "Ship".into();
        todo.save().await?;
        assert_eq!(queue.pending().await?.len(), 1);
        let mut warming = std::pin::pin!(warm(&engine, id, &allowed));
        poll_fn(|cx| {
            assert!(warming.as_mut().poll(cx).is_pending());
            if model.0.lock().unwrap().last().is_some_and(|s| s == "Ship") {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        })
        .await;
        todo.delete().await?;
        assert!(queue.pending().await?.is_empty());
        assert!(warming.await?);
        assert!(!warm(&engine, id, &allowed).await?);
        // Retirement cannot recall an input already sent. Even after deletion
        // the engine can reuse its point for someone supplying the same text.
        engine.point("Ship").await?;
        assert_eq!(*model.0.lock().unwrap(), ["Pack", "Pack", "Ship"]);
        Test::Ok(())
    })
    .await?
}

#[test]
fn scoped_layout_refuses_the_outbox_before_opening_sqlite() -> Test {
    let dir = scratch()?;
    let db = sqlite(dir.path());
    let scoped = App::builder()
        .manage::<Todo>()
        .with(Container::<Todo>::discriminator("account", || {
            Ok("East".into())
        }))
        .build()?;
    let table = db.table::<Todo>()?.with(work())?;
    assert_eq!(
        block_on(scoped.scope(table.ensure()))?,
        Err(SqlError::Unsupported)
    );
    assert!(!dir.path().join("records.sqlite").exists());
    // The same account declaration by itself is supported.
    block_on(scoped.scope(db.table::<Todo>()?.ensure()))??;
    dir.close()?;
    Ok(())
}

#[test]
fn adding_a_reaction_to_existing_data_needs_migration() -> Test {
    let dir = scratch()?;
    block_on(async {
        let db = sqlite(dir.path());
        let plain = db.table::<Todo>()?;
        plain.ensure().await?;
        let app = App::builder().store(plain).build()?;
        let task = new!(Todo {
            title: "Existing".into(),
            done: false
        });
        let mut saved = app.scope(task.save()).await??;

        let requested = db.table::<Todo>()?.with(work())?;
        assert_eq!(requested.ensure().await, Err(SqlError::Schema));
        saved.title = "Still editable".into();
        app.scope(saved.save()).await??;
        let native = rusqlite::Connection::open(dir.path().join("records.sqlite"))?;
        let count: i64 = native.query_row(
            "SELECT count(*) FROM sqlite_schema WHERE name GLOB '__kor_work_*'",
            [],
            |row| row.get(0),
        )?;
        assert_eq!(count, 0);
        Test::Ok(())
    })?;
    dir.close()?;
    Ok(())
}
