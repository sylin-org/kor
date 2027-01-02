#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{App, Deployment, prelude::*};
use kor_data::{DATABASE, Database, Databases, Error, Manage, Record, Store, Stores, manage};
use std::sync::Arc;

type Test = Result<(), Box<dyn std::error::Error>>;
const EAST: Store = Store::named("east");
const WEST: Store = Store::named("west");

struct Allocation(Store);

fn choice() -> kor::SettingOverride {
    DATABASE.from(|a: &Allocation| Some(a.0.clone()))
}

#[entity]
struct Task {
    id: i64,
    title: String,
}

#[test]
fn explicit_store_overrides_session_and_session_overrides_deployment() -> Test {
    let dir = p1_relational::scratch()?;
    let db = kor_data_sqlite::sqlite(dir.path().join("tasks.sqlite"));
    let east = Arc::new(db.named_table::<Task>("east")?);
    let west = Arc::new(db.named_table::<Task>("west")?);
    let stores = || Stores::new().at(EAST, east.clone()).at(WEST, west.clone());
    let undecided = App::builder().stores(stores()).build()?;
    let app = App::builder()
        .stores(stores())
        .deployment(Deployment::from(std::collections::BTreeMap::from([(
            "data.database.store".to_owned(),
            "east".to_owned(),
        )])))
        .with(choice())
        .build()?;
    let fixed = App::builder().store_shared(east.clone()).build()?;
    let second = App::builder().store_shared(west.clone()).build()?;
    block_on(async {
        east.ensure().await?;
        west.ensure().await?;
        for (host, store) in [(&fixed, EAST), (&second, WEST)] {
            let task = Task {
                id: 1,
                title: store.name().into(),
            };
            host.scope(task.save()).await??;
        }
        assert!(matches!(
            undecided.scope(Task::get(1)).await?,
            Err(Error::AmbiguousStore)
        ));
        assert_eq!(
            undecided
                .scope(Task::get(1).require())
                .with(WEST)
                .await??
                .title,
            "west"
        );
        assert_eq!(
            app.scope(Task::get(1).require()).await??.title,
            "east",
            "deployment choice was lost"
        );
        assert_eq!(
            app.scope(Task::get(1).require())
                .with(Allocation(WEST))
                .await??
                .title,
            "west",
            "session did not replace deployment"
        );
        assert_eq!(
            app.scope(Task::get(1).require())
                .with(Allocation(WEST))
                .with(EAST)
                .await??
                .title,
            "east",
            "operation did not replace session"
        );
        assert_eq!(fixed.scope(Task::get(1).require()).await??.title, "east");
        assert!(matches!(
            app.scope(Task::get(1))
                .with(Allocation(Store::named("missing")))
                .await?,
            Err(Error::UnknownStore(_))
        ));
        Ok(())
    })
}

#[test]
fn catalog_addresses_are_explicit_and_local_to_the_host() -> Test {
    let dir = p1_relational::scratch()?;
    let database = |name: Store| {
        let path = dir.path().join(name.name());
        Database::new("sqlite", path.to_string_lossy())
            .named(name)
            .create_if_missing()
    };
    let host = || -> Result<_, Box<dyn std::error::Error>> {
        Ok(kor::app!(using = [manage::<Task>()])?
            .with(choice())
            .with(database(EAST))
            .with(database(WEST)))
    };
    assert!(host()?.with(choice()).build().is_err());
    let app = host()?.build()?;
    let db = app.run(|db: &Databases| db.clone())?;
    let foreign = host()?.build()?.run(|db: &Databases| db.clone())?;
    foreign.retire(WEST)?;
    block_on(async {
        assert!(dir.path().read_dir()?.next().is_none());
        app.scope(db.at(EAST).make_available::<Task>())
            .with(Allocation(WEST))
            .await??;
        assert!(dir.path().join("east").is_file());
        assert!(!dir.path().join("west").exists());
        // A different public handle can neither verify nor replace this host's inventory.
        assert!(matches!(
            app.scope(foreign.at(EAST).verify::<Task>())
                .with(Allocation(EAST))
                .await?,
            Err(Error::Incompatible)
        ));
        app.scope(db.at(WEST).make_available::<Task>())
            .with(foreign)
            .with(Allocation(WEST))
            .await??;
        assert!(
            app.scope(Task::get(1))
                .with(Allocation(WEST))
                .await??
                .is_none()
        );
        assert!(dir.path().join("west").is_file());

        Ok(())
    })
}
