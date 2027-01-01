// The parent opens no database. Each child builds its own app.
use futures_executor::block_on;
use kor_data_relational::Database;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use std::{env, fs, io, thread};

pub type Test = Result<(), Box<dyn std::error::Error>>;

pub fn run(participant: impl AsyncFnOnce(Database, &Path, &str) -> Test) -> Test {
    if let Some(dir) = env::var_os("KOR_PROCESS_DIR") {
        let dir = PathBuf::from(dir);
        let db = match env::var("KOR_PROCESS_ENGINE")?.as_str() {
            #[cfg(feature = "sqlite")]
            "sqlite" => p1_relational::sqlite(&dir),
            #[cfg(feature = "postgres")]
            "postgres" => p1_relational::postgres(),
            _ => panic!("unknown test database"),
        };
        let role = env::var("KOR_PROCESS_ROLE")?;
        block_on(participant(db, &dir, &role))?;
        if role == "observe" {
            fs::write(dir.join("observed"), [])?;
        }
        return Ok(());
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

fn wait_for(marker: PathBuf) -> io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !marker.try_exists()? {
        assert!(Instant::now() < deadline, "missing marker {marker:?}");
        thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

pub fn peer(role: &str) -> &'static str {
    match role {
        "north" => "south",
        "south" => "north",
        _ => panic!("unexpected writer"),
    }
}

pub fn ready(dir: &Path, role: &str) -> io::Result<()> {
    fs::write(dir.join(format!("{role}.read")), [])?;
    wait_for(dir.join(format!("{}.read", peer(role))))
}

// Only retry after the other writer has finished its first save.
pub fn report(dir: &Path, role: &str, saved: bool) -> io::Result<()> {
    fs::write(dir.join(role), if saved { "saved" } else { "refused" })?;
    if !saved {
        wait_for(dir.join(peer(role)))?;
    }
    Ok(())
}

pub fn winner(dir: &Path) -> io::Result<&'static str> {
    let north = fs::read_to_string(dir.join("north"))?;
    let south = fs::read_to_string(dir.join("south"))?;
    match (north.as_str(), south.as_str()) {
        ("saved", "refused") => Ok("north"),
        ("refused", "saved") => Ok("south"),
        outcomes => panic!("expected one durable winner, got {outcomes:?}"),
    }
}
