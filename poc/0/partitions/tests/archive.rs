#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Conflict, Error, Manage, Record, save_together};
use kor_data_relational::Database;
use linqr::{Under, guard::Permit, policy::Policy};
use p1_archive::{Archive, ArchiveQuery, ArchiveRecord, InspectArchive, Restore, archive};
use p1_branches::{Account, Directory, branches};
use p1_domain::support::{Stage, Ticket};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering::SeqCst},
};

mod observe;

type Test = Result<(), Box<dyn std::error::Error>>;

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(contract(p1_relational::sqlite(dir.path())))?;
    dir.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(contract(p1_relational::postgres()))
}

fn ticket(subject: &str, priority: u8) -> Ticket {
    new!(Ticket {
        subject: subject.into(),
        description: String::new(),
        priority,
        stage: Stage::Triage,
        assignee: None
    })
}

async fn contract(db: Database) -> Test {
    let sessions = Arc::new(AtomicUsize::new(0));
    let opened = sessions.clone();
    let db = db.wrap_sessions(move |real| {
        opened.fetch_add(1, SeqCst);
        observe::Observed(real)
    });
    plain_and_retained(&db).await?;
    let directory = Directory::new([("Sam", "East"), ("Jo", "West")]);
    let east = directory.membership("Sam", "East").unwrap();
    let west = directory.membership("Jo", "West").unwrap();
    let desk = || {
        Policy::<Ticket>::new().must("priority", "Choose a positive priority.", |t| {
            t.priority > 0
        })
    };
    for (name, builder) in [
        (
            "archive_first",
            App::builder()
                .with(archive::<Ticket>())
                .with(branches::<Ticket>()),
        ),
        (
            "branches_first",
            App::builder()
                .with(branches::<Ticket>())
                .with(archive::<Ticket>()),
        ),
    ] {
        let table = Arc::new(db.named_table::<Ticket>(name)?);
        let app = builder
            .context(Account("Desk".into()))
            .with(desk()?)
            .store_shared(table.clone())
            .build()?;
        let facts = app.explain();
        for (declaration, file) in [
            ("Retention<", "archive/src/lib.rs"),
            ("ScopeKey<", "branches/src/lib.rs"),
        ] {
            assert!(
                facts
                    .providers()
                    .iter()
                    .any(|p| p.provider.rust_type.contains(declaration)
                        && p.provider.origin.replace('\\', "/").contains(file))
            );
        }
        app.scope(table.ensure_managed()).await??;
        assert!(
            app.scope(Ticket::including_archived().count())
                .with(InspectArchive)
                .await?
                .is_err()
        );

        // The same key remains live in West while East archives it.
        let original = ticket("B archived", 9);
        let id = original.id;
        let other = Ticket {
            id,
            ..ticket("A west", 9)
        };
        app.scope(other.save()).with(west.clone()).await??;
        app.scope(exercise(&app, original, &sessions))
            .with(east.clone())
            .await??;
        assert_eq!(
            app.scope(Ticket::require(id))
                .with(west.clone())
                .await??
                .subject,
            "A west"
        );

        // Only Archive is missing. Reopening the table must not silently
        // drop its contract, even for an otherwise valid replacement.
        let incomplete = App::builder()
            .context(Account("Desk".into()))
            .context(east.clone())
            .with(branches::<Ticket>())
            .with(desk()?)
            .store(db.named_table::<Ticket>(name)?)
            .build()?;
        assert!(incomplete.scope(Ticket::find(id)).await?.is_err());
        let overwrite = Ticket {
            id,
            ..ticket("Overwrite", 9)
        };
        assert!(incomplete.scope(overwrite.upsert()).await?.is_err());
    }
    Ok(())
}

async fn exercise(app: &App, original: Ticket, sessions: &AtomicUsize) -> Test {
    let id = original.id;
    let mut stale = original.save().await?;
    let mut invalid = Ticket::require(id).await?;
    invalid.priority = 0;
    assert!(matches!(invalid.save().await, Err(Error::Rejected(_))));
    assert!(
        matches!(invalid.duplicate().upsert().await, Err(r) if matches!(r.reason, Error::Rejected(_)))
    );
    assert!(
        matches!(ticket("Invalid", 0).save().await, Err(r) if matches!(r.reason, Error::Rejected(_)))
    );

    let mut renamed = Ticket::require(id).await?;
    renamed.id = ticket("Other", 9).id;
    assert!(matches!(
        renamed.archive().await.unwrap_err().reason,
        Error::KeyChanged
    ));

    let mut dirty = Ticket::require(id).await?;
    dirty.subject = "Uncommitted".into();
    let before = sessions.load(SeqCst);
    let refused = dirty.archive().await.unwrap_err();
    assert!(
        matches!(refused.reason, Error::UnsavedChanges),
        "dirty archive was not refused locally"
    );
    assert_eq!(
        sessions.load(SeqCst),
        before,
        "opened a session for a dirty archive"
    );
    assert_eq!(refused.proposal.subject, "Uncommitted");
    assert!(matches!(invalid.archive().await, Err(r) if matches!(r.reason, Error::Rejected(_))));
    let stale_archive = Ticket::require(id).await?;
    let mut reverted = refused.proposal;
    reverted.subject = "B archived".into();
    let mut retained = reverted.archive().await?;
    assert!(retained.is_archived());
    assert_eq!(retained.subject, "B archived");
    assert!(
        Ticket::find(id).await?.is_none(),
        "archive leaked into a live lookup"
    );
    assert!(retained.save().await.is_err());
    assert!(retained.duplicate().save().await.is_err());
    assert!(
        matches!(retained.duplicate().upsert().await, Err(r) if matches!(r.reason, Error::Conflict)),
        "upsert wrote a retained record"
    );

    let private = ticket("C private", 2).save().await?.id;
    let visible = ticket("D visible", 9).save().await?.id;
    ticket("E private", 2).save().await?.archive().await?;
    let staff = Permit::from(Ticket::rule(|t| t.priority >= 8));
    assert_eq!(
        stale.compare(&staff, |t| t.subject).await?,
        Conflict::Unavailable,
        "comparison exposed an archived ticket"
    );
    let live = || Ticket::records().under(&staff);
    // A, B and C each precede D for a different reason. The first page
    // only contains D if all three restrictions precede the limit.
    let page = live().order_by(|t| t.subject).take(1).all().await?;
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].id, visible);
    assert!(!page[0].is_archived());
    assert_eq!(live().count().await?, 1);
    assert_eq!(live().select(|t| t.subject).all().await?, ["D visible"]);
    assert!(live().find(id).await?.is_none());
    assert!(live().find(private).await?.is_none());
    assert_eq!(live().find(visible).await?.unwrap().id, visible);
    let batch = Ticket::find_many([id, private, visible])
        .under(&staff)
        .await?;
    assert!(batch[0].is_none() && batch[1].is_none());
    assert_eq!(batch[2].as_ref().unwrap().id, visible);

    assert!(Ticket::archived().count().await.is_err());
    assert!(Ticket::including_archived().count().await.is_err());
    assert!(Ticket::records().archived_only().count().await.is_err());
    app.scope(async {
        let bin = || Ticket::archived().under(&staff);
        let all = || Ticket::records().including_archived().under(&staff);
        assert_eq!(live().count().await?, 1);
        assert_eq!(bin().count().await?, 1);
        assert_eq!(bin().select(|t| t.subject).all().await?, ["B archived"]);
        assert!(bin().find(visible).await?.is_none());
        assert_eq!(all().count().await?, 2);
        assert_eq!(
            all()
                .order_by(|t| t.subject)
                .select(|t| t.subject)
                .all()
                .await?,
            ["B archived", "D visible"]
        );
        assert!(all().find(private).await?.is_none());
        let archived = bin().find(id).await?.unwrap();
        assert!(archived.is_archived());
        assert!(archived.restore().await.is_err());
        let mut changed = all().find(id).await?.unwrap();
        assert!(changed.is_archived());
        changed.priority = 0;
        let Err(invalid) = app.scope(changed.restore()).with(Restore).await? else {
            panic!("restore bypassed the independent rule")
        };
        assert!(matches!(invalid.reason, Error::Rejected(_)));
        let mut changed = invalid.proposal;
        changed.priority = 9;
        changed.subject = "Uncommitted".into();
        let before = sessions.load(SeqCst);
        let refused = app
            .scope(changed.restore())
            .with(Restore)
            .await?
            .unwrap_err();
        assert!(matches!(refused.reason, Error::UnsavedChanges));
        assert_eq!(
            sessions.load(SeqCst),
            before,
            "opened a session for a dirty restore"
        );
        assert_eq!(refused.proposal.subject, "Uncommitted");
        assert!(refused.proposal.is_archived());
        Test::Ok(())
    })
    .with(InspectArchive)
    .await??;

    app.scope(async {
        assert!(Ticket::archived().count().await.is_err());
        let restored = retained.restore().await?;
        assert!(!restored.is_archived());
        assert_eq!(restored.subject, "B archived");
        Test::Ok(())
    })
    .with(Restore)
    .await??;
    // Identical business fields and key after the round trip still leave
    // an edit based on the original observation stale.
    stale.subject = "Stale edit".into();
    assert!(matches!(stale.save().await, Err(Error::Conflict)));
    assert_eq!(
        stale.compare(&staff, |t| t.subject).await?,
        Conflict::Compared {
            proposed: "Stale edit".into(),
            current: "B archived".into(),
        }
    );
    let before = sessions.load(SeqCst);
    assert!(matches!(stale_archive.archive().await, Err(r) if matches!(r.reason, Error::Conflict)));
    assert!(
        sessions.load(SeqCst) > before,
        "a clean stale observation needs a revision check"
    );
    assert_eq!(Ticket::require(id).await?.subject, "B archived");
    assert_eq!(live().count().await?, 2);
    Ok(())
}

// No branch declarations or permit. The same entity also works without a bin.
async fn plain_and_retained(db: &Database) -> Test {
    use p1_domain::Todo;
    let todo = |title: &str| {
        new!(Todo {
            title: title.into(),
            done: false
        })
    };
    let plain = db.named_table::<Todo>("plain_todos")?;
    plain.ensure().await?;
    let app = App::builder().store(plain).build()?;
    app.scope(async {
        let item = todo("Today").save().await?;
        assert!(
            matches!(item.archive().await, Err(r) if matches!(r.reason, Error::RetentionRequired))
        );
        assert!(matches!(
            Todo::archived().count().await,
            Err(Error::RetentionRequired)
        ));
        assert_eq!(Todo::records().count().await?, 1);
        Test::Ok(())
    })
    .await??;

    let table = Arc::new(db.named_table::<Todo>("retained_todos")?);
    let app = App::builder()
        .store_shared(table.clone())
        .with(archive::<Todo>())
        .build()?;
    app.scope(async {
        table.ensure_managed().await?;
        let mut a = todo("A").save().await?;
        let mut b = todo("B").save().await?;
        let archived = Todo::require(b.id).await?.archive().await?;
        a.done = true;
        b.done = true;
        assert!(matches!(
            save_together([&mut a, &mut b]).await,
            Err(Error::Conflict)
        ));
        assert!(!Todo::require(a.id).await?.done);
        let failure = a.archive().await.unwrap_err();
        assert!(matches!(failure.reason, Error::UnsavedChanges));
        let mut a = failure.proposal;
        let mut b = archived.restore().await?;
        b.done = true;
        save_together([&mut a, &mut b]).await?;
        assert_eq!(Todo::query(|t| t.done).count().await?, 2);
        // Both grouped and ordinary successful edits replace the clean baseline.
        assert!(a.archive().await?.done);
        b.title = "Revised".into();
        b.save().await?;
        assert_eq!(b.archive().await?.title, "Revised");
        let third = todo("Keep this").save().await?;
        let id = third.id;
        third.delete().await.expect("delete bypassed retention");
        assert!(Todo::find(id).await?.is_none());
        let row = Todo::archived()
            .find(id)
            .await?
            .expect("delete bypassed retention");
        assert_eq!(row.restore().await?.title, "Keep this");
        Test::Ok(())
    })
    .with(Restore)
    .with(InspectArchive)
    .await??;

    // A retention contributor can also require a specific grant. A refusal
    // must never fall through to permanent deletion.
    struct MayRemove;
    let restricted = App::builder()
        .store_shared(table)
        .with(kor_data::Retention::<Todo>::new(|action| match action {
            kor_data::RetentionAction::Retain => kor::Scope::get::<MayRemove>().map(drop),
            _ => Ok(()),
        }))
        .build()?;
    let row = restricted.scope(todo("Restricted").save()).await??;
    let id = row.id;
    let denied = restricted.scope(row.delete()).await?.unwrap_err();
    assert!(matches!(denied.reason, Error::Scope(_)));
    assert!(restricted.scope(Todo::find(id)).await??.is_some());
    restricted
        .scope(denied.proposal.delete())
        .with(MayRemove)
        .await??;
    assert!(
        restricted
            .scope(Todo::archived().find(id))
            .await??
            .is_some()
    );
    Ok(())
}
