#![forbid(unsafe_code)]

// This consumer only needs the resolved resource, without a dependency on
// the author of the data or on a particular session/tenancy implementation.
use futures_executor::block_on;
use kor::{App, CompositionError, Module, ScopeError, prelude::*};
use kor_data::{
    Database, Databases, Error, Position, Record, ResourcePart, Store, manage, partition, prefix,
    resource, suffix,
};
use std::sync::Arc;

type Test = Result<(), Box<dyn std::error::Error>>;

#[entity]
#[linqr(note("kor.data", "name", "data.schedule.todo"))]
struct Todo {
    id: i64,
    title: String,
}

#[entity]
#[linqr(note("kor.data", "name", "other.todo"))]
struct Other {
    id: i64,
    title: String,
}

#[entity]
#[linqr(note("relational", "table", "TODO"))]
struct CaseAlias {
    id: i64,
    title: String,
}

struct Environment(&'static str);
struct Project(Option<&'static str>);
struct Edition(Option<&'static str>);

fn environment() -> ResourcePart {
    prefix(50, |v: &Environment| Some(v.0))
}
fn project() -> ResourcePart {
    prefix(999, |v: &Project| v.0)
}
fn edition() -> ResourcePart {
    suffix(999, |v: &Edition| v.0)
}

#[test]
fn ordering_is_local_to_a_position_and_ambiguity_is_rejected_before_use() -> Test {
    let scratch = p1_relational::scratch()?;
    let file = scratch.path().join("order.sqlite");
    for reverse in [false, true] {
        let mut declarations = [environment(), project(), edition()];
        if reverse {
            declarations.reverse();
        }
        let setup = Module::new().with_all(declarations).local(project());
        let app = kor::app!(using = [manage::<Todo>()])?
            .with(setup)
            .with(Database::new("sqlite", file.to_string_lossy().into_owned()).create_if_missing())
            .build()?;
        // Installed inventory includes a local offer. The effective mapping cannot see it.
        let subject = app.of::<ResourcePart>();
        let offers = subject.providers();
        assert_eq!(offers.len(), 4);
        assert_eq!(
            offers
                .query(|c| c.visibility == kor::Visibility::Local)
                .count()?,
            1
        );
        let edges = subject.consumers();
        let visible = edges.iter().find(|edge| edge.all).unwrap();
        assert_eq!(visible.providers.len(), 3);
        assert!(app.edges().contains(visible));
        // We have supplied none of the three required scoped facts yet.
        assert!(!file.exists());
        let first = block_on(
            app.scope(partition("archive").scope(async { resource::<Todo>() }))
                .with(Project(Some("north")))
                .with(Environment("stage"))
                .with(Edition(Some("small"))),
        )???;
        assert_eq!(first.provider, "sqlite");
        assert_eq!(
            first.name.as_deref(),
            Some("north_stage_todo_archive__small")
        );
        let shape = &first.partition;
        assert_eq!(shape.resource_name(), Some("data.schedule.todo"));
        assert_eq!(shape.path(), ["archive"]);
        // An outside family can supply its own separator.
        assert_eq!(
            shape.identifier("todo", false, '-')?,
            "north-stage-todo-archive--small"
        );
        let parts = shape.name_parts();
        assert_eq!(
            parts
                .iter()
                .map(|p| (p.value.as_str(), p.priority))
                .collect::<Vec<_>>(),
            [("north", 999), ("stage", 50), ("small", 999)]
        );
        assert_eq!(parts[0].position, Position::Prefix);
        assert_eq!(parts[2].position, Position::Suffix);
        for part in parts {
            assert!(visible.providers.contains(&part.id));
            assert!(offers.iter().any(|offer| offer.id == Some(part.id)));
        }
        // Resolving the layout for another consumer never provisions storage.
        assert!(!file.exists());
    }
    let conflict = kor::app!(using = [manage::<Todo>()])?
        .with(project())
        .with(project())
        .build();
    assert!(
        matches!(conflict,Err(CompositionError::Assembly{source,..}) if matches!(source.downcast_ref::<Error>(),Some(Error::ResourceConflict(..))))
    );
    Ok(())
}

#[test]
fn native_names_cannot_erase_distinct_coordinates() -> Test {
    let scratch = p1_relational::scratch()?;
    let file = scratch.path().join("names.sqlite");
    let app = kor::app!(using = [manage::<Todo>(), manage::<Other>(), manage::<CaseAlias>()])?
        .with(project())
        .with(edition())
        .with(Database::new("sqlite", file.to_string_lossy().into_owned()).create_if_missing())
        .build()?;
    let db = app.run(|db: &Databases| db.clone())?;
    let todo = Todo {
        id: 1,
        title: "keep".into(),
    };
    block_on(async {
        app.scope(async {
            let shape = resource::<Todo>()?;
            assert_eq!(shape.name.as_deref(), Some("todo"));
            todo.save().await?;
            assert!(matches!(Other::find(1).await, Err(Error::NameCollision)));
            assert!(matches!(
                CaseAlias::find(1).await,
                Err(Error::NameCollision)
            ));
            assert!(matches!(
                db.at(Store::named("sqlite")).verify::<Other>().await,
                Err(Error::NameCollision)
            ));
            assert_eq!(Todo::require(1).await?.title, "keep");
            Test::Ok(())
        })
        .with(Project(None))
        .with(Edition(None))
        .await??;
        for (before, after) in [
            (Project(Some("A")), Edition(None)),
            (Project(None), Edition(Some("k_b_x41"))),
            (Project(Some("todo")), Edition(None)),
        ] {
            app.scope(todo.insert()).with(before).with(after).await??;
        }
        let run = async {
            partition("todo").scope(todo.insert()).await??;
            partition("cold_storage").scope(todo.insert()).await??;
            partition("cold")
                .scope(partition("storage").scope(todo.insert()))
                .await???;
            Test::Ok(())
        };
        app.scope(run)
            .with(Project(None))
            .with(Edition(None))
            .await??;
        Test::Ok(())
    })
}

#[test]
fn removal_eliminates_the_fact_requirement_and_unrelated_context_reuses_the_binding() -> Test {
    let scratch = p1_relational::scratch()?;
    let file = scratch.path().join("removed.sqlite");
    let setup = || -> Result<_, Box<dyn std::error::Error>> {
        Ok(kor::app!(using = [manage::<Todo>()])?
            .with(Database::new("sqlite", file.to_string_lossy().into_owned()).create_if_missing()))
    };
    let a = setup()?.with(project()).build()?;
    let b = setup()?.build()?;
    let todo = Todo {
        id: 1,
        title: "north only".into(),
    };
    block_on(async {
        assert!(matches!(
            a.scope(async { resource::<Todo>() }).await?,
            Err(Error::Scope(ScopeError::Missing { .. }))
        ));
        a.scope(todo.save()).with(Project(Some("north"))).await??;
        assert!(b.scope(Todo::find(1)).await??.is_none());
        async fn get(app: &App, project: Option<&'static str>, unrelated: i32) -> Arc<str> {
            app.scope(async { resource::<Todo>() })
                .with(Project(project))
                .with(unrelated)
                .await
                .unwrap()
                .unwrap()
                .name
                .unwrap()
        }
        let first = get(&a, Some("north"), 1).await;
        assert!(Arc::ptr_eq(&first, &get(&a, Some("north"), 2).await));
        assert!(!Arc::ptr_eq(&first, &get(&a, Some("south"), 1).await));
        assert!(!Arc::ptr_eq(&first, &get(&b, Some("north"), 1).await));
        assert_eq!(
            a.scope(Todo::require(1))
                .with(Project(Some("north")))
                .await??
                .title,
            "north only"
        );
        Test::Ok(())
    })
}

#[test]
fn reuse_the_binding_but_explain_the_current_contributor() -> Test {
    let scratch = p1_relational::scratch()?;
    let file = scratch.path().join("explain.sqlite");
    let app = kor::app!(using = [manage::<Todo>()])?
        .with_named("project", project())?
        .with_named("edition", prefix(200, |e: &Edition| e.0))?
        .with(Database::new("sqlite", file.to_string_lossy().into_owned()))
        .build()?;
    let get = || async { resource::<Todo>() };
    let (first, second) = block_on(async {
        let first = app
            .scope(get())
            .with(Project(Some("north")))
            .with(Edition(None))
            .await??;
        let second = app
            .scope(get())
            .with(Project(None))
            .with(Edition(Some("north")))
            .await??;
        Ok::<_, Box<dyn std::error::Error>>((first, second))
    })?;
    assert!(Arc::ptr_eq(
        first.name.as_ref().unwrap(),
        second.name.as_ref().unwrap()
    ));
    let inventory = app.capabilities();
    for (use_site, owner) in [(&first, "project"), (&second, "edition")] {
        let [part] = use_site.partition.name_parts() else {
            panic!("one active prefix")
        };
        assert_eq!(inventory[part.id].name.as_deref(), Some(owner));
    }
    assert!(!file.exists());
    Ok(())
}

#[test]
fn a_prefix_reader_can_observe_a_live_fact_or_accept_a_snapshot() -> Test {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

    enum Region {
        Live(Arc<AtomicBool>),
        Snapshot(bool),
        Invalid,
    }
    let dir = p1_relational::scratch()?;
    let path = dir.path().join("regions.sqlite");
    let app = kor::app!(using = [manage::<Todo>()])?
        .with(Database::new("sqlite", path.to_string_lossy().into_owned()).create_if_missing())
        .with(prefix(1, |region: &Region| {
            let north = match region {
                Region::Live(setting) => setting.load(Relaxed),
                Region::Snapshot(value) => *value,
                Region::Invalid => return Some(""),
            };
            Some(if north { "north" } else { "south" })
        }))
        .build()?;
    let setting = Arc::new(AtomicBool::new(true));
    let todo = |title: &str| Todo {
        id: 1,
        title: title.into(),
    };
    block_on(
        app.scope(async {
            todo("north").save().await?;
            let refused = kor::Scope::current()?
                .carry(todo("wrong").save())
                .with(Region::Invalid)
                .await?;
            assert!(matches!(
                refused,
                Err(kor_data::Refused {
                    reason: Error::InvalidValue,
                    ..
                })
            ));
            let snapshot = Region::Snapshot(setting.load(Relaxed));
            setting.store(false, Relaxed);
            todo("south").save().await?;
            let old = kor::Scope::current()?
                .carry(Todo::require(1))
                .with(snapshot)
                .await??;
            assert_eq!(old.title, "north");
            assert_eq!(Todo::require(1).await?.title, "south");
            Test::Ok(())
        })
        .with(Region::Live(setting.clone())),
    )?
}

#[test]
#[ignore = "local timing probe, no latency assertion"]
fn measure_repeated_resolution() -> Test {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    use std::time::Instant;
    let scratch = p1_relational::scratch()?;
    let file = scratch.path().join("probe.sqlite");
    for contributed in [false, true] {
        let mut builder = kor::app!(using = [manage::<Todo>()])?
            .with(Database::new("sqlite", file.to_string_lossy().into_owned()));
        if contributed {
            builder = builder.with(prefix(999, |reads: &AtomicUsize| {
                reads.fetch_add(1, Relaxed);
                Some("north")
            }));
        }
        let app = builder.build()?;
        block_on(
            app.scope(async {
                let reads = kor::Scope::get::<AtomicUsize>()?;
                let first = resource::<Todo>()?;
                reads.store(0, Relaxed);
                const N: usize = 100_000;
                let start = Instant::now();
                for _ in 0..N {
                    let next = std::hint::black_box(resource::<Todo>()?);
                    assert!(Arc::ptr_eq(
                        first.name.as_ref().unwrap(),
                        next.name.as_ref().unwrap()
                    ));
                }
                let elapsed = start.elapsed();
                assert_eq!(reads.load(Relaxed), if contributed { N } else { 0 });
                eprintln!("{N} resolutions, prefix={contributed}, {elapsed:?}");
                Test::Ok(())
            })
            .with(AtomicUsize::new(0)),
        )??;
        assert!(!file.exists());
    }
    Ok(())
}
