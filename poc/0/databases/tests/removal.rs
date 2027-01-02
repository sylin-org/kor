#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{App, Module, prelude::*};
use kor_data::{Error, Manage, Record, Store, Stores};
use kor_data_relational::{Column, Error as SqlError, Session, Value};
use kor_data_sqlite::sqlite;
use p1_archive::{Archive, InspectArchive, archive};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::{env, fs, process};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
const HOME: Store = Store::named("home");
const COLD: Store = Store::named("cold");

#[entity]
#[derive(Debug, PartialEq)]
struct Todo {
    id: i64,
    // The owner never reuses a generation for this key, even on recreation.
    generation: i64,
    completed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Read,
    InsertCold(i64, i64),
    RemoveLiveSource(i64, i64),
}
use Step::*;

// The owner supplies a private host with two fixed files and an append-only
// destination. Each effect has a separate commit. Stop at the first error.
struct Job {
    app: App,
    lose_reply: Arc<Mutex<Option<Store>>>,
}

impl Job {
    async fn move_completed_incrementally(
        &self,
        mut confirmed: impl AsyncFnMut(Step),
    ) -> Result<(), (Step, Error)> {
        self.app
            .scope(async {
                let mut rows = Todo::query(|t| t.completed).order_by(|t| t.id).stream();
                while let Some(row) = rows.next().await.map_err(|e| (Read, e.into()))? {
                    let insert = InsertCold(row.id, row.generation);
                    let remove = RemoveLiveSource(row.id, row.generation);
                    row.insert()
                        .with(COLD)
                        .await
                        .map_err(|e| (insert, e.reason))?;
                    confirmed(insert).await;
                    // This job promises to remove only the generation it copied.
                    kor_data::transaction(async {
                        let current = Todo::get(row.id).await?.ok_or(Error::Conflict)?;
                        if current.generation != row.generation {
                            return Err(Error::Conflict);
                        }
                        current.delete().await?;
                        Ok(())
                    })
                    .await
                    .map_err(|reason| (remove, reason))?;
                    confirmed(remove).await;
                }
                Ok(())
            })
            .with(HOME)
            .await
            .map_err(|e| (Read, Error::Scope(e)))?
    }
}

// Fault injection below the relational family. Lose the reply only after
// SQLite commits, so another process can observe the actual outcome.
struct Replies {
    session: Box<dyn Session>,
    store: Store,
    lose: Arc<Mutex<Option<Store>>>,
}

impl Session for Replies {
    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, SqlError> {
        let n = self.session.execute(sql, params)?;
        if sql == "COMMIT"
            && self
                .lose
                .lock()
                .unwrap()
                .take_if(|s| *s == self.store)
                .is_some()
        {
            return Err(SqlError::Driver("lost reply"));
        }
        Ok(n)
    }
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, SqlError> {
        self.session.query(sql, params)
    }
    fn scan(
        &mut self,
        sql: &str,
        params: &[Value],
        emit: &mut dyn FnMut(Vec<Value>) -> bool,
    ) -> Result<(), SqlError> {
        self.session.scan(sql, params, emit)
    }
    fn columns(&mut self, table: &str) -> Result<Vec<Column>, SqlError> {
        self.session.columns(table)
    }
    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, SqlError> {
        self.session.unique_keys(table)
    }
}

async fn open(dir: &Path, retention: Module) -> Test<Job> {
    let home = dir.join("home.sqlite");
    let cold = dir.join("cold.sqlite");
    if same_file::is_same_file(&home, &cold)? {
        return Err(Error::Incompatible.into());
    }
    // A reader can still hold its snapshot when the first removal commits.
    let mode = sqlite(&home)
        .run(|s| s.query("PRAGMA journal_mode=WAL", &[]))
        .await?;
    assert_eq!(mode, [vec![Value::Text("wal".into())]]);
    let lose_reply = Arc::new(Mutex::new(None));
    let table = |file, store: Store| {
        let lose = lose_reply.clone();
        sqlite(file)
            .wrap_sessions(move |session| Replies {
                session,
                store: store.clone(),
                lose: lose.clone(),
            })
            .named_table::<Todo>("todos")
            .map(Arc::new)
    };
    let source = table(home, HOME)?;
    let destination = table(cold, COLD)?;
    let app = App::builder()
        .stores(
            Stores::new()
                .at(HOME, source.clone())
                .at(COLD, destination.clone())
                .prefer(HOME),
        )
        .with(retention)
        .build()?;
    app.scope(source.ensure_managed()).await??;
    app.scope(destination.ensure_managed()).await??;
    Ok(Job { app, lose_reply })
}

fn todo(id: i64, generation: i64) -> Todo {
    Todo {
        id,
        generation,
        completed: true,
    }
}

async fn seed(dir: &Path, retention: Module) -> Test<Job> {
    for file in ["home.sqlite", "cold.sqlite"] {
        fs::File::create_new(dir.join(file))?;
    }
    let job = open(dir, retention).await?;
    job.app.scope(todo(1, 10).insert()).await??;
    Ok(job)
}

#[test]
fn different_store_names_do_not_authorize_aliases() -> Test {
    let dir = p1_relational::scratch()?;
    let source = dir.path().join("home.sqlite");
    fs::File::create_new(&source)?;
    fs::hard_link(&source, dir.path().join("cold.sqlite"))?;
    let refused = block_on(open(dir.path(), Module::new())).err().unwrap();
    assert!(matches!(
        refused.downcast_ref::<Error>(),
        Some(Error::Incompatible)
    ));
    assert_eq!(fs::metadata(source)?.len(), 0);
    Ok(())
}

#[test]
fn keep_unselected_and_unconfirmed_rows() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(async {
        let job = seed(dir.path(), Module::new()).await?;
        let draft = Todo {
            completed: false,
            ..todo(2, 20)
        };
        job.app
            .scope(async {
                draft.insert().await?;
                for id in 3..=12 {
                    todo(id, id * 10).insert().await?;
                }
                todo(3, 29).insert().with(COLD).await?;
                Test::Ok(())
            })
            .await??;
        let mut effects = Vec::new();
        let stopped = job
            .move_completed_incrementally(async |step| effects.push(step))
            .await;
        assert!(
            matches!(stopped, Err((InsertCold(3, 30), Error::Conflict))),
            "{stopped:?}"
        );
        assert_eq!(effects, [InsertCold(1, 10), RemoveLiveSource(1, 10)]);
        job.app
            .scope(async {
                assert!(Todo::get(1).await?.is_none());
                assert_eq!(Todo::get(2).require().await?, draft);
                for id in 3..=12 {
                    assert_eq!(Todo::get(id).require().await?, todo(id, id * 10));
                }
                assert_eq!(
                    COLD.scope(Todo::query(|t| t.id > 0).order_by(|t| t.id).all())
                        .await??,
                    [todo(1, 10), todo(3, 29)]
                );
                Test::Ok(())
            })
            .await?
    })
}

#[test]
fn finishing_a_scan_does_not_clear_the_source() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(async {
        let job = seed(dir.path(), Module::new()).await?;
        job.app
            .scope(
                Todo {
                    completed: false,
                    ..todo(2, 20)
                }
                .insert(),
            )
            .await??;
        job.app.scope(todo(3, 30).insert()).await??;
        let mut effects = Vec::new();
        job.move_completed_incrementally(async |step| {
            effects.push(step);
            if step == InsertCold(1, 10) {
                todo(4, 40).insert().await.unwrap();
            }
        })
        .await
        .unwrap();
        assert_eq!(
            effects,
            [
                InsertCold(1, 10),
                RemoveLiveSource(1, 10),
                InsertCold(3, 30),
                RemoveLiveSource(3, 30)
            ]
        );
        for (file, ids) in [("home.sqlite", [2, 4]), ("cold.sqlite", [1, 3])] {
            let rows = sqlite(dir.path().join(file))
                .run(|s| s.query("SELECT id, generation FROM todos ORDER BY id", &[]))
                .await?;
            assert_eq!(
                rows,
                ids.map(|id| vec![Value::I64(id), Value::I64(id * 10)])
            );
        }
        Test::Ok(())
    })
}

#[test]
fn never_delete_an_edit_or_a_recreated_key() -> Test {
    for recreate in [false, true] {
        let dir = p1_relational::scratch()?;
        block_on(async {
            let job = seed(dir.path(), Module::new()).await?;
            let stopped = job
                .move_completed_incrementally(async |step| {
                    assert_eq!(step, InsertCold(1, 10));
                    if recreate {
                        todo(1, 10).delete().await.unwrap();
                        todo(1, 11).insert().await.unwrap();
                    } else {
                        Todo {
                            completed: false,
                            ..todo(1, 11)
                        }
                        .save()
                        .await
                        .unwrap();
                    }
                })
                .await;
            assert!(
                matches!(stopped, Err((RemoveLiveSource(1, 10), Error::Conflict))),
                "{stopped:?}"
            );
            assert_eq!(
                job.app.scope(Todo::get(1).require()).await??,
                Todo {
                    completed: recreate,
                    ..todo(1, 11)
                }
            );
            assert_eq!(
                job.app.scope(Todo::get(1).require()).with(COLD).await??,
                todo(1, 10)
            );
            Test::Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn removal_obeys_retention_even_when_enumeration_finishes() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(async {
        let job = seed(dir.path(), archive::<Todo>()).await?;
        let mut effects = Vec::new();
        job.move_completed_incrementally(async |step| effects.push(step))
            .await
            .unwrap();
        assert_eq!(effects, [InsertCold(1, 10), RemoveLiveSource(1, 10)]);
        assert!(job.app.scope(Todo::get(1)).await??.is_none());
        assert_eq!(
            job.app
                .scope(Todo::archived().find(1))
                .with(InspectArchive)
                .await??,
            Some(todo(1, 10))
        );
        assert_eq!(
            job.app.scope(Todo::get(1).require()).with(COLD).await??,
            todo(1, 10)
        );
        Test::Ok(())
    })
}

#[test]
fn a_refused_removal_leaves_two_copies() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(async {
        let job = seed(dir.path(), Module::new()).await?;
        sqlite(dir.path().join("home.sqlite"))
            .run(|s| {
                s.execute(
                    "CREATE TRIGGER hold BEFORE DELETE ON todos
                     BEGIN SELECT RAISE(ABORT, 'hold'); END",
                    &[],
                )
            })
            .await?;
        let mut effects = Vec::new();
        let stopped = job
            .move_completed_incrementally(async |step| effects.push(step))
            .await;
        assert!(
            matches!(stopped, Err((RemoveLiveSource(1, 10), Error::InvalidValue))),
            "{stopped:?}"
        );
        assert_eq!(effects, [InsertCold(1, 10)]);
        for store in [HOME, COLD] {
            assert_eq!(
                job.app.scope(Todo::get(1).require()).with(store).await??,
                todo(1, 10)
            );
        }
        Test::Ok(())
    })
}

#[test]
fn lost_commit_replies_are_never_counted() -> Test {
    for store in [HOME, COLD] {
        let dir = p1_relational::scratch()?;
        block_on(async {
            let job = seed(dir.path(), Module::new()).await?;
            *job.lose_reply.lock().unwrap() = Some(store.clone());
            let mut effects = Vec::new();
            let stopped = job
                .move_completed_incrementally(async |step| effects.push(step))
                .await;
            let expected = if store == HOME {
                RemoveLiveSource(1, 10)
            } else {
                InsertCold(1, 10)
            };
            assert!(
                matches!(stopped, Err((step, Error::UnknownCommit)) if step == expected),
                "{stopped:?}"
            );
            assert_eq!(
                effects,
                if store == HOME {
                    vec![InsertCold(1, 10)]
                } else {
                    vec![]
                }
            );
            assert_eq!(
                job.app.scope(Todo::get(1).require()).with(COLD).await??,
                todo(1, 10)
            );
            assert_eq!(
                job.app.scope(Todo::get(1)).await??,
                (store == COLD).then(|| todo(1, 10))
            );
            Test::Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn cancellation_after_confirmation_stops_before_removal() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(async {
        let job = seed(dir.path(), Module::new()).await?;
        let reached = std::cell::Cell::new(false);
        {
            let mut work = Box::pin(job.move_completed_incrementally(async |step| {
                assert_eq!(step, InsertCold(1, 10));
                reached.set(true);
                std::future::pending().await
            }));
            std::future::poll_fn(|cx| {
                assert!(work.as_mut().poll(cx).is_pending());
                if reached.get() {
                    std::task::Poll::Ready(())
                } else {
                    std::task::Poll::Pending
                }
            })
            .await;
        }
        for store in [HOME, COLD] {
            assert_eq!(
                job.app.scope(Todo::get(1).require()).with(store).await??,
                todo(1, 10)
            );
        }
        Test::Ok(())
    })
}

#[test]
fn restart_after_insert_requires_reconciliation() -> Test {
    if let Some(dir) = env::var_os("KOR_REMOVAL_DIR") {
        let job = block_on(seed(Path::new(&dir), Module::new()))?;
        block_on(job.move_completed_incrementally(async |step| {
            assert_eq!(step, InsertCold(1, 10));
            process::exit(17);
        }))
        .unwrap();
        panic!("missed interruption");
    }
    let dir = p1_relational::scratch()?;
    let status = process::Command::new(env::current_exe()?)
        .args(["--exact", "restart_after_insert_requires_reconciliation"])
        .env("KOR_REMOVAL_DIR", dir.path())
        .status()?;
    assert_eq!(status.code(), Some(17));
    block_on(async {
        let job = open(dir.path(), Module::new()).await?;
        let stopped = job
            .move_completed_incrementally(async |_| panic!("acknowledged a retry"))
            .await;
        assert!(
            matches!(stopped, Err((InsertCold(1, 10), Error::Conflict))),
            "{stopped:?}"
        );
        for store in [HOME, COLD] {
            assert_eq!(
                job.app.scope(Todo::get(1).require()).with(store).await??,
                todo(1, 10)
            );
        }
        Test::Ok(())
    })
}
