#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{App, ScopeError, prelude::*};
use kor_data::{
    Database, Databases, Error, Manage, Placement, Record, Store, Stores, manage, source,
};
use std::sync::Arc;

type Test = Result<(), Box<dyn std::error::Error>>;
const EAST: Store = Store::named("east");
const WEST: Store = Store::named("west");

struct Allocation(Store);

impl Allocation {
    fn source(&self) -> &Store {
        &self.0
    }
}

#[entity]
struct Task {
    id: i64,
    title: String,
}

#[test]
fn named_bindings_can_rely_on_allocation_alone() -> Test {
    let dir = p1_relational::scratch()?;
    let db = kor_data_sqlite::sqlite(dir.path().join("tasks.sqlite"));
    let east = Arc::new(db.named_table::<Task>("east")?);
    let west = Arc::new(db.named_table::<Task>("west")?);
    let stores = || Stores::new().at(EAST, east.clone()).at(WEST, west.clone());
    assert!(App::builder().stores(stores()).build().is_err());
    let app = App::builder()
        .stores(stores())
        .with(source(Allocation::source))
        .build()?;
    let fixed = App::builder()
        .with(source(Allocation::source))
        .store_shared(east.clone())
        .build()?;
    block_on(async {
        east.ensure().await?;
        west.ensure().await?;
        for store in [EAST, WEST] {
            let task = Task {
                id: 1,
                title: store.name().into(),
            };
            app.scope(task.save()).with(Allocation(store)).await??;
        }
        for store in [WEST, EAST] {
            let task = app
                .scope(Task::require(1))
                .with(Allocation(store.clone()))
                .with(store.clone())
                .await??;
            assert_eq!(task.title, store.name());
        }
        assert_eq!(fixed.scope(Task::require(1)).await??.title, "east");
        assert!(matches!(
            app.scope(Task::find(1)).with(EAST).await?,
            Err(Error::Scope(ScopeError::Missing { .. }))
        ));
        assert!(matches!(
            app.scope(Task::find(1))
                .with(Allocation(EAST))
                .with(WEST)
                .await?,
            Err(Error::StoreDenied)
        ));
        assert!(matches!(
            app.scope(Task::find(1))
                .with(Allocation(Store::named("missing")))
                .await?,
            Err(Error::UnknownStore(_))
        ));
        Ok(())
    })
}

#[test]
fn configured_locations_require_consistent_allocation_before_opening() -> Test {
    #[entity]
    struct Restricted {
        id: i64,
    }
    let dir = p1_relational::scratch()?;
    let database = |name: Store| {
        let path = dir.path().join(name.name());
        Database::new("sqlite", path.to_string_lossy())
            .named(name)
            .create_if_missing()
    };
    let host = || -> Result<_, Box<dyn std::error::Error>> {
        Ok(kor::app!(
            using = [
                manage::<Task>(),
                manage::<Restricted>().place(|_| Placement::Require(WEST)),
            ]
        )?
        .with(source(Allocation::source))
        .with(database(EAST))
        .with(database(WEST)))
    };
    assert!(host()?.with(source(Allocation::source)).build().is_err());
    let app = host()?.build()?;
    let db = app.run(|db: &Databases| db.clone())?;
    let foreign = host()?.build()?.run(|db: &Databases| db.clone())?;
    foreign.retire(WEST)?;
    block_on(async {
        assert!(matches!(
            app.scope(Restricted::find(1))
                .with(Allocation(EAST))
                .await?,
            Err(Error::StoreDenied)
        ));
        assert!(matches!(
            app.scope(db.at(EAST).make_available::<Task>())
                .with(Allocation(WEST))
                .await?,
            Err(Error::StoreDenied)
        ));
        assert!(dir.path().read_dir()?.next().is_none());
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
            app.scope(Task::find(1))
                .with(Allocation(WEST))
                .await??
                .is_none()
        );
        assert!(dir.path().join("west").is_file());
        assert!(!dir.path().join("east").exists());
        Ok(())
    })
}
