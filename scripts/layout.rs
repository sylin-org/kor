#![forbid(unsafe_code)]
//! Built only by check_layout.py in an instrumented workspace.

use futures_executor::block_on;
use kor::{Scope, prelude::*};
use kor_data::{
    Database, Databases, Error, Manage, RENDERS, Record, Store, manage, partition, prefix, resource,
};
use stats_alloc::{INSTRUMENTED_SYSTEM, Region, StatsAlloc};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Barrier};
use std::time::Instant;

#[global_allocator]
static ALLOCATOR: &StatsAlloc<std::alloc::System> = &INSTRUMENTED_SYSTEM;
static READS: AtomicUsize = AtomicUsize::new(0);
const FILE: Store = Store::named("sqlite");
const SERVER: Store = Store::named("mongodb");
type Test = Result<(), Box<dyn std::error::Error>>;

#[entity]
#[linqr(note("kor.data", "name", "data.schedule.todo"))]
struct Todo {
    id: i64,
    value: i64,
}

struct Project(Option<&'static str>);
struct Language;

fn measure(label: &str, n: usize, mut operation: impl FnMut() -> Test) -> Test {
    let start = Instant::now();
    let region = Region::new(ALLOCATOR);
    for _ in 0..n {
        operation()?;
    }
    let stats = region.change();
    println!(
        "{label} n={n} elapsed={:?} allocations={} reallocations={} bytes={}",
        start.elapsed(),
        stats.allocations,
        stats.reallocations,
        stats.bytes_allocated
    );
    Ok(())
}

async fn exercise(db: &Databases, store: Store, name: &str, opens: &AtomicUsize) -> Test {
    let location = db.at(store);
    let preflight = || {
        std::hint::black_box(resource::<Todo>()?);
        Ok(())
    };
    Scope::current()?
        .carry(async {
            measure("first", 1, preflight)?;
            measure("warm", 100_000, preflight)
        })
        .with(Project(Some("probe")))
        .await??;
    assert_eq!(opens.load(Relaxed), 0);
    // Start the five writes with two unseen layouts.
    let start = RENDERS.load(Relaxed);
    let initial = READS.load(Relaxed);
    let save = |value| Todo { id: 1, value }.save();
    let first = save(1);
    assert_eq!(
        first.explain()?.resource.unwrap().name.as_deref(),
        Some(name)
    );
    let read = Todo::query(|t| t.id == 1);
    assert_eq!(
        read.explain()?.resource.unwrap().name.as_deref(),
        Some(name)
    );
    assert_eq!(opens.load(Relaxed), 0);
    first.await?;
    Scope::current()?.carry(save(2)).with(Language).await??;
    partition("cold")
        .scope(async {
            save(3).await?;
            save(4).await?;
            Test::Ok(())
        })
        .await??;
    save(5).await?;
    let saves = RENDERS.load(Relaxed) - start;
    assert_eq!(
        READS.load(Relaxed) - initial,
        1,
        "repeated project resolution"
    );
    println!(
        "{name} five saves: readers={} renders={saves} opens={}",
        READS.load(Relaxed) - initial,
        opens.load(Relaxed)
    );
    assert_eq!(resource::<Todo>()?.name.as_deref(), Some(name));
    location.make_available::<Todo>().await?;
    location.verify::<Todo>().await?;
    assert_eq!(Todo::get(1).require().await?.value, 5);
    assert_eq!(partition("cold").scope(Todo::get(1).require()).await??.value, 4);
    let total = RENDERS.load(Relaxed) - start;
    println!(
        "including administration and reads: renders={total} opens={}",
        opens.load(Relaxed)
    );
    assert_eq!((saves, total), (2, 2));
    assert_eq!(READS.load(Relaxed) - initial, 1);
    // An invalid local choice cannot inherit the already warm parent.
    let result = Scope::current()?
        .carry(async { resource::<Todo>() })
        .with(Project(Some("")))
        .await?;
    assert!(matches!(result, Err(Error::InvalidValue)));
    assert_eq!(resource::<Todo>()?.name.as_deref(), Some(name));
    assert_eq!(
        READS.load(Relaxed) - initial,
        2,
        "only the replacement project needs resolution"
    );
    Ok(())
}

fn main() -> Test {
    let app = kor::app!(using = [manage::<Todo>()])?
        .with(Database::new("sqlite", "file.sqlite").create_if_missing())
        .with(
            Database::new("mongodb", std::env::var("KOR_TEST_MONGODB")?)
                .database("layout")
                .create_if_missing(),
        )
        .default_store(FILE)
        .with(prefix(|v: &Project| {
            READS.fetch_add(1, Relaxed);
            v.0
        }))
        .build()?;
    let db = app.run(|db: &Databases| db.clone())?;
    let empty = kor::App::builder().build()?;
    for (label, host) in [("empty-scope", &empty), ("scope", &app)] {
        measure(label, 100_000, || {
            drop(std::hint::black_box(host.scope(async {}).with(Language)));
            Ok(())
        })?;
    }
    assert_eq!(READS.load(Relaxed), 0);
    for (store, name, opens) in [
        (FILE, "north_todo", &kor_data_sqlite::OPENS),
        (SERVER, "north#data.schedule.todo", &kor_data_mongodb::OPENS),
    ] {
        db.set_default(store.clone())?;
        block_on(
            app.scope(exercise(&db, store, name, opens))
                .with(Project(Some("north"))),
        )??;
    }

    db.set_default(FILE)?;
    // Both attempts reach SQLite's identifier length check. Failed binding
    // must leave the slot retryable and must never open the file.
    let opens = kor_data_sqlite::OPENS.load(Relaxed);
    let start = RENDERS.load(Relaxed);
    for _ in 0..2 {
        let result = block_on(
            app.scope(partition("p".repeat(70)).scope(async { resource::<Todo>() }))
                .with(Project(None)),
        )??;
        assert!(matches!(result, Err(Error::Provider(error))
            if matches!(error.downcast_ref(), Some(kor_data_relational::Error::Schema))));
    }
    assert_eq!(RENDERS.load(Relaxed), start + 2);
    assert_eq!(kor_data_sqlite::OPENS.load(Relaxed), opens);
    let select = |project| {
        block_on(
            app.scope(async { resource::<Todo>() })
                .with(Project(project)),
        )
        .unwrap()
        .unwrap()
        .name
        .unwrap()
    };
    let before = RENDERS.load(Relaxed);
    assert_eq!(&*select(Some("north")), "north_todo");
    assert_eq!(RENDERS.load(Relaxed), before);
    let ready = Barrier::new(8);
    std::thread::scope(|threads| {
        for _ in 0..8 {
            threads.spawn(|| {
                ready.wait();
                assert_eq!(&*select(Some("south")), "south_todo");
            });
        }
    });
    assert_eq!(RENDERS.load(Relaxed), before + 1);
    assert_eq!(&*select(None), "todo");
    assert_eq!(RENDERS.load(Relaxed), before + 2);
    let opens = kor_data_sqlite::OPENS.load(Relaxed);
    let names = block_on(
        app.scope(async {
            let mut names = Vec::new();
            for i in 0..1000 {
                let r = partition(i.to_string())
                    .scope(async { resource::<Todo>() })
                    .await??;
                names.push(Arc::downgrade(&r.name.unwrap()));
            }
            Ok::<_, Box<dyn std::error::Error>>(names)
        })
        .with(Project(None)),
    )??;
    let retained = || names.iter().filter(|name| name.strong_count() > 0).count();
    assert_eq!(RENDERS.load(Relaxed), before + 1002);
    assert_eq!(kor_data_sqlite::OPENS.load(Relaxed), opens);
    println!(
        "partition names retained before retirement: {}/{}",
        retained(),
        names.len()
    );
    db.retire(FILE)?;
    assert_eq!(retained(), 0);
    let retired = block_on(app.scope(async { resource::<Todo>() }).with(Project(None)))?;
    assert!(matches!(retired, Err(Error::UnknownStore(store)) if store == FILE));
    Ok(())
}
