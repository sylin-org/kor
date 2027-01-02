#![forbid(unsafe_code)]

// This consumer only needs the resolved resource, without a dependency on
// the author of the data or on a particular session/tenancy implementation.
use futures_executor::block_on;
use kor::{CompositionError, Module, prelude::*};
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
    prefix(|v: &Environment| Some(v.0))
}
fn project() -> ResourcePart {
    prefix(|v: &Project| v.0).outer()
}
fn edition() -> ResourcePart {
    suffix(|v: &Edition| v.0)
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
        let inputs = subject.requirements();
        assert_eq!(inputs.len(), 3, "only assembled readers require facts");
        assert!(
            inputs
                .iter()
                .all(|edge| edge.scoped && edge.candidates.is_empty())
        );
        assert_eq!(app.of::<Project>().consumers().len(), 1);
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
                .map(|p| (p.value.as_str(), p.position))
                .collect::<Vec<_>>(),
            [
                ("north", Position::OuterPrefix),
                ("stage", Position::Prefix),
                ("small", Position::Suffix)
            ]
        );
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
            assert!(matches!(Other::get(1).await, Err(Error::NameCollision)));
            assert!(matches!(CaseAlias::get(1).await, Err(Error::NameCollision)));
            assert!(matches!(
                db.at(Store::named("sqlite")).verify::<Other>().await,
                Err(Error::NameCollision)
            ));
            assert_eq!(Todo::get(1).require().await?.title, "keep");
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
fn removing_the_prefix_restores_the_ordinary_collection() -> Test {
    let scratch = p1_relational::scratch()?;
    let file = scratch.path().join("removed.sqlite");
    let setup = || -> Result<_, Box<dyn std::error::Error>> {
        Ok(kor::app!(using = [manage::<Todo>()])?
            .with(Database::new("sqlite", file.to_string_lossy().into_owned()).create_if_missing()))
    };
    let scoped = setup()?.with(project()).build()?;
    let plain = setup()?.build()?;
    let north = || Project(Some("north"));
    block_on(async {
        let mut todo = Todo {
            id: 1,
            title: "ordinary".into(),
        };
        plain.scope(todo.save()).await??;
        todo.title = "north only".into();
        scoped.scope(todo.save()).with(north()).await??;
        assert_eq!(
            scoped.scope(Todo::get(1).require()).await??.title,
            "ordinary"
        );
        assert_eq!(
            plain
                .scope(Todo::get(1).require())
                .with(north())
                .await??
                .title,
            "ordinary"
        );
        assert!(
            scoped
                .scope(Todo::get(1))
                .with(Project(Some("south")))
                .await??
                .is_none()
        );
        for unrelated in [1, 2] {
            assert_eq!(
                scoped
                    .scope(Todo::get(1).require())
                    .with(north())
                    .with(unrelated)
                    .await??
                    .title,
                "north only"
            );
        }
        Test::Ok(())
    })
}

#[test]
fn equal_names_still_explain_the_current_contributor() -> Test {
    let scratch = p1_relational::scratch()?;
    let file = scratch.path().join("explain.sqlite");
    let app = kor::app!(using = [manage::<Todo>()])?
        .with_named("project", project())?
        .with_named("edition", prefix(|e: &Edition| e.0))?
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
    assert_eq!(first.name, second.name);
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
        .with(
            prefix(|region: &Region| {
                let north = match region {
                    Region::Live(setting) => setting.load(Relaxed),
                    Region::Snapshot(value) => *value,
                    Region::Invalid => return Some(""),
                };
                Some(if north { "north" } else { "south" })
            })
            .live(),
        )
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
                .carry(Todo::get(1).require())
                .with(snapshot)
                .await??;
            assert_eq!(old.title, "north");
            assert_eq!(Todo::get(1).require().await?.title, "south");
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
    const N: usize = 100_000;
    let reader = prefix(|reads: &AtomicUsize| {
        reads.fetch_add(1, Relaxed);
        Some("north")
    });
    for (mode, contribution, expected) in [
        ("absent", None, 0),
        ("snapshot", Some(reader.clone()), 1),
        ("live", Some(reader.live()), N + 1),
    ] {
        let mut builder = kor::app!(using = [manage::<Todo>()])?
            .with(Database::new("sqlite", file.to_string_lossy()));
        if let Some(part) = contribution {
            builder = builder.with(part);
        }
        let app = builder.build()?;
        block_on(
            app.scope(async {
                let reads = kor::Scope::get::<AtomicUsize>()?;
                let first = resource::<Todo>()?;
                assert_eq!(reads.load(Relaxed), usize::from(expected != 0));
                let start = Instant::now();
                for _ in 0..N {
                    let next = std::hint::black_box(resource::<Todo>()?);
                    assert_eq!(first.name, next.name);
                }
                let elapsed = start.elapsed();
                assert_eq!(reads.load(Relaxed), expected);
                eprintln!("{N} resolutions, prefix={mode}, {elapsed:?}");
                Test::Ok(())
            })
            .with(AtomicUsize::new(0)),
        )??;
        assert!(!file.exists());
    }
    Ok(())
}

#[test]
fn explaining_borrows_the_request_and_never_reserves_a_database() -> Test {
    use kor_data::{Action, QueryChoice, WriteQuery, provider::Intent};

    let dir = p1_relational::scratch()?;
    let file = dir.path().join("explanation.sqlite");
    let app = kor::app!(using = [manage::<Todo>()])?
        .with(Database::new("sqlite", file.to_string_lossy()).create_if_missing())
        .with(project())
        .build()?;
    let write = Todo {
        id: 9,
        title: "secret".into(),
    }
    .save()
    .with(partition("cold"));
    let query = Todo::query(|t| t.title == "secret");
    let keys = Todo::get([9]);
    assert!(Todo::get(Vec::<i64>::new()).explain()?.is_none());
    block_on(
        app.scope(async {
            let plan = write.explain()?;
            assert!(!format!("{plan:?}").contains("secret"));
            assert!(matches!(
                plan.action,
                Action::Write {
                    intent: Intent::Replace,
                    retained: false
                }
            ));
            assert_eq!(
                plan.resource.unwrap().name.as_deref(),
                Some("north_todo_cold")
            );
            assert_eq!(plan.reactions.unwrap().len(), 0);
            assert_eq!(plan.rules, 0);
            let read = query.explain()?;
            assert!(!format!("{read:?}").contains("secret"));
            assert_eq!(read.resource.unwrap().name.as_deref(), Some("north_todo"));
            assert_eq!(
                keys.explain()?.unwrap().resource.unwrap().name.as_deref(),
                Some("north_todo")
            );
            let copied = Todo::query(|t| t.id > 0).with(partition("cold"));
            assert_eq!(
                copied.explain()?.resource.unwrap().name.as_deref(),
                Some("north_todo_cold")
            );
            assert_eq!(
                copied.save().explain()?.resource.unwrap().name.as_deref(),
                Some("north_todo")
            );
            assert!(!file.exists());
            Test::Ok(())
        })
        .with(Project(Some("north"))),
    )??;

    let refused = block_on(app.scope(write).with(Project(Some(""))))?
        .err()
        .expect("new scope must be checked");
    assert!(matches!(refused.reason, Error::InvalidValue));
    assert!(!file.exists());
    block_on(
        app.scope(async {
            refused.proposal.save().with(partition("cold")).await?;
            assert!(query.all().await?.is_empty());
            let rows = partition("cold").scope(keys).await??;
            assert_eq!(rows[0].title, "secret");
            Test::Ok(())
        })
        .with(Project(Some("south"))),
    )??;
    Ok(())
}

#[test]
fn an_explanation_samples_a_live_destination_once() -> Test {
    use kor_data::DATABASE;
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    let dir = p1_relational::scratch()?;
    let file = dir.path().join("unopened.sqlite");
    let reads = Arc::new(AtomicUsize::new(0));
    let app = kor::app!(using = [manage::<Todo>()])?
        .with(Database::new("sqlite", file.to_string_lossy()).create_if_missing())
        .with(
            DATABASE
                .from(|counter: &Arc<AtomicUsize>| {
                    (counter.fetch_add(1, Relaxed) == 0).then_some(Store::named("sqlite"))
                })
                .live(),
        )
        .build()?;
    block_on(
        app.scope(async {
            let save = Todo {
                id: 1,
                title: "unsubmitted".into(),
            }
            .save();
            let first = save.explain()?.resource.unwrap();
            assert!(first.store_contributor.is_some());
            assert_eq!(reads.load(Relaxed), 1);
            let next = save.explain()?.resource.unwrap();
            assert!(next.store_contributor.is_none());
            assert_eq!(first.store, next.store);
            assert_eq!(reads.load(Relaxed), 2);
            Test::Ok(())
        })
        .with(reads.clone()),
    )??;
    assert!(!file.exists());
    Ok(())
}
