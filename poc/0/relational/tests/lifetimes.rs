#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

mod support;

use futures_executor::block_on;
use kor::{App, LinqSource, Scope};
use kor_data::{Container, Error, Manage, Record, Store, Stores, rules, transaction};
use kor_data_relational::{Database, Value};
use linqr::policy::Policy;
use p1_domain::Country;
use std::{fs, path::Path, sync::Arc};
use support::Test;

fn country(code: &str, name: &str) -> Country {
    Country {
        code: code.into(),
        name: name.into(),
    }
}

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
    // The process race can run in parallel and initialize its own catalog.
    block_on(async { contract(p1_relational::isolated_postgres("lifetime_delete").await?).await })
}

// Read the database's committed work revisions directly. Never assume a
// particular starting value or require consecutive allocations.
async fn revision(db: &Database, table: &'static str) -> Result<i64, Box<dyn std::error::Error>> {
    let rows = db
        .run(move |s| {
            s.query(
                &format!("SELECT __kor_revision FROM {table} WHERE code = 'BR'"),
                &[],
            )
        })
        .await?;
    assert_eq!(rows.len(), 1);
    let [Value::I64(stamp)] = rows[0].as_slice() else {
        panic!("expected a single revision")
    };
    Ok(*stamp)
}

async fn requirement(db: &Database) -> Result<Vec<Vec<Value>>, kor_data_relational::Error> {
    db.run(|s| {
        s.query(
            "SELECT required FROM __kor_writers WHERE model = 'lifetime_countries'",
            &[],
        )
    })
    .await
}

async fn contract(db: Database) -> Test {
    const TABLE: &str = "lifetime_countries";
    let table = Arc::new(db.named_table::<Country>(TABLE)?);
    table.ensure().await?;
    let app = App::builder().store_shared(table.clone()).build()?;
    let original = requirement(&db).await?;
    assert_eq!(original.len(), 1);
    app.scope(async {
        let low = country("PT", "Portugal").save().await?;
        let mut br = country("BR", "Original").save().await?;
        let mut copies = Country::find_many(["BR", "BR"]).await?;
        let mut first = copies.pop().flatten().unwrap();
        let stale_delete = copies.pop().flatten().unwrap();
        for name in ["Second", "Third", "Fourth"] {
            br.name = name.into();
            br.save().await?;
        }
        let high = revision(&db, TABLE).await?;
        let latest = Country::require("BR").await?;
        let stale = stale_delete.delete().await.unwrap_err();
        assert!(matches!(stale.reason, Error::UnsavedChanges));
        assert_eq!(stale.proposal.name, "Original");

        // The database refuses COMMIT after the delete statement succeeds.
        // Neither the deletion nor its new writer requirement may escape.
        db.run(|s| {
            s.execute(
                "CREATE TABLE lifetime_block (country TEXT REFERENCES lifetime_countries(code)
                 DEFERRABLE INITIALLY DEFERRED)",
                &[],
            )?;
            s.execute("INSERT INTO lifetime_block VALUES ('BR')", &[])
        })
        .await?;
        let rejected = br.delete().await.unwrap_err();
        assert_eq!(rejected.proposal.code, "BR");
        assert_eq!(Country::require("BR").await?.name, "Fourth");
        assert_eq!(revision(&db, TABLE).await?, high);
        assert_eq!(requirement(&db).await?, original);
        db.run(|s| s.execute("DROP TABLE lifetime_block", &[]))
            .await?;
        // Reconcile independently rather than retrying a lost acknowledgment.
        Country::require("BR").await?.delete().await?;
        assert!(Country::find("BR").await?.is_none());
        assert_ne!(
            requirement(&db).await?,
            original,
            "legacy writer still admitted"
        );
        low.delete().await?;
        assert_eq!(Country::records().count().await?, 0);
        #[cfg(feature = "postgres")]
        if db.dialect() == kor_data_relational::Dialect::Postgres
            && let Some(folder) = std::env::var_os("KOR_TEST_RESTART")
        {
            let started = || db.run(|s| s.query("SELECT pg_postmaster_start_time()::text", &[]));
            let before = started().await?;
            let folder = Path::new(&folder);
            fs::write(folder.join("retired"), [])?;
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(90);
            while !folder.join("ready").try_exists()? {
                assert!(
                    std::time::Instant::now() < deadline,
                    "server restart timed out"
                );
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            assert_ne!(started().await?, before, "the server did not restart");
        }
        table.ensure().await?;

        let mut next = country("BR", "New").save().await?;
        let fresh = revision(&db, TABLE).await?;
        assert!(fresh > high, "reused a revision after deletion");
        let mut other = country("CA", "First").save().await?;
        other.name = "Pending".into();
        first.name = "My proposal".into();
        let duplicate = transaction(async {
            other.save().await?;
            first.insert().await?;
            Ok(())
        })
        .await;
        assert!(matches!(duplicate, Err(Error::Conflict)));
        assert_eq!(Country::require("CA").await?.name, "First");
        other.save().await?;
        assert_eq!(Country::require("CA").await?.name, "Pending");
        assert_eq!(first.name, "My proposal");
        assert!(matches!(
            latest.delete().await.unwrap_err().reason,
            Error::UnsavedChanges
        ));
        assert_eq!(Country::require("BR").await?.name, "New");
        // An older read has no special status. Saving uses the supplied key.
        first.save().await?;
        assert_eq!(Country::require("BR").await?.name, "My proposal");
        next.name = "Newer".into();
        next.save().await?;
        let newest = revision(&db, TABLE).await?;
        assert!(newest > fresh);
        next.delete().await?;

        // Updating a writer contract must preserve the retired revisions.
        let before = rules::<Country>()?;
        let after = Policy::<Country>::new().must("name", "Choose a name", |c| c.name != "X")?;
        table.change_rules(&before, &after).await?;
        table.verify_with(&after).await?;
        assert!(matches!(
            country("BR", "Old host").upsert().await.err().unwrap().reason,
            Error::Incompatible
        ));
        table.change_rules(&after, &before).await?;
        let replacement = country("BR", "Back").upsert().await?;
        assert!(
            revision(&db, TABLE).await? > newest,
            "upsert reused a revision"
        );
        let updated = country("BR", "Again").upsert().await?;
        assert!(matches!(
            replacement.delete().await.unwrap_err().reason,
            Error::UnsavedChanges
        ));
        assert_eq!(Country::require("BR").await?.name, "Again");
        let mut dirty = updated;
        dirty.name = "Unpublished".into();
        let refusal = dirty.delete().await.unwrap_err();
        assert!(matches!(refusal.reason, Error::UnsavedChanges));
        assert_eq!(refusal.proposal.name, "Unpublished");
        assert_eq!(Country::require("BR").await?.name, "Again");
        let recovered = refusal.proposal;
        recovered.save().await?;
        recovered.delete().await?;
        // Matching contents suffice even after the key has been reused.
        country("BR", "Original").insert().await?;
        stale.proposal.delete().await?;
        assert!(Country::find("BR").await?.is_none());

        // No future lifetime can start beyond the last representable stamp.
        country("BR", "At the limit").save().await?;
        db.run(|s| {
            s.execute(
                "UPDATE lifetime_countries SET __kor_revision = 9223372036854775806 WHERE code = 'BR'",
                &[],
            )
        })
        .await?;
        let requirement_before = requirement(&db).await?;
        let exhausted = Country::require("BR").await?.delete().await.unwrap_err();
        assert!(matches!(exhausted.reason, Error::InvalidValue));
        assert_eq!(exhausted.proposal.name, "At the limit");
        assert_eq!(revision(&db, TABLE).await?, i64::MAX - 1);
        assert_eq!(requirement(&db).await?, requirement_before);
        Test::Ok(())
    })
    .await??;
    addresses(&db).await
}

async fn addresses(db: &Database) -> Test {
    struct Region(&'static str);
    const OTHER: Store = Store::named("other");
    const HOME: Store = Store::named("home");
    let home = Arc::new(db.named_table::<Country>("lifetime_home")?);
    let other = Arc::new(db.named_table::<Country>("lifetime_other")?);
    let app = App::builder()
        .stores(
            Stores::new()
                .at(HOME, home.clone())
                .at(OTHER, other.clone())
                .prefer(HOME),
        )
        .with(Container::<Country>::discriminator("region", || {
            Ok(Scope::get::<Region>()?.0.into())
        }))
        .build()?;
    app.scope(home.ensure()).await??;
    app.scope(other.ensure()).await??;
    let mut local = app
        .scope(country("BR", "Home").save())
        .with(Region("east"))
        .await??;
    app.scope(country("BR", "West").save())
        .with(Region("west"))
        .await??;
    app.scope(country("BR", "Other").save())
        .with(Region("east"))
        .with(OTHER)
        .await??;
    local.code = "PT".into();
    let changed = app
        .scope(local.delete())
        .with(Region("east"))
        .await?
        .unwrap_err();
    assert!(matches!(changed.reason, Error::Conflict));
    assert_eq!(changed.proposal.code, "PT");
    let mut local = changed.proposal;
    local.code = "BR".into();
    let moved = app
        .scope(local.delete())
        .with(Region("west"))
        .await?
        .unwrap_err();
    assert!(matches!(moved.reason, Error::UnsavedChanges));
    let moved = app
        .scope(moved.proposal.delete())
        .with(Region("east"))
        .with(OTHER)
        .await?
        .unwrap_err();
    assert!(matches!(moved.reason, Error::UnsavedChanges));
    // The caller chooses the scope. A proposal with matching contents is
    // enough to delete there, regardless of the scope where it was read.
    let mut proposal = moved.proposal;
    proposal.name = "West".into();
    app.scope(proposal.delete()).with(Region("west")).await??;
    assert!(
        app.scope(Country::find("BR"))
            .with(Region("west"))
            .await??
            .is_none()
    );
    assert_eq!(
        app.scope(Country::require("BR"))
            .with(Region("east"))
            .await??
            .name,
        "Home"
    );
    assert_eq!(
        app.scope(Country::require("BR"))
            .with(Region("east"))
            .with(OTHER)
            .await??
            .name,
        "Other"
    );
    Ok(())
}

#[test]
fn child() -> Test {
    support::run(participant)
}

// Each role owns a fresh process and connection factory. The deleting
// process is gone before another writer reuses its retired identity.
async fn participant(db: Database, dir: &Path, role: &str) -> Test {
    const TABLE: &str = "lifetime_reopened";
    let table = db.named_table::<Country>(TABLE)?;
    table.ensure().await?;
    let app = App::builder().store(table).build()?;
    app.scope(async {
        let previous = dir.join("retired");
        if role == "create" {
            country("DE", "Race").save().await?;
            let mut br = country("BR", "Old").save().await?;
            br.name = "Last".into();
            br.save().await?;
            fs::write(previous, revision(&db, TABLE).await?.to_string())?;
            br.delete().await?;
            return Test::Ok(());
        }
        if role == "observe" {
            let retired = fs::read_to_string(previous)?.parse::<i64>()?;
            assert!(revision(&db, TABLE).await? > retired);
            assert_eq!(Country::require("BR").await?.name, "Reopened");
            support::winner(dir)?;
            assert!(Country::find("DE").await?.is_none());
            return Ok(());
        }
        if role == "north" {
            assert!(Country::find("BR").await?.is_none());
            country("BR", "Reopened").upsert().await?;
        }
        // Two independent deletes can remove the same row only once.
        let row = Country::require("DE").await?;
        assert_eq!(row.name, "Race");
        support::ready(dir, role)?;
        let result = row.delete().await.map_err(|e| e.reason);
        assert!(
            matches!(result, Ok(()) | Err(Error::Conflict)),
            "{result:?}"
        );
        support::report(dir, role, result.is_ok())?;
        Ok(())
    })
    .await?
}
