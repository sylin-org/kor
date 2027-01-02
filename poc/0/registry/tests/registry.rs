#![forbid(unsafe_code)]
use futures_executor::block_on;
use kor_data::Database;
use p3_registry::{Layout, Registry};
use std::path::Path;

type Test = Result<(), Box<dyn std::error::Error>>;

fn sqlite(path: &Path) -> Database {
    Database::new("sqlite", path.to_string_lossy()).create_if_missing()
}

#[test]
fn refusal_never_selects_a_local_identity() -> Test {
    let dir = p1_relational::scratch()?;
    let path = dir.path().join("control.sqlite");
    block_on(async {
        let owner = Registry::open(sqlite(&path), |_| None).await?;
        owner
            .tier("baseline", Some("pool"), Some(Layout::Shared))
            .await?;
        owner.resource("pool", None).await?;
        owner.onboard(1, "Alpha", "baseline", "alice").await?;
        assert!(owner.login("alice").await.is_err());
        drop(owner);
        let connected = Registry::open(sqlite(&path), |proof| {
            (proof == "accepted").then(|| "alice".into())
        })
        .await?;
        assert!(connected.login("alice").await.is_err());
        connected.login("accepted").await?;
        Ok(())
    })
}

#[test]
fn a_negative_company_id_cannot_become_a_shared_storage_prefix() -> Test {
    let dir = p1_relational::scratch()?;
    let path = dir.path().join("control.sqlite");
    block_on(async {
        let owner = Registry::open(sqlite(&path), |name| Some(name.into())).await?;
        owner
            .tier("baseline", Some("pool"), Some(Layout::Shared))
            .await?;
        owner.resource("pool", None).await?;
        assert!(
            owner
                .onboard(-1, "Invalid", "baseline", "alice")
                .await
                .is_err()
        );
        owner.onboard(0, "Alpha", "baseline", "alice").await?;
        owner.login("alice").await?;

        // A registry created by an earlier writer could already contain a negative ID.
        rusqlite::Connection::open(&path)?.execute_batch(
            "UPDATE companies SET id = -1 WHERE id = 0;
             UPDATE memberships SET company = -1 WHERE company = 0;",
        )?;
        let refusal = owner
            .login("alice")
            .await
            .err()
            .expect("allocated a wrapped ID");
        assert!(matches!(refusal.downcast_ref::<kor_data::Error>(),
            Some(kor_data::Error::Rejected(codes)) if codes == &["negative_company_id"]));
        Ok(())
    })
}

#[cfg(feature = "development")]
mod development {
    use super::*;
    use kor_data::{Databases, Error, Outcome, Store, partition, rollback, transaction};
    use p1_checklist::{add, app, pending};
    use p3_registry::{Origin, tenancy};
    use p3_rehearsal::{exercise, rehearsals};
    use rusqlite::{Connection, OpenFlags};

    const POOL: Store = Store::named("pool");
    const PRIVATE: Store = Store::named("private");

    fn columns(file: &Path, query: &str) -> Result<Vec<String>, Box<dyn std::error::Error>> {
        let db = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut statement = db.prepare(query)?;
        Ok(statement
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    #[test]
    fn one_product_across_session_changes() -> Test {
        let dir = p1_relational::scratch()?;
        let control = dir.path().join("control.sqlite");
        let shared = dir.path().join("shared.sqlite");
        let volume = dir.path().join("volume");
        let private = volume.join("private.sqlite");
        let product = || app().map(|a| a.with(sqlite(&shared).named(POOL)).with(tenancy()));
        block_on(async {
            let customers = product()?.build()?;
            let owner = Registry::development(sqlite(&control)).await?;
            assert!(owner.login("alice").await.is_err());
            assert!(!shared.exists());
            owner.resource("pool", None).await?;
            owner
                .tier("baseline", Some("pool"), Some(Layout::Shared))
                .await?;
            owner.tier("free", None, None).await?;
            owner.tier("premium", None, Some(Layout::Dedicated)).await?;
            owner.onboard(1, "Alpha", "free", "alice").await?;
            assert!(owner.onboard(2, "Beta", "free", "alice").await.is_err());
            owner.onboard(2, "Beta", "free", "bob").await?;
            let alice = owner.login("alice").await?;
            let bob = owner.login("bob").await?;
            assert_eq!(alice.origins().store, Origin::Solution);
            customers.scope(add("ordinary")).await??;
            let (left, right) = futures_lite::future::zip(
                alice.run(&customers, add("Alpha's paper")),
                bob.run(&customers, add("Beta's labels")),
            )
            .await;
            left??;
            right??;
            owner.rename(1, "Alpha Ltd").await?;
            assert_eq!(
                owner
                    .login("alice")
                    .await?
                    .run(&customers, pending())
                    .await??,
                ["Alpha's paper"]
            );
            assert_eq!(bob.run(&customers, pending()).await??, ["Beta's labels"]);

            // A real write enlists the customer transaction before we switch roots.
            let result = alice
                .run(
                    &customers,
                    partition("archive").scope(transaction(async {
                        add("temporary").await?;
                        owner
                            .rename(1, "Renamed inside customer transaction")
                            .await
                            .unwrap();
                        owner.login("bob").await.unwrap();
                        rollback::<()>("abandon customer change")
                    })),
                )
                .with(POOL)
                .await???;
            assert!(matches!(result, Outcome::RolledBack(_)));
            assert_eq!(
                columns(&control, "SELECT name FROM companies WHERE id=1")?,
                ["Renamed inside customer transaction"]
            );

            // Two independent contributors apply to one call in the same host.
            let lab = product()?.with(rehearsals()).build()?;
            alice.run(&lab, add("training")).with(exercise(7)).await??;
            assert_eq!(
                alice.run(&lab, pending()).with(exercise(7)).await??,
                ["training"]
            );
            bob.run(&lab, add("practice")).with(exercise(7)).await??;
            assert_eq!(
                bob.run(&lab, pending()).with(exercise(7)).await??,
                ["practice"]
            );
            assert_eq!(alice.run(&customers, pending()).await??, ["Alpha's paper"]);

            owner.resource("private", Some(1)).await?;
            owner.assign(2, "premium", Some("private")).await?;
            assert!(owner.login("bob").await.is_err());
            owner.assign(2, "free", None).await?;
            owner.assign(1, "premium", Some("private")).await?;
            let premium = owner.login("alice").await?;
            assert_eq!(premium.origins().store, Origin::Tenant);
            assert_eq!(premium.origins().layout, Origin::Tier);
            assert!(matches!(
                premium.run(&customers, add("must not fall back")).await?,
                Err(Error::UnknownStore(_))
            ));
            assert_eq!(alice.run(&customers, pending()).await??, ["Alpha's paper"]);
            assert!(!private.exists());
            let stores = customers.run(|db: &Databases| db.clone())?;
            stores.add(sqlite(&private).named(PRIVATE))?;
            // The name now resolves but the volume is still unavailable.
            assert!(matches!(
                premium.run(&customers, add("unavailable volume")).await?,
                Err(Error::Unavailable)
            ));
            assert_eq!(customers.scope(pending()).await??, ["ordinary"]);
            assert_eq!(alice.run(&customers, pending()).await??, ["Alpha's paper"]);
            std::fs::create_dir(&volume)?;
            premium.run(&customers, add("new work")).await??;
            premium
                .run(&customers, stores.at(PRIVATE).verify::<p1_domain::Todo>())
                .await??;
            drop(owner);
            let reopened = Registry::development(sqlite(&control)).await?;
            assert_eq!(
                reopened
                    .resume(1)
                    .await?
                    .run(&customers, pending())
                    .await??,
                ["new work"]
            );
            assert_eq!(
                reopened
                    .resume(2)
                    .await?
                    .run(&customers, pending())
                    .await??,
                ["Beta's labels"]
            );
            assert_eq!(alice.run(&customers, pending()).await??, ["Alpha's paper"]);
            drop(lab);
            drop(customers);
            let explicit = app()?.with(sqlite(&private)).build()?;
            assert_eq!(explicit.scope(pending()).await??, ["new work"]);
            let plain = app()?.with(sqlite(&shared)).build()?;
            assert_eq!(plain.scope(pending()).await??, ["ordinary"]);
            assert_eq!(columns(&private, "SELECT title FROM todos")?, ["new work"]);
            assert_eq!(
                columns(&shared, "SELECT title FROM a1_todos")?,
                ["Alpha's paper"]
            );
            assert_eq!(
                columns(&shared, "SELECT title FROM a2_todos")?,
                ["Beta's labels"]
            );
            assert_eq!(
                columns(
                    &shared,
                    "SELECT name FROM pragma_table_info('todos') ORDER BY name"
                )?,
                ["done", "id", "title"]
            );
            assert!(columns(&shared,"SELECT name FROM sqlite_schema WHERE name LIKE '%companies%' OR name LIKE '%memberships%'")?.is_empty());
            Ok(())
        })
    }
}
