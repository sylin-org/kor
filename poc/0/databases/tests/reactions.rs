#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{App, CompositionError, Module, prelude::*};
use kor_data::{
    Database, Databases, Error, Outcome, Pending, Reaction, Record, Store, manage, on_enter,
    on_exit, partition, rollback, transaction, while_matching,
};

type Test = Result<(), Box<dyn std::error::Error>>;
const LOCAL: Store = Store::named("sqlite");

#[entity]
struct Notice {
    id: i64,
    ready: bool,
}

fn announce() -> Module {
    Module::new().with(on_enter("announce", Notice::rule(|n| n.ready)))
}

fn withdraw() -> Module {
    Module::new().with(on_exit("withdraw", Notice::rule(|n| n.ready)))
}

#[test]
fn conventional_save_cannot_ignore_a_contributed_reaction() -> Test {
    let dir = p1_relational::scratch()?;
    let file = dir.path().join("notices.sqlite");
    let app = kor::app!()?
        .with(announce())
        .with(Database::new("sqlite", file.to_string_lossy()).create_if_missing())
        .build()?;
    let result = block_on(app.scope(Notice { id: 7, ready: true }.save()))?;
    assert!(
        matches!(result, Err(e) if matches!(e.reason, Error::Access(kor_data::AccessError::NeedsManagement(_))))
    );
    assert!(!file.exists());
    Ok(())
}

#[test]
fn pending_work_follows_the_selected_location() -> Test {
    let dir = p1_relational::scratch()?;
    let file = dir.path().join("notices.sqlite");
    let local = || Database::new("sqlite", file.to_string_lossy());
    let app = kor::app!(using = [manage::<Notice>()])?
        .with(announce())
        .with(local().create_if_missing())
        .build()?;
    let save = Notice { id: 7, ready: true }.save();
    let explanation = block_on(app.scope(async { save.explain() }))??;
    assert_eq!(explanation.reactions.unwrap(), ["announce"]);
    block_on(app.scope(save))??;
    let db = app.run(|db: &Databases| db.clone())?;
    let jobs = block_on(app.scope(db.at(LOCAL).pending::<Notice>()))??;
    assert!(matches!(jobs.as_slice(), [job] if job.name == "announce" && job.key == 7));

    const ALIAS: Store = Store::named("alias");
    db.add(local().named(ALIAS))?;
    let jobs = block_on(app.scope(db.at(ALIAS).pending::<Notice>()))??;
    assert!(matches!(jobs.as_slice(), [job] if job.name == "announce" && job.key == 7));
    Ok(())
}

#[test]
fn a_rolled_back_edit_keeps_the_previous_request() -> Test {
    let dir = p1_relational::scratch()?;
    let file = dir.path().join("ongoing.sqlite");
    let app = kor::app!(using = [manage::<Notice>()])?
        .with(while_matching("send", Notice::rule(|n| n.ready)))
        .with(Database::new("sqlite", file.to_string_lossy()).create_if_missing())
        .build()?;
    let db = app.run(|db: &Databases| db.clone())?;
    block_on(app.scope(async {
        let location = db.at(LOCAL);
        let notice = Notice { id: 7, ready: true };
        notice.save().await?;
        notice.save().await?;
        let outcome: Outcome<()> = transaction(async {
            Notice {
                id: 7,
                ready: false,
            }
            .save()
            .await?;
            rollback("still needed")
        })
        .await?;
        assert!(matches!(outcome, Outcome::RolledBack(_)));
        assert!(Notice::get(7).require().await?.ready);
        let jobs = location.pending::<Notice>().await?;
        assert!(matches!(jobs.as_slice(), [job] if job.name == "send" && job.revision == 2));
        notice.delete().await?;
        assert!(location.pending::<Notice>().await?.is_empty());
        Test::Ok(())
    }))?
}

#[test]
fn configured_work_survives_reordering_but_cannot_be_dropped_by_a_writer() -> Test {
    let dir = p1_relational::scratch()?;
    let file = dir.path().join("notices.sqlite");
    let local = || Database::new("sqlite", file.to_string_lossy());
    let app = kor::app!(using = [manage::<Notice>()])?
        .with(announce())
        .with(Module::new().local(on_enter("announce", Notice::rule(|n| !n.ready))))
        .with(withdraw())
        .with(local().create_if_missing())
        .build()?;
    assert!(!file.exists());
    assert!(
        app.capabilities()
            .iter()
            .any(|c| { c.rust_type == std::any::type_name::<Reaction<Notice>>() && c.all })
    );
    let db = app.run(|db: &Databases| db.clone())?;
    block_on(app.scope(async {
        let location = db.at(LOCAL);
        assert!(location.pending::<Notice>().await.is_err());
        assert!(!file.exists(), "inspection created a database");
        location.make_available::<Notice>().await?;
        let mut notice = Notice { id: 7, ready: true };
        notice.save().await?;
        notice.save().await?;
        notice.ready = false;
        notice.save().await?;
        Test::Ok(())
    }))??;
    drop(app);

    let providers = kor_data::module().with(Module::from(kor_data_sqlite::module()));
    let notices = manage::<Notice>();
    let app = notices
        .install(App::builder().with(providers))
        .with(local())
        .with(withdraw())
        .with(announce())
        .build()?;
    let owner = app.run(|db: &Databases| db.clone())?;
    block_on(app.scope(async {
        owner.verify::<Notice>().await?;
        assert!(matches!(
            db.at(LOCAL).pending::<Notice>().await,
            Err(Error::Incompatible)
        ));
        let jobs = owner.at(LOCAL).pending::<Notice>().await?;
        assert_eq!(
            jobs,
            [
                Pending {
                    name: "announce".into(),
                    key: 7,
                    revision: 1
                },
                Pending {
                    name: "withdraw".into(),
                    key: 7,
                    revision: 3
                },
            ]
        );
        Test::Ok(())
    }))??;
    let missing = kor::app!(using = [manage::<Notice>()])?
        .with(local())
        .with(announce())
        .build()?;
    let proposal = Notice { id: 8, ready: true };
    let result = block_on(missing.scope(proposal.save()))?;
    assert!(matches!(result, Err(e) if matches!(e.reason, Error::Incompatible)));
    assert!(block_on(app.scope(Notice::get(8)))??.is_none());
    Ok(())
}

#[test]
fn malformed_or_duplicate_recipients_fail_at_build() -> Test {
    let result = kor::app!(using = [manage::<Notice>()])?
        .with(announce())
        .with(on_exit("announce", Notice::rule(|n| !n.ready)))
        .build();
    assert!(
        matches!(result, Err(CompositionError::Assembly { source, .. })
        if matches!(source.downcast_ref::<Error>(),
            Some(Error::DuplicateReaction(name, first, second))
                if name == "announce" && first != second))
    );
    for name in ["   ", "a\0b"] {
        let result = kor::app!(using = [manage::<Notice>()])?
            .with(while_matching(name, Notice::rule(|n| n.ready)))
            .build();
        assert!(
            matches!(result, Err(CompositionError::Assembly { source, .. })
            if matches!(source.downcast_ref::<Error>(), Some(Error::InvalidValue)))
        );
    }
    Ok(())
}

#[test]
fn duplicate_adapter_modules_are_ambiguous() {
    let providers = kor_data::module()
        .with(Module::from(kor_data_sqlite::module()))
        .with(Module::from(kor_data_sqlite::module()));
    let notices = manage::<Notice>();
    let result = notices.install(App::builder().with(providers)).build();
    assert!(
        matches!(result, Err(CompositionError::Assembly { source, .. })
        if matches!(source.downcast_ref::<Error>(), Some(Error::AmbiguousStore)))
    );
}

#[test]
fn an_unsupported_outbox_layout_cannot_create_the_record_store() -> Test {
    let dir = p1_relational::scratch()?;
    let file = dir.path().join("unsupported.sqlite");
    let app = kor::app!(using = [manage::<Notice>()])?
        .with(announce())
        .with(Database::new("sqlite", file.to_string_lossy()).create_if_missing())
        .build()?;
    let notice = Notice { id: 8, ready: true };
    let result = block_on(app.scope(notice.save().with(partition("archive"))))?;
    assert!(
        matches!(result, Err(e) if matches!(&e.reason, Error::Provider(error)
        if matches!(error.downcast_ref(), Some(kor_data_relational::Error::Unsupported))))
    );
    assert!(!file.exists());
    Ok(())
}
