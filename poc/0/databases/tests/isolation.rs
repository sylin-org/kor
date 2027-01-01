#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{App, Deployment, Module, Scope, ScopeError, Setting, SettingSource, prelude::*};
use kor_data::{Container, Database, Error, Record, Store, manage, resource, source};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[entity]
struct Note {
    id: i64,
    text: String,
}

#[entity]
struct Override {
    id: String,
    value: String,
}

const KEY: &str = "print.dpi";
const DPI: Setting<u16> = Setting::new(KEY, 72);
const SQLITE: Store = Store::named("sqlite");

async fn settings() -> Result<Deployment, Error> {
    let mut values = BTreeMap::new();
    if let Some(entry) = Override::find(KEY.to_owned()).await? {
        values.insert(entry.id, entry.value);
    }
    Ok(values.into())
}

// The solution supplies this only after authorizing the current session.
struct Grant(&'static str, Store);
const NORTH: Grant = Grant("north", SQLITE);

fn workspaces() -> Module {
    let workspace = || Ok(Scope::get::<Grant>()?.0.to_owned());
    Module::new()
        .with(source(|grant: &Grant| &grant.1))
        .with(Container::<Note>::discriminator("workspace", workspace))
        .with(Container::<Override>::discriminator("workspace", workspace))
}

struct Encoder(fn(u16) -> [u8; 2]);

fn host(database: Database, contributions: Module) -> Test<App> {
    Ok(kor::app!(using = [manage::<Note>(), manage::<Override>()])?
        .with(database)
        .with(contributions)
        .build()?)
}

fn sqlite(path: &Path) -> Database {
    Database::new("sqlite", path.to_string_lossy())
}

async fn populate(text: &str, dpi: u16) -> Test {
    assert_eq!(
        DPI.resolve(&settings().await?)?.source,
        SettingSource::Convention
    );
    Note {
        id: 7,
        text: text.into(),
    }
    .insert()
    .await?;
    Override {
        id: KEY.into(),
        value: dpi.to_string(),
    }
    .insert()
    .await?;
    Ok(())
}

fn names() -> Test {
    assert_eq!(resource::<Note>()?.name.as_deref(), Some("notes"));
    assert_eq!(resource::<Override>()?.name.as_deref(), Some("overrides"));
    Ok(())
}

async fn check(text: &str, dpi: u16) -> Test {
    names()?;
    assert_eq!(Note::require(7).await?.text, text);
    let resolved = DPI.resolve(&settings().await?)?;
    assert!(matches!(resolved.source, SettingSource::Deployment { .. }));
    assert_eq!(resolved.value, dpi);
    Ok(())
}

fn incompatible<T>(result: Result<T, Error>) {
    let error = result.err().expect("opened a foreign database");
    // On first use with creation rights the provisioner wraps the open failure.
    let mut cause: &(dyn std::error::Error + 'static) = &error;
    while let Some(inner) = cause.source() {
        cause = inner;
    }
    assert!(
        matches!(cause.downcast_ref::<Error>(), Some(Error::Incompatible)),
        "{error:?}"
    );
}

async fn refused() -> Test {
    // A passive mapping is available even when the native open must fail.
    names()?;
    incompatible(Note::find(7).await);
    incompatible(settings().await);
    let edit = Note {
        id: 7,
        text: "replacement".into(),
    };
    incompatible(edit.save().await.map_err(|e| e.reason));
    Ok(())
}

async fn run(home: &Path, phase: &str) -> Test {
    let ordinary = home.join("ordinary.sqlite");
    let assigned = home.join("assigned.sqlite");
    let dedicated = |owner| sqlite(&assigned).dedicated_to("workspace", owner);
    match phase {
        "populate" => {
            let plain = host(sqlite(&ordinary).create_if_missing(), Module::new())?;
            plain.scope(populate("ordinary", 96)).await??;
            kor_data_sqlite::sqlite(&assigned)
                .dedicate("workspace", "north")
                .await?;
            let app = host(
                dedicated("north").create_if_missing(),
                workspaces().with(Encoder(u16::to_be_bytes)),
            )?;
            app.scope(populate("private", 300)).with(NORTH).await??;
            app.scope(check("private", 300)).with(NORTH).await??;
            assert_eq!(app.run(|codec: &Encoder| (codec.0)(300))?, [1, 44]);
        }
        "without-encoder" => {
            let app = host(dedicated("north").create_if_missing(), workspaces())?;
            assert!(app.of::<Encoder>().providers().is_empty());
            app.scope(check("private", 300)).with(NORTH).await??;
        }
        "omit" => {
            let plain = host(sqlite(&ordinary), Module::new())?;
            plain.scope(check("ordinary", 96)).await??;
            // The contributor and the owner's declaration both disappeared.
            // Even an ordinary default with creation rights cannot adopt this file.
            let fallback = host(sqlite(&assigned).create_if_missing(), Module::new())?;
            fallback.scope(refused()).await??;
            let other = host(dedicated("south"), workspaces())?;
            other
                .scope(refused())
                .with(Grant("south", SQLITE))
                .await??;
            // A matching declaration and grant cannot claim an unassigned file.
            let missing = host(
                sqlite(&ordinary).dedicated_to("workspace", "north"),
                workspaces(),
            )?;
            missing.scope(refused()).with(NORTH).await??;
        }
        "restore" => {
            let app = host(dedicated("north"), workspaces())?;
            app.scope(check("private", 300)).with(NORTH).await??;
            // Reusing the binding cannot carry the earlier session's authority.
            assert!(matches!(
                app.scope(Note::find(7)).with(SQLITE).await?,
                Err(Error::Scope(ScopeError::Missing { .. }))
            ));
            assert!(matches!(
                app.scope(settings()).await?,
                Err(Error::Scope(ScopeError::Missing { .. }))
            ));
            assert!(matches!(
                app.scope(settings()).with(Grant("south", SQLITE)).await?,
                Err(Error::StoreDenied)
            ));
        }
        _ => unreachable!(),
    }
    Ok(())
}

#[test]
fn ownership_survives_restart() -> Test {
    if let Some(home) = env::var_os("KOR_ISOLATION_HOME") {
        let home = PathBuf::from(home);
        let phase = env::var("KOR_ISOLATION_PHASE")?;
        block_on(run(&home, &phase))?;
        fs::write(home.join(phase), [])?;
        return Ok(());
    }
    let home = p1_relational::scratch()?;
    let restart = |phase: &str| -> Test {
        let status = Command::new(env::current_exe()?)
            .args(["--exact", "ownership_survives_restart", "--nocapture"])
            .env("KOR_ISOLATION_HOME", home.path())
            .env("KOR_ISOLATION_PHASE", phase)
            .status()?;
        assert!(
            status.success() && home.path().join(phase).is_file(),
            "{phase}"
        );
        Ok(())
    };
    let files = || -> Test<_> {
        Ok([
            fs::read(home.path().join("ordinary.sqlite"))?,
            fs::read(home.path().join("assigned.sqlite"))?,
        ])
    };
    restart("populate")?;
    let original = files()?;
    for phase in ["without-encoder", "omit", "restore"] {
        restart(phase)?;
        assert!(files()? == original, "{phase} rewrote a database");
    }
    home.close()?;
    Ok(())
}
