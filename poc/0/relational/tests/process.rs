#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

// The parent opens no database. Each invocation of this same test executable
// builds its own app, using a scratch directory only to coordinate the race.
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

use futures_executor::block_on;
use kor::prelude::*;
use kor_data::{Error, Manage, Record};
use p1_domain::{Todo, TodoId};

type Test = Result<(), Box<dyn std::error::Error>>;

#[test]
fn child() -> Test {
    if let Some(dir) = env::var_os("KOR_PROCESS_DIR") {
        return block_on(participant(PathBuf::from(dir)));
    }
    #[cfg(feature = "sqlite")]
    race("sqlite")?;
    #[cfg(feature = "postgres")]
    race("postgres")?;
    Ok(())
}

fn race(engine: &str) -> Test {
    let dir = p1_relational::scratch()?;
    let launch = |role: &str| {
        let mut child = Command::new(env::current_exe().unwrap())
            .args(["--exact", "child", "--nocapture"])
            .env("KOR_PROCESS_DIR", dir.path())
            .env("KOR_PROCESS_ENGINE", engine)
            .env("KOR_PROCESS_ROLE", role)
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert!(status.success(), "{engine} {role} exited with {status}");
                return;
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                child.wait().unwrap();
                panic!("{engine} {role} timed out");
            }
            thread::sleep(Duration::from_millis(10));
        }
    };
    launch("create");
    thread::scope(|s| {
        s.spawn(|| launch("north"));
        s.spawn(|| launch("south"));
    });
    launch("observe");
    // A misspelled --exact filter would make a subprocess pass with zero tests.
    assert!(dir.path().join("observed").try_exists()?);
    dir.close()?;
    Ok(())
}

fn wait_for(marker: PathBuf) -> Test {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !marker.try_exists()? {
        assert!(Instant::now() < deadline, "missing marker {marker:?}");
        thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

async fn participant(dir: PathBuf) -> Test {
    let db = match env::var("KOR_PROCESS_ENGINE")?.as_str() {
        #[cfg(feature = "sqlite")]
        "sqlite" => p1_relational::sqlite(&dir),
        #[cfg(feature = "postgres")]
        "postgres" => p1_relational::postgres(),
        _ => panic!("unknown test database"),
    };
    let role = env::var("KOR_PROCESS_ROLE")?;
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
            let north = fs::read_to_string(dir.join("north"))?;
            let south = fs::read_to_string(dir.join("south"))?;
            let winner = match (north.as_str(), south.as_str()) {
                ("saved", "conflict") => "north",
                ("conflict", "saved") => "south",
                outcomes => panic!("expected one durable winner, got {outcomes:?}"),
            };
            assert_eq!(todo.title, winner);
            assert!(todo.done);
            fs::write(dir.join("observed"), [])?;
            return Ok(());
        }

        // Neither editor may write until both have loaded the original row.
        assert_eq!(todo.title, "Draft");
        assert!(!todo.done);
        let peer = match role.as_str() {
            "north" => "south",
            "south" => "north",
            _ => panic!("unexpected editor"),
        };
        fs::write(dir.join(format!("{role}.read")), [])?;
        wait_for(dir.join(format!("{peer}.read")))?;

        todo.title = role.clone();
        todo.done = true;
        let outcome = match todo.save().await {
            Ok(()) => "saved",
            Err(Error::Conflict) => "conflict",
            Err(error) => return Err(error.into()),
        };
        fs::write(dir.join(&role), outcome)?;
        if outcome == "conflict" {
            // Once the other transaction has finished, only the stale observation remains.
            wait_for(dir.join(peer))?;
            assert!(matches!(todo.save().await, Err(Error::Conflict)));
        }
        assert_eq!(todo.id, id);
        assert_eq!(todo.title, role);
        assert!(todo.done);
        Ok(())
    })
    .await??;
    Ok(())
}
