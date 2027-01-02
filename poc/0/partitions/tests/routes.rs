#![forbid(unsafe_code)]
#![cfg(feature = "sqlite")]

use futures_executor::block_on;
use futures_lite::future::zip;
use kor::{App, prelude::*};
use kor_data::{DATABASE, Manage, Record, Store, Stores};
use kor_data_relational::Database;
use p1_branches::{Account, Directory, Membership, branches};
use p1_domain::support::{Stage, Ticket};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
};

type Test = Result<(), Box<dyn std::error::Error>>;

const HOME: Store = Store::named("home");
const WEST: Store = Store::named("west");
const REMOTE: Store = Store::named("remote");

fn ticket(subject: &str) -> Ticket {
    new!(Ticket {
        subject: subject.into(),
        description: String::new(),
        priority: 9,
        stage: Stage::Triage,
        assignee: None
    })
}

#[test]
fn sqlite() -> Test {
    run(None)
}

#[cfg(feature = "postgres")]
#[test]
fn swap_west_to_postgres() -> Test {
    run(Some(p1_relational::postgres()))
}

fn run(remote: Option<Database>) -> Test {
    let left = p1_relational::scratch()?;
    let right = p1_relational::scratch()?;
    block_on(routing(
        p1_relational::sqlite(left.path()),
        p1_relational::sqlite(right.path()),
        remote,
    ))?;
    left.close()?;
    right.close()?;
    Ok(())
}

fn subjects(first: &str, count: usize) -> Vec<String> {
    let mut rows = vec![first.to_owned()];
    rows.extend((1..count).map(|i| format!("{first} extra {i}")));
    rows
}

// Construct both terminals now, before the host chooses a store.
fn check(first: &'static str, count: usize) -> impl Future<Output = Test> {
    let titles = Ticket::query(|t| t.needs_attention())
        .order_by(|t| t.subject)
        .select(|t| t.subject)
        .all();
    let total = Ticket::query(|t| t.needs_attention()).count();
    async move {
        assert_eq!(
            titles.await?,
            subjects(first, count),
            "projection used another store"
        );
        assert_eq!(total.await?, count, "count used another store");
        Ok(())
    }
}

async fn routing(left: Database, right: Database, remote: Option<Database>) -> Test {
    let table = |db: Database| db.named_table::<Ticket>("routed_tickets").map(Arc::new);
    let a = table(left)?;
    let b = table(right)?;
    let mut tables = vec![(a.clone(), "home", 1), (b.clone(), "local", 2)];
    let mut stores = Stores::new().at(HOME, a).at(WEST, b);
    let can_switch = remote.is_some();
    if let Some(db) = remote {
        let pg = table(db)?;
        stores = stores.at(REMOTE, pg.clone());
        tables.push((pg, "remote", 3));
    }
    let account = Account("Desk".into());
    let directory = Directory::new([("Sam", "East"), ("Sam", "West")]);
    let east = directory.membership("Sam", "East").unwrap();
    let west = directory.membership("Sam", "West").unwrap();
    let switch = Arc::new(AtomicBool::new(false));
    let switched = switch.clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let setting_reads = calls.clone();
    let app = App::builder()
        .with(branches::<Ticket>())
        .context(account.clone())
        .default_store(HOME)
        .stores(stores.prefer(WEST))
        .with(
            DATABASE
                .from(move |member: &Membership| {
                    setting_reads.fetch_add(1, SeqCst);
                    Some(match member.branch() {
                        "East" => HOME,
                        "West" if switched.load(SeqCst) => REMOTE,
                        _ => WEST,
                    })
                })
                .live(),
        )
        .build()?;

    // Passive inspection identifies the two declarations without running
    // the setting reader or exposing the current membership.
    let facts = app.explain();
    let providers = facts.providers();
    assert!(facts.edges().iter().any(|edge| {
        edge.input == std::any::type_name::<kor_data::Database>()
            && edge.resolved
            && edge.output.is_some_and(|id| {
                let route = &providers[id].provider;
                route.origin.contains("routes.rs")
                    && route.rust_type.contains(std::any::type_name::<Ticket>())
            })
    }));
    assert!(providers.iter().any(|row| {
        row.provider.rust_type.contains("Container<")
            && row
                .provider
                .origin
                .replace('\\', "/")
                .contains("branches/src/lib.rs")
    }));
    assert_eq!(calls.load(SeqCst), 0);

    // Populate each branch on every store through a fixed binding. A wrong
    // route still finds the right key.
    let id = ticket("Same key").id;
    let mut controls = Vec::new();
    for (table, site, count) in tables {
        app.scope(table.ensure_managed()).await??;
        let fixed = App::builder()
            .with(branches::<Ticket>())
            .context(account.clone())
            .store_shared(table)
            .build()?;
        for (branch, member) in [("East", &east), ("West", &west)] {
            let title = format!("{site} {branch}");
            fixed
                .scope(async {
                    Ticket {
                        id,
                        ..ticket(&title)
                    }
                    .save()
                    .await?;
                    for extra in subjects(&title, count).into_iter().skip(1) {
                        ticket(&extra).save().await?;
                    }
                    Test::Ok(())
                })
                .with(member.clone())
                .await??;
        }
        controls.push((fixed, site, count));
    }
    let left = app.scope(check("home East", 1)).with(east.clone());
    let right = app.scope(check("local West", 2)).with(west.clone());
    assert_eq!(calls.load(SeqCst), 0);
    let (left, right) = zip(left, right).await;
    left??;
    right??;
    assert_eq!(calls.load(SeqCst), 4);

    app.scope(async {
        let pending = Ticket::get([id, ticket("Absent").id, id]).mapped();
        assert_eq!(calls.load(SeqCst), 4);
        let batch = pending.await?;
        // A batched lookup resolves once before reading and verifies the
        // binding before delivery, regardless of key count or duplicates.
        assert_eq!(calls.load(SeqCst), 6);
        assert_eq!(batch.len(), 2);
        assert_eq!(batch.missing_keys().count(), 1);
        let mut edit = batch.into_values().next().unwrap();
        assert_eq!(edit.subject, "local West");
        edit.subject = "Corrected East".into();
        app.scope(edit.save()).with(east.clone()).await??;
        assert_eq!(Ticket::get(id).require().await?.subject, "local West");
        assert_eq!(
            app.scope(Ticket::get(id).require())
                .with(HOME)
                .await??
                .subject,
            "home West"
        );
        if can_switch {
            edit.subject = "Corrected remote".into();
            let before = calls.load(SeqCst);
            let later = check("remote West", 3);
            let lookup = Ticket::get(id).require();
            let save = edit.save();
            assert_eq!(calls.load(SeqCst), before);
            switch.store(true, SeqCst);
            later.await?;
            assert_eq!(calls.load(SeqCst), before + 2);
            let moved = lookup.await?;
            assert_eq!(moved.subject, "remote West");
            assert_eq!(calls.load(SeqCst), before + 3);
            save.await?;
            assert_eq!(Ticket::get(id).require().await?.subject, "Corrected remote");
            app.scope(check("Corrected East", 1))
                .with(east.clone())
                .await??;
            switch.store(false, SeqCst);
            assert_eq!(Ticket::get(id).require().await?.subject, "local West");
        }

        edit.subject = "Corrected local".into();
        let before = calls.load(SeqCst);
        edit.save().await?;
        assert_eq!(calls.load(SeqCst), before + 1);
        Test::Ok(())
    })
    .with(west.clone())
    .await??;

    // Inspect the persisted result without consulting the routing host.
    for (fixed, site, count) in controls {
        for (branch, member) in [("East", &east), ("West", &west)] {
            let title = format!("{site} {branch}");
            let mut expected = subjects(&title, count);
            match (site, branch) {
                ("home", "East") => expected[0] = "Corrected East".into(),
                ("local", "West") => expected[0] = "Corrected local".into(),
                ("remote", "West") => expected[0] = "Corrected remote".into(),
                _ => {}
            }
            fixed
                .scope(async {
                    assert_eq!(Ticket::get(id).require().await?.subject, expected[0]);
                    let actual = Ticket::records()
                        .order_by(|t| t.subject)
                        .select(|t| t.subject)
                        .all()
                        .await?;
                    assert_eq!(actual, expected);
                    Test::Ok(())
                })
                .with(member.clone())
                .await??;
        }
    }
    Ok(())
}
