#![forbid(unsafe_code)]
//! Two independent modules, neither knows Todo.
use futures_executor::block_on;
use kor::{
    Access, Contribution, Module, Scope, assemble,
    prelude::*,
    report::BootSection,
    watch::{EventWatch, Subscription, WatchError},
};
use kor_data::{Database, Manage, Record, WriteOutcome, WriteStatus, Writes, manage};
use p1_allocation::{Allocation, INHERIT, Origin, Origins, example::*, sign_in, tenancy};
use std::{
    convert::Infallible,
    sync::mpsc::{Sender, channel},
};
type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[entity]
#[derive(Debug)]
struct Todo {
    id: i64,
}

#[derive(Clone, Copy)]
struct Interest {
    label: &'static str,
    listen: fn(EventWatch<WriteOutcome>) -> Result<Subscription, WatchError>,
}
struct Session(u32, Sender<(u32, WriteStatus)>);

// The contributor receives only the authorized question.
fn metrics() -> Module {
    Module::new().with(Interest {
        label: "Write counts",
        listen: |writes| {
            writes.subscribe(|result| {
                let session = Scope::get::<Session>().unwrap();
                let _ = session.1.send((session.0, result.status));
            })
        },
    })
}

fn restricted() -> Module {
    Module::new()
        .local(Interest {
            label: "private",
            listen: |_| panic!("hidden"),
        })
        .with(Interest {
            label: "Expired monitor",
            listen: |writes| {
                let old = Access::new();
                old.revoke();
                writes.allowed_by(&old).subscribe(|_| panic!("expired"))
            },
        })
}

fn configured(items: &[Contribution<'_, Interest>]) -> Result<BootSection, Infallible> {
    Ok(BootSection {
        title: "Available at sign-in",
        text: items
            .iter()
            .map(|c| format!("{} #{}", c.value.label, c.id))
            .collect::<Vec<_>>()
            .join("\n"),
    })
}

struct Menu(Vec<(usize, Interest)>);
fn menu(items: &[Contribution<'_, Interest>]) -> Result<Menu, Infallible> {
    Ok(Menu(items.iter().map(|c| (c.id, *c.value)).collect()))
}

#[derive(Debug)]
struct Login {
    session: u32,
    origins: Origins,
    active: Vec<usize>,
    skipped: Vec<usize>,
}

async fn run_session(assignment: Allocation, failures_only: bool) -> Test<Login> {
    let session = Scope::get::<Session>()?.0;
    let writes = Writes::default();
    let grant = Access::new();
    let mut active = Vec::new();
    let mut skipped = Vec::new();
    let mut handles = Vec::new();
    // Attach outside the publishing context. Each session gets its own
    // source. A subscriber cannot widen the question supplied to it.
    let allowed = if failures_only {
        writes.watch(|w| w.status == WriteStatus::Failed)
    } else {
        writes.watch(|_| true)
    }
    .allowed_by(&grant);
    for (id, interest) in &Scope::get::<Menu>()?.0 {
        match (interest.listen)(allowed.clone()) {
            Ok(handle) => {
                active.push(*id);
                handles.push(handle);
            }
            Err(_) => skipped.push(*id),
        }
    }
    let receipt = Login {
        session,
        origins: assignment.origins(),
        active,
        skipped,
    };
    Scope::current()?
        .carry(async {
            let todo = Todo { id: 1 };
            todo.insert().await?;
            futures_lite::future::yield_now().await;
            assert!(matches!(
                todo.insert().await.unwrap_err().reason,
                kor_data::Error::Conflict
            ));
            todo.save().await?;
            grant.revoke();
            todo.save().await?;
            Test::Ok(())
        })
        .with(assignment)
        .with(writes)
        .await??;
    assert!(
        handles
            .iter()
            .all(|h| h.error() == Some(WatchError::Revoked))
    );
    Ok(receipt)
}

#[test]
fn bootstrap_and_two_logins_distinguish_configuration_authority_and_execution() -> Test {
    let dir = p1_relational::scratch()?;
    let shared = dir.path().join("first.sqlite");
    let private = dir.path().join("second.sqlite");
    let app = kor::app!(using = [manage::<Todo>()])?
        .with(
            Database::new("sqlite", shared.to_string_lossy())
                .named(SHARED)
                .create_if_missing(),
        )
        .with(
            Database::new("sqlite", private.to_string_lossy())
                .named(PRIVATE)
                .create_if_missing(),
        )
        .default_store(SHARED)
        .with(tenancy())
        .with(metrics())
        .with(restricted())
        .with(assemble(configured))
        .with(assemble(menu))
        .context_from::<Menu>()
        .build()?;
    let report = app.report();
    let (id, expired) = app.run(|menu: &Menu| (menu.0[0].0, menu.0[1].0))?;
    assert_eq!(
        report
            .sections
            .iter()
            .find(|s| s.title == "Available at sign-in")
            .unwrap()
            .text,
        format!("Write counts #{id}\nExpired monitor #{expired}")
    );
    assert!(
        app.of::<Interest>()
            .providers()
            .iter()
            .any(|p| p.id == Some(id))
    );
    assert!(!shared.exists() && !private.exists());

    let a = sign_in("CompanyA", INHERIT, INHERIT, BASELINE, authorized)?;
    let b = sign_in("CompanyC", COMPANY_C, PREMIUM, BASELINE, authorized)?;
    let (tx, rx) = channel();
    let (left, right) = block_on(futures_lite::future::zip(
        app.scope(run_session(a, false))
            .with(Session(10, tx.clone())),
        app.scope(run_session(b, true)).with(Session(11, tx)),
    ));
    let left = left??;
    let right = right??;
    assert_eq!((left.session, right.session), (10, 11));
    assert_eq!(left.origins.store, Origin::Solution);
    assert_eq!(
        right.origins,
        Origins {
            store: Origin::Tenant,
            layout: Origin::Tier
        }
    );
    assert_eq!(left.active, [id]);
    assert_eq!(right.active, [id]);
    assert_eq!(left.skipped, [expired]);
    assert_eq!(right.skipped, [expired]);
    let mut received: Vec<_> = rx.try_iter().collect();
    received.sort_by_key(|r| r.0);
    use WriteStatus::{Failed, Succeeded};
    assert_eq!(
        received,
        [(10, Succeeded), (10, Failed), (10, Succeeded), (11, Failed)]
    );
    assert!(shared.exists() && private.exists());
    drop(app);
    dir.close()?;
    Ok(())
}
