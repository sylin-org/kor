#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{App, Deployment, Module, Setting, SettingSource, prelude::*};
use kor_data::{Database, Databases, Error, Record, manage, resource};
use p1_allocation::{INHERIT, example::*, sign_in, tenancy};
use std::{collections::BTreeMap, env, fs, process::Command};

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

async fn settings() -> Result<Deployment, Error> {
    let mut values = BTreeMap::new();
    if let Some(entry) = Override::find(KEY.to_owned()).await? {
        values.insert(entry.id, entry.value);
    }
    Ok(values.into())
}

fn host(contributions: Module) -> Test<App> {
    Ok(kor::app!(using = [manage::<Note>(), manage::<Override>()])?
        .with(contributions)
        .build()?)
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

async fn run(phase: &str) -> Test {
    let shared = || sign_in("CompanyA", INHERIT, INHERIT, BASELINE, authorized);
    let private = || sign_in("CompanyC", COMPANY_C, PREMIUM, BASELINE, authorized);
    match phase {
        "plain" => {
            let app = host(Module::new())?;
            assert!(!std::path::Path::new("TenancyApp.sqlite").exists());
            app.scope(populate("ordinary", 96)).await??;
        }
        "installed" => {
            let app = host(tenancy())?;
            app.scope(check("ordinary", 96)).await??;
            let db = app.run(|db: &Databases| db.clone())?;
            db.add(
                Database::new("sqlite", "shared.sqlite")
                    .named(SHARED)
                    .create_if_missing(),
            )?;
            db.add(
                Database::new("sqlite", "private.sqlite")
                    .named(PRIVATE)
                    .create_if_missing(),
            )?;
            app.scope(populate("shared", 150)).with(shared()?).await??;
            app.scope(populate("private", 300))
                .with(private()?)
                .await??;
            app.scope(check("private", 300)).with(private()?).await??;
            app.scope(check("ordinary", 96)).await??;
            db.retire(PRIVATE)?;
            assert!(matches!(app.scope(Note::find(7)).with(private()?).await?,
                Err(Error::UnknownStore(name)) if name == PRIVATE));
            app.scope(check("ordinary", 96)).await??;
        }
        "removed" => {
            host(Module::new())?.scope(check("ordinary", 96)).await??;
            let explicit = kor::app!(using = [manage::<Note>(), manage::<Override>()])?
                .with(Database::new("sqlite", "private.sqlite"))
                .build()?;
            explicit.scope(check("private", 300)).await??;
        }
        "restored" => {
            let app = host(tenancy())?;
            app.run(|db: &Databases| {
                db.add(Database::new("sqlite", "shared.sqlite").named(SHARED))
            })??;
            assert_eq!(
                app.scope(Note::require(7)).with(shared()?).await??.text,
                "shared"
            );
            app.scope(check("ordinary", 96)).await??;
        }
        _ => unreachable!(),
    }
    Ok(())
}

#[test]
fn configuration_follows_the_session_across_restarts() -> Test {
    if let Ok(phase) = env::var("KOR_ISOLATION_PHASE") {
        block_on(run(&phase))?;
        fs::write(phase, [])?;
        return Ok(());
    }
    let home = p1_relational::scratch()?;
    let binary = home
        .path()
        .join(format!("TenancyApp{}", env::consts::EXE_SUFFIX));
    fs::copy(env::current_exe()?, &binary)?;
    let restart = |phase: &str| -> Test {
        let status = Command::new(&binary)
            .args([
                "--exact",
                "configuration_follows_the_session_across_restarts",
                "--nocapture",
            ])
            .env("KOR_ISOLATION_PHASE", phase)
            .current_dir(home.path())
            .status()?;
        assert!(
            status.success() && home.path().join(phase).is_file(),
            "{phase}"
        );
        Ok(())
    };
    restart("plain")?;
    let baseline = fs::read(home.path().join("TenancyApp.sqlite"))?;
    restart("installed")?;
    let shared = fs::read(home.path().join("shared.sqlite"))?;
    let private = fs::read(home.path().join("private.sqlite"))?;
    for phase in ["removed", "restored"] {
        restart(phase)?;
        assert!(baseline == fs::read(home.path().join("TenancyApp.sqlite"))?);
        assert!(shared == fs::read(home.path().join("shared.sqlite"))?);
        assert!(private == fs::read(home.path().join("private.sqlite"))?);
    }
    home.close()?;
    Ok(())
}
