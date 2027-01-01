#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

mod observe;
use futures_executor::block_on;
use kor::{App, linqr::guard::Permit, prelude::*};
use kor_data::{Conflict, Error, Manage, Placement, Record, Store, Stores};
use kor_data_relational::Database;
use p1_branches::{Account, Directory, branches};
use p1_domain::Todo;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering::SeqCst},
};

type Test = Result<(), Box<dyn std::error::Error>>;
const MAIN: Store = Store::named("main");
const BACKUP: Store = Store::named("backup");
const VIEW: Store = Store::named("archive");
const UNKNOWN: Store = Store::named("missing");

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let one = p1_relational::scratch()?;
    let two = p1_relational::scratch()?;
    block_on(choices(
        p1_relational::sqlite(one.path()),
        p1_relational::sqlite(two.path()),
    ))?;
    one.close()?;
    two.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(async {
        choices(
            p1_relational::postgres(),
            p1_relational::isolated_postgres("choice_archive").await?,
        )
        .await
    })
}

fn task(title: &str) -> Todo {
    new!(Todo {
        title: title.into(),
        done: false
    })
}

async fn choices(one: Database, two: Database) -> Test {
    let sessions = Arc::new(AtomicUsize::new(0));
    let table = |db: Database| {
        let observed = sessions.clone();
        db.wrap_sessions(move |s| {
            observed.fetch_add(1, SeqCst);
            observe::Observed(s)
        })
        .named_table::<Todo>("route_choices")
        .map(Arc::new)
    };
    let plain = Arc::new(one.named_table::<Todo>("plain_tasks")?);
    let archive = Arc::new(two.named_table::<Todo>("plain_tasks")?);
    let a = table(one)?;
    let b = table(two)?;
    let both = || Stores::new().at(MAIN, a.clone()).at(BACKUP, b.clone());
    for host in [
        App::builder().stores(Stores::<Todo>::new()),
        App::builder().stores(both()),
        App::builder().stores(both().prefer(UNKNOWN)),
        App::builder().stores(both().prefer(MAIN).prefer(BACKUP)),
        App::builder()
            .default_store(MAIN)
            .default_store(MAIN)
            .stores(both()),
        App::builder().default_store(UNKNOWN).stores(both()),
        App::builder().stores(both().at(MAIN, b.clone()).prefer(MAIN)),
        App::builder()
            .stores(both().prefer(MAIN))
            .store_shared(b.clone()),
    ] {
        assert!(host.build().is_err(), "invalid binding accepted");
    }
    let fixed = App::builder().store_shared(plain.clone()).build()?;
    assert!(matches!(
        fixed.scope(Todo::records().count()).with(MAIN).await?,
        Err(Error::UnknownStore(name)) if name == MAIN
    ));
    let single = App::builder()
        .stores(Stores::new().at(MAIN, plain.clone()))
        .build()?;
    let fallback = App::builder()
        .stores(
            Stores::new()
                .at(MAIN, plain.clone())
                .at(BACKUP, archive.clone()),
        )
        .default_store(MAIN)
        .build()?;

    let app =
        App::builder()
            .default_store(MAIN)
            .with(branches::<Todo>())
            .context(Account("Desk".into()))
            .stores(both().read_only(VIEW, b.clone()).prefer(BACKUP).place(
                |p| match p.get("branch") {
                    Some("Desk") => Placement::Default,
                    Some("East") => Placement::Prefer(MAIN),
                    Some("West") => Placement::Require(BACKUP),
                    _ => Placement::Deny,
                },
            ))
            .build()?;
    assert_eq!(sessions.load(SeqCst), 0);
    plain.ensure().await?;
    archive.ensure().await?;
    let mut row = fallback.scope(task("Default").save()).await??;
    assert!(
        fallback
            .scope(Todo::find(row.id))
            .with(BACKUP)
            .await??
            .is_none()
    );
    assert_eq!(fixed.scope(Todo::require(row.id)).await??.title, "Default");
    row.title = "Edited in another host".into();
    single.scope(row.save()).await??;
    assert_eq!(
        fallback.scope(Todo::require(row.id)).await??.title,
        row.title
    );
    app.scope(a.ensure_managed()).await??;
    app.scope(b.ensure_managed()).await??;
    let directory = Directory::new([
        ("Sam", "East"),
        ("Sam", "West"),
        ("Sam", "Desk"),
        ("Sam", "Other"),
    ]);
    let member = |branch| directory.membership("Sam", branch).unwrap();
    app.scope(async {
        let before = sessions.load(SeqCst);
        assert!(matches!(
            app.scope(Todo::find(task("none").id)).with(UNKNOWN).await?,
            Err(Error::UnknownStore(name)) if name == UNKNOWN
        ));
        let Err(refusal) = app.scope(task("proposal").save()).with(VIEW).await? else {
            panic!("read-only store became a writer")
        };
        assert!(matches!(refusal.reason, Error::ReadOnly));
        assert_eq!(refusal.proposal.title, "proposal");
        assert!(
            matches!(app.scope(task("forbidden").save()).with(member("Other")).with(MAIN).await?,
            Err(f) if matches!(f.reason,Error::StoreDenied))
        );
        assert!(matches!(
            app.scope(Todo::records().count())
                .with(member("West"))
                .with(MAIN)
                .await?,
            Err(Error::StoreDenied)
        ));
        assert_eq!(
            sessions.load(SeqCst),
            before,
            "a refusal reached a provider"
        );

        let draft = refusal.proposal.save().await?;
        let id = draft.id;
        assert!(MAIN.scope(Todo::find(id)).await??.is_none());
        let view = app.scope(Todo::require(id)).with(VIEW).await??;
        assert_eq!(view.title, "proposal");
        Test::Ok(())
    })
    .with(member("Desk"))
    .await??;

    // An explicit store wins over a preference, including for edits
    // to a value read from the preferred store.
    app.scope(async {
        let mut first = task("first").save().await?;
        let id = first.id;
        assert_eq!(MAIN.scope(Todo::require(id)).await??.title, "first");
        app.scope(
            Todo {
                id,
                ..task("second")
            }
            .insert(),
        )
        .with(BACKUP)
        .await??;
        assert_eq!(BACKUP.scope(Todo::require(id)).await??.title, "second");
        first.title = "edited backup".into();
        assert_eq!(
            BACKUP
                .scope(first.compare(&Permit::unrestricted(), |t| t.title))
                .await??,
            Conflict::Compared {
                proposed: "edited backup".into(),
                current: "second".into(),
            }
        );
        BACKUP.scope(first.save()).await??;
        assert_eq!(
            Todo::require(id).await?.title,
            "first",
            "save ignored the explicit store"
        );
        first.title = "changed".into();
        MAIN.scope(first.save()).await??;
        assert_eq!(Todo::require(id).await?.title, "changed");
        assert_eq!(
            app.scope(Todo::require(id)).with(BACKUP).await??.title,
            "edited backup"
        );
        Test::Ok(())
    })
    .with(member("East"))
    .await??;
    Ok(())
}
