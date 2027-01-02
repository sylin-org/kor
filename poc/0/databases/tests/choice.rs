#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{linqr::guard::Permit, prelude::*};
use kor_data::{Conflict, Database, Databases, Error, Manage, Record, Store, manage};
use std::path::Path;

type Test = Result<(), Box<dyn std::error::Error>>;

const HOME: Store = Store::named("home");
const AWAY: Store = Store::named("away");

#[entity]
struct Todo {
    title: String,
}

fn todo(title: &str) -> Todo {
    new!(Todo {
        title: title.into()
    })
}

fn sqlite(path: &Path) -> Database {
    Database::new("sqlite", path.to_string_lossy().into_owned()).create_if_missing()
}

#[test]
fn a_single_database_is_the_default() -> Test {
    let dir = p1_relational::scratch()?;
    let path = dir.path().join("todos.sqlite");
    let app = kor::app!(using = [manage::<Todo>()])?
        .with(sqlite(&path))
        .build()?;

    // With private-postgres the helper can use its own adapter. Our host
    // still sees only the adapters declared by this application's manifest.
    #[cfg(feature = "private-postgres")]
    let _private_factory = p1_relational::postgres;
    #[cfg(not(feature = "postgres"))]
    {
        assert_eq!(app.run(Databases::providers)?, ["sqlite"]);
        assert!(matches!(
            app.run(|db: &Databases| db.add(Database::new("postgres", "host=localhost")))?,
            Err(Error::UnknownProvider(name)) if name == "postgres"
        ));
    }
    let only = Store::named("sqlite");
    assert_eq!(app.run(Databases::stores)?, std::slice::from_ref(&only));
    block_on(async {
        let refused = app
            .scope(todo("Wrong place").save())
            .with(AWAY)
            .await?
            .err()
            .unwrap();
        assert!(matches!(refused.reason, Error::UnknownStore(name) if name == AWAY));
        assert!(!path.exists());

        let saved = app.scope(todo("Ship it").save()).await??;
        assert!(path.is_file());
        let reopened = kor::app!(using = [manage::<Todo>()])?
            .with(Database::new("sqlite", path.to_string_lossy().into_owned()))
            .build()?;
        assert_eq!(
            reopened.scope(Todo::get(saved.id).require()).await??.title,
            "Ship it"
        );
        Ok(())
    })
}

#[test]
fn a_split_transaction_leaves_both_drafts_for_retry() -> Test {
    use kor_data::{Outcome, transaction};
    #[entity]
    struct Reminder {
        message: String,
    }
    let dir = p1_relational::scratch()?;
    let home = dir.path().join("home.sqlite");
    let away = dir.path().join("away.sqlite");
    let app = kor::app!(
        using = [
            manage::<Todo>().prefer(HOME),
            manage::<Reminder>().prefer(AWAY)
        ]
    )?
    .with(sqlite(&home).named(HOME))
    .with(sqlite(&away).named(AWAY))
    .build()?;
    block_on(app.scope(async {
        let task = todo("Call Sam");
        let reminder = new!(Reminder {
            message: "At noon".into()
        });
        let (task_id, reminder_id) = (task.id, reminder.id);
        let failed = transaction(async {
            task.save().await?;
            reminder.save().await?;
            Ok(())
        })
        .await;
        assert!(matches!(failed, Err(Error::SplitTransaction)));
        assert!(!away.exists(), "opened a second database");
        assert_eq!((task.id, reminder.id), (task_id, reminder_id));

        // The first write can open the file. The transaction must undo the
        // insert so the same proposals can be saved under their original IDs.
        let Outcome::Committed((mut task, mut reminder)) = HOME
            .scope(transaction(async {
                Ok((task.save().await?, reminder.save().await?))
            }))
            .await??
        else {
            panic!("retry rolled back")
        };
        assert_eq!((task.id, reminder.id), (task_id, reminder_id));
        assert!(home.is_file() && !away.exists());
        task.title = "Call Jo".into();
        reminder.message = "Tomorrow".into();
        HOME.scope(transaction(async {
            task.save().await?;
            reminder.save().await?;
            Ok(())
        }))
        .await??;
        assert_eq!(Todo::get(task.id).require().await?.title, "Call Jo");
        assert_eq!(
            HOME.scope(Reminder::get(reminder.id).require())
                .await??
                .message,
            "Tomorrow"
        );
        assert!(!away.exists());
        Test::Ok(())
    }))?
}

#[test]
fn a_model_cannot_have_two_preferred_stores() -> Test {
    let dir = p1_relational::scratch()?;
    let path = dir.path().join("unopened.sqlite");
    let model = manage::<Todo>().prefer(AWAY).prefer(HOME);
    assert!(
        kor::app!(using = [model])?
            .with(sqlite(&path).named(HOME))
            .build()
            .is_err(),
        "replaced an earlier preference"
    );
    assert!(!path.exists());
    Ok(())
}

#[test]
fn two_files_need_a_choice_before_the_first_write() -> Test {
    let dir = p1_relational::scratch()?;
    let home = dir.path().join("home.sqlite");
    let away = dir.path().join("away.sqlite");
    for (first, second) in [
        (sqlite(&home).named(HOME), sqlite(&away).named(AWAY)),
        (sqlite(&away).named(AWAY), sqlite(&home).named(HOME)),
    ] {
        let app = kor::app!(using = [manage::<Todo>()])?
            .with(first)
            .with(second)
            .build()?;
        assert!(matches!(
            block_on(app.scope(Todo::get(TodoId::fresh())))?,
            Err(Error::AmbiguousStore)
        ));
        let rejected = block_on(app.scope(todo("Keep me").save()))?.err().unwrap();
        assert!(matches!(rejected.reason, Error::AmbiguousStore));
        assert_eq!(rejected.proposal.title, "Keep me");
        assert!(!home.exists() && !away.exists());
    }
    Ok(())
}

#[entity]
struct Allocation {
    owner: String,
}

#[test]
fn an_edit_uses_the_current_default_unless_a_model_or_operation_selects_a_store() -> Test {
    let dir = p1_relational::scratch()?;
    let home = dir.path().join("home.sqlite");
    let preview = dir.path().join("preview.sqlite");
    let app = kor::app!(using = [manage::<Todo>(), manage::<Allocation>().prefer(HOME),])?
        .with(sqlite(&home).named(HOME))
        .default_store(HOME)
        .build()?;
    block_on(async {
        let mut original = app.scope(todo("Original").save()).await??;
        let allocation = new!(Allocation {
            owner: "Sam".into()
        });
        let key = allocation.id;
        app.scope(allocation.save()).await??;
        let id = original.id;
        let name = Store::new(preview.file_stem().unwrap().to_string_lossy());
        app.run(|db: &Databases| db.add(sqlite(&preview).named(name.clone())))??;
        assert_eq!(app.run(Databases::stores)?.len(), 2);
        assert!(!preview.exists());

        // Both files now hold the same key.
        let other = Todo {
            id,
            title: "Preview".into(),
        };
        app.scope(other.save()).with(name.clone()).await??;
        app.run(|db: &Databases| db.set_default(name.clone()))??;
        assert_eq!(app.scope(Todo::get(id).require()).await??.title, "Preview");
        assert_eq!(
            app.scope(Allocation::get(key).require()).await??.owner,
            "Sam"
        );
        assert!(
            app.scope(Allocation::get(key))
                .with(name.clone())
                .await??
                .is_none()
        );
        original.title = "Revised".into();
        app.scope(original.save()).await??;
        assert_eq!(app.scope(Todo::get(id).require()).await??.title, "Revised");
        assert_eq!(
            app.scope(Todo::get(id).require()).with(HOME).await??.title,
            "Original"
        );
        let grant = Permit::from(Todo::rule(|t| t.title != "Private"));
        let compare = || original.compare(&grant, |t| t.title);
        assert_eq!(
            app.scope(compare()).await??,
            Conflict::Compared {
                proposed: "Revised".into(),
                current: "Revised".into()
            }
        );
        assert_eq!(
            app.scope(compare()).with(HOME).await??,
            Conflict::Compared {
                proposed: "Revised".into(),
                current: "Original".into()
            }
        );
        app.scope(original.save()).with(HOME).await??;
        // Retirement of the default must not silently move the next operation.
        app.run(|db: &Databases| db.retire(name.clone()))??;
        assert_eq!(app.run(Databases::stores)?, [HOME]);
        assert!(matches!(
            app.scope(Todo::get(id)).await?,
            Err(Error::UnknownStore(retired)) if retired == name
        ));
        assert!(matches!(
            app.run(|db: &Databases| db.add(sqlite(&home).named(name.clone())))?,
            Err(Error::AmbiguousStore)
        ));
        assert_eq!(
            app.scope(original.compare(&grant, |t| t.title)).await??,
            Conflict::Unavailable
        );
        app.run(|db: &Databases| db.set_default(HOME))??;
        assert_eq!(app.scope(Todo::get(id).require()).await??.title, "Revised");
        Ok(())
    })
}

#[test]
fn a_bad_change_leaves_the_working_choice_intact() -> Test {
    let dir = p1_relational::scratch()?;
    let path = dir.path().join("first.sqlite");
    assert!(
        kor::app!(using = [manage::<Todo>().prefer(AWAY)])?
            .with(sqlite(&path).named(HOME))
            .build()
            .is_err()
    );
    assert!(
        kor::app!(using = [manage::<Todo>()])?
            .with(sqlite(&path).named(HOME))
            .default_store(AWAY)
            .build()
            .is_err()
    );
    let app = kor::app!(using = [manage::<Todo>()])?
        .with(sqlite(&path).named(HOME))
        .build()?;
    app.run(|db: &Databases| {
        assert!(
            db.add(Database::new("sqlite", ":memory:").named(AWAY))
                .is_err()
        );
        assert!(db.add(sqlite(&path).named(HOME)).is_err());
        assert!(db.set_default(AWAY).is_err());
        assert_eq!(db.stores(), [HOME]);
    })?;
    assert!(!path.exists());
    block_on(app.scope(todo("Intact").save()))??;
    Ok(())
}

#[test]
fn prepare_one_location_without_writing_a_record() -> Test {
    let dir = p1_relational::scratch()?;
    let path = dir.path().join("home.sqlite");
    let away = dir.path().join("away.sqlite");
    let limited = kor::app!(using = [manage::<Todo>()])?
        .with(Database::new("sqlite", path.to_string_lossy().into_owned()).named(HOME))
        .build()?;
    let permitted = kor::app!(using = [manage::<Todo>()])?
        .with(sqlite(&path).named(HOME))
        .with(sqlite(&away).named(AWAY))
        .default_store(AWAY)
        .build()?;
    let db = permitted.run(|db: &Databases| db.clone())?;
    let existing = limited.run(|db: &Databases| db.clone())?;
    let item = todo("First");
    let id = item.id;
    block_on(async {
        assert!(
            limited
                .scope(existing.at(HOME).make_available::<Todo>())
                .await?
                .is_err()
        );
        assert!(limited.scope(Todo::get(id)).await?.is_err());
        assert!(limited.scope(todo("Denied").save()).await?.is_err());
        assert!(
            !path.exists(),
            "an operation created a file without permission"
        );
        assert!(
            permitted
                .scope(db.at(HOME).verify::<Todo>())
                .await?
                .is_err()
        );
        assert!(!path.exists(), "verification provisioned storage");

        permitted
            .scope(db.at(HOME).make_available::<Todo>())
            .await?
            .expect("preparation did not create the requested mapping");
        assert!(path.is_file(), "the adapter did not prepare storage");
        limited
            .scope(existing.at(HOME).make_available::<Todo>())
            .await??;
        assert!(limited.scope(Todo::get(id)).await??.is_none());
        let saved = permitted.scope(item.save()).with(HOME).await??;
        permitted
            .scope(db.at(HOME).make_available::<Todo>())
            .await??;
        assert_eq!(
            limited.scope(Todo::get(id).require()).await??.title,
            "First"
        );
        assert!(
            !away.exists(),
            "prepared the default instead of the requested location"
        );
        let backup = dir.path().join("backup.sqlite");
        std::fs::rename(&path, &backup)?;
        let reader = Permit::from(Todo::rule(|t| t.title != "Private"));
        assert!(matches!(
            permitted
                .scope(saved.compare(&reader, |t| t.title))
                .with(HOME)
                .await?,
            Err(Error::Unavailable)
        ));
        assert!(!path.exists(), "a comparison provisioned missing storage");
        let failed = permitted
            .scope(saved.delete())
            .with(HOME)
            .await?
            .unwrap_err();
        assert_eq!(failed.proposal.title, "First");
        assert!(!path.exists(), "a deletion provisioned missing storage");
        assert!(
            permitted
                .scope(db.at(HOME).make_available::<Todo>())
                .await?
                .is_err(),
            "recreated storage after a successful preparation"
        );
        assert!(!path.exists());
        std::fs::rename(&backup, &path)?;
        assert_eq!(
            limited.scope(Todo::get(id).require()).await??.title,
            "First"
        );
        permitted
            .scope(failed.proposal.delete())
            .with(HOME)
            .await??;
        assert!(limited.scope(Todo::get(id)).await??.is_none());
        assert!(!away.exists(), "a deletion used the default location");
        Ok(())
    })
}

#[test]
fn preparation_can_retry_and_share_a_first_save() -> Test {
    let dir = p1_relational::scratch()?;
    let root = dir.path().join("volume");
    let path = root.join("todos.sqlite");
    let app = kor::app!(using = [manage::<Todo>()])?
        .with(sqlite(&path).named(HOME))
        .build()?;
    let db = app.run(|db: &Databases| db.clone())?;
    let prepare = || block_on(app.scope(db.at(HOME).make_available::<Todo>())).unwrap();
    assert!(prepare().is_err());
    assert!(!root.exists(), "the adapter created the missing volume");

    std::fs::create_dir(&root)?;
    let start = std::sync::Barrier::new(2);
    let id = std::thread::scope(|threads| {
        let owner = threads.spawn(|| {
            start.wait();
            prepare().unwrap();
        });
        start.wait();
        let saved = block_on(app.scope(todo("On arrival").save()))
            .unwrap()
            .unwrap();
        owner.join().unwrap();
        saved.id
    });
    assert_eq!(
        block_on(app.scope(Todo::get(id).require()))??.title,
        "On arrival"
    );
    Ok(())
}

#[test]
fn concurrent_first_uses_provision_once_for_the_binding() -> Test {
    let dir = p1_relational::scratch()?;
    let path = dir.path().join("original.sqlite");
    let app = kor::app!(using = [manage::<Todo>()])?
        .with(sqlite(&path))
        .build()?;
    let start = std::sync::Barrier::new(2);
    let save = |label| {
        start.wait();
        block_on(app.scope(todo(label).save())).unwrap().unwrap().id
    };
    let (first, second) = std::thread::scope(|threads| {
        let first = threads.spawn(|| save("first"));
        let second = save("second");
        (first.join().unwrap(), second)
    });
    assert_eq!(
        block_on(app.scope(Todo::get(first).require()))??.title,
        "first"
    );
    assert_eq!(
        block_on(app.scope(Todo::get(second).require()))??.title,
        "second"
    );

    // Losing the table later is a schema error. Do not keep provisioning.
    std::fs::rename(&path, dir.path().join("backup.sqlite"))?;
    assert!(
        block_on(app.scope(Todo::get(first)))?.is_err(),
        "recreated missing storage after first use"
    );
    Ok(())
}
