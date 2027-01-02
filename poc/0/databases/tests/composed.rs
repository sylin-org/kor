#![forbid(unsafe_code)]
use futures_executor::block_on;
use kor::prelude::*;
use kor_data::{
    Database, Error, Manage, QueryChoice, Record, Store, WriteQuery, manage, partition, records,
    unpartitioned,
};
use std::path::Path;
type Test = Result<(), Box<dyn std::error::Error>>;
const HOME: Store = Store::named("home");
const COLD: Store = Store::named("cold_storage");
#[entity]
#[linqr(note("kor.data", "name", "data.schedule.todo"))]
struct Todo {
    id: i64,
    title: String,
    completed: bool,
}
fn row(id: i64, title: &str) -> Todo {
    Todo {
        id,
        title: title.to_owned(),
        completed: id % 2 == 0,
    }
}
fn db(file: &Path, name: Store) -> Database {
    Database::new("sqlite", file.to_string_lossy().into_owned())
        .named(name)
        .create_if_missing()
}

#[test]
fn the_two_verbs_see_sibling_environments() -> Test {
    let scratch = p1_relational::scratch()?;
    let home = scratch.path().join("home.sqlite");
    let cold = scratch.path().join("cold.sqlite");
    let app = kor::app!(using = [manage::<Todo>()])?
        .with(db(&home, HOME))
        .with(db(&cold, COLD))
        .default_store(HOME)
        .build()?;
    let read = Todo::all().with(partition("stage"));
    let copy = Todo::query(|t| t.completed)
        .with(partition("stage"))
        .save()
        .with(COLD);
    assert!(!home.exists() && !cold.exists());
    let cancelled = app
        .scope(row(1, "unused").save().with(COLD))
        .until(std::future::ready(()));
    assert!(matches!(
        block_on(cancelled),
        Err(kor::ScopeError::Deadline)
    ));
    assert!(!cold.exists());
    block_on(app.scope(async {
        row(2, "home").insert().await?;
        records([row(1, "open"), row(2, "done")])
            .insert()
            .with(partition("stage"))
            .await?;
        assert_eq!(read.await?.len(), 2);
        row(2, "previous").insert().with(COLD).await?;
        assert_eq!(copy.await?, 1);
        assert_eq!(Todo::get(2).require().await?.title, "home");
        assert_eq!(COLD.scope(Todo::get(2).require()).await??.title, "done");
        assert!(COLD.scope(Todo::get(1)).await??.is_none());
        assert!(
            Todo::all()
                .with(COLD)
                .with(partition("stage"))
                .await?
                .is_empty()
        );
        assert_eq!(Todo::all().with(partition("stage")).await?.len(), 2);
        let failure = Todo::all()
            .with(partition("stage"))
            .insert()
            .with(COLD)
            .await
            .unwrap_err();
        assert!(matches!(failure.reason, Error::Conflict));

        partition("year")
            .scope(async {
                row(2, "outer").insert().await?;
                assert_eq!(Todo::all().save().with(COLD).await?, 1);
                assert_eq!(COLD.scope(Todo::get(2).require()).await??.title, "outer");
                assert_eq!(
                    Todo::all().save().with(unpartitioned()).with(COLD).await?,
                    1
                );
                row(2, "keep").save().with(COLD).await?;
                assert_eq!(
                    Todo::all().with(unpartitioned()).save().with(COLD).await?,
                    1
                );
                assert_eq!(COLD.scope(Todo::get(2).require()).await??.title, "home");
                assert_eq!(Todo::get(2).require().await?.title, "outer");
                Test::Ok(())
            })
            .await??;
        assert_eq!(COLD.scope(Todo::get(2).require()).await??.title, "outer");
        Test::Ok(())
    }))??;
    Ok(())
}

#[test]
fn a_second_store_name_cannot_stream_into_the_same_file() -> Test {
    let scratch = p1_relational::scratch()?;
    let home = scratch.path().join("home.sqlite");
    let alias = scratch.path().join("alias.sqlite");
    let app = kor::app!(using = [manage::<Todo>()])?
        .with(db(&home, HOME))
        .with(db(&alias, COLD))
        .default_store(HOME)
        .build()?;
    block_on(app.scope(async {
        row(1, "original").insert().await?;
        std::fs::hard_link(&home, &alias)?;
        for store in [HOME, COLD] {
            let failed = Todo::all().save().with(store).await.unwrap_err();
            assert_eq!(failed.confirmed, 0);
            assert!(matches!(failed.reason, Error::Incompatible));
        }
        assert_eq!(Todo::get(1).require().await?.title, "original");
        Test::Ok(())
    }))??;
    Ok(())
}
#[test]
fn each_delivery_requires_its_own_inspection_authority() -> Test {
    use p1_archive::{Archive, InspectArchive, archive};
    let scratch = p1_relational::scratch()?;
    let home = scratch.path().join("home.sqlite");
    let app = kor::app!(using = [manage::<Todo>()])?
        .with(archive::<Todo>())
        .with(db(&home, HOME))
        .default_store(HOME)
        .build()?;
    block_on(async {
        app.scope(async {
            for id in 1..=3 {
                row(id, "private").insert().await?.delete().await?;
            }
            Test::Ok(())
        })
        .await??;
        let mut rows = Todo::archived().order_by(|t| t.id).stream();
        assert_eq!(
            app.scope(rows.next())
                .with(InspectArchive)
                .await??
                .unwrap()
                .id,
            1
        );
        assert!(matches!(
            app.scope(rows.next()).await?,
            Err(kor::linqr::PageError::Source(Error::Scope(_)))
        ));
        Test::Ok(())
    })
}

#[test]
fn an_adapter_id_cannot_certify_disjoint_storage() -> Test {
    let scratch = p1_relational::scratch()?;
    let home = scratch.path().join("home.sqlite");
    let native = kor_data_sqlite::module();
    let wrapper = kor_data_relational::Adapter::new("other", 9, |settings| {
        Ok(kor_data_sqlite::sqlite(settings.address()))
    });
    let providers = kor_data::module()
        .with(kor::Module::from(native))
        .with(kor::Module::from(wrapper));
    let model = manage::<Todo>();
    let app = model
        .install(kor::App::builder().with(providers))
        .with(db(&home, HOME))
        .with(Database::new("other", home.to_string_lossy()).named(COLD))
        .default_store(HOME)
        .build()?;
    block_on(app.scope(async {
        row(1, "original").insert().await?;
        let failed = Todo::all().save().with(COLD).await.unwrap_err();
        assert_eq!(failed.confirmed, 0);
        assert!(matches!(failed.reason, Error::Incompatible));
        Test::Ok(())
    }))?
}

#[test]
fn an_author_can_complete_a_projection_before_writing() -> Test {
    use kor_data::stream;
    let scratch = p1_relational::scratch()?;
    let app = kor::app!(using = [manage::<Todo>()])?
        .with(db(&scratch.path().join("home.sqlite"), HOME))
        .with(db(&scratch.path().join("cold.sqlite"), COLD))
        .default_store(HOME)
        .build()?;
    block_on(app.scope(async {
        row(1, "new title").insert().await?;
        let titles = Todo::records().select(|t| t.title).stream();
        let complete = futures_lite::stream::try_unfold(titles, |mut titles| async move {
            Ok(titles.next().await?.map(|title| (row(8, &title), titles)))
        });
        assert_eq!(stream(complete).insert().with(COLD).await?, 1);
        assert_eq!(
            COLD.scope(Todo::get(8).require()).await??.title,
            "new title"
        );
        Test::Ok(())
    }))?
}
#[test]
fn a_producer_can_depend_on_the_previous_confirmation() -> Test {
    let scratch = p1_relational::scratch()?;
    let app = kor::app!(using = [manage::<Todo>()])?
        .with(db(&scratch.path().join("home.sqlite"), HOME))
        .with(db(&scratch.path().join("cold.sqlite"), COLD))
        .default_store(HOME)
        .build()?;
    block_on(app.scope(async {
        let items = futures_lite::stream::try_unfold(1, |id| async move {
            if id == 4 {
                return Ok(None);
            }
            if id > 1 {
                // A speculative second pull would fail here.
                let previous = COLD
                    .scope(Todo::get(id - 1).require())
                    .await
                    .map_err(Error::Scope)??;
                assert_eq!(previous.title, "prior");
            }
            Ok(Some((row(id, "prior"), id + 1)))
        });
        assert_eq!(kor_data::stream(items).insert().with(COLD).await?, 3);
        assert_eq!(Todo::all().with(COLD).await?.len(), 3);
        Test::Ok(())
    }))?
}

#[test]
fn retention_keeps_individual_writes_and_protects_occupied_keys() -> Test {
    use p1_archive::{Archive, InspectArchive, archive};
    let scratch = p1_relational::scratch()?;
    let app = kor::app!(using = [manage::<Todo>()])?
        .with(archive::<Todo>())
        .with(db(&scratch.path().join("home.sqlite"), HOME))
        .with(db(&scratch.path().join("cold.sqlite"), COLD))
        .default_store(HOME)
        .build()?;
    block_on(app.scope(async {
        records((1..=3).map(|id| row(id, "live"))).insert().await?;
        COLD.scope(async {
            row(2, "prior").insert().await?.delete().await?;
            Test::Ok(())
        })
        .await??;
        let failed = Todo::records()
            .order_by(|t| t.id)
            .save()
            .with(COLD)
            .await
            .unwrap_err();
        assert!(matches!(failed.reason, Error::Conflict));
        assert_eq!((failed.confirmed, failed.uncertain), (1, 0));
        assert_eq!(COLD.scope(Todo::get(1).require()).await??.title, "live");
        assert!(COLD.scope(Todo::get(3)).await??.is_none());
        let archived = kor::Scope::current()?
            .carry(Todo::archived().find(2))
            .with(COLD)
            .with(InspectArchive)
            .await??;
        assert_eq!(archived.unwrap().title, "prior");
        Test::Ok(())
    }))?
}
