#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{App, Scope, prelude::*};
use kor_data::{
    Container, Database, Databases, Error, Manage, Placement, Record, Store, manage, partition,
    unpartitioned,
};
use kor_data_relational::Database as Native;
use p1_archive::in_archive;
use p1_branches::{Account, Directory, branches};

type Test = Result<(), Box<dyn std::error::Error>>;

struct Site {
    provider: &'static str,
    address: String,
    native: Native,
}

impl Site {
    fn config(&self) -> Database {
        Database::new(self.provider, &self.address).create_if_missing()
    }
}

#[test]
fn sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    let site = |file: &str| {
        let path = dir.path().join(file);
        Site {
            provider: "sqlite",
            address: path.to_string_lossy().into_owned(),
            native: kor_data_sqlite::sqlite(path),
        }
    };
    let assigned = site("assigned.sqlite");
    let db = block_on(assigned.native.dedicate("tenant", "d"))?;
    let original = dir.path().join("assigned.sqlite");
    std::fs::rename(&original, dir.path().join("backup.sqlite"))?;
    assert!(block_on(db.run(|_| Ok(()))).is_err());
    assert!(!original.exists(), "recreated a missing dedicated database");
    block_on(contract(site("shared.sqlite"), site("dedicated.sqlite")))
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(async {
        async fn site(name: &str) -> Result<Site, Box<dyn std::error::Error>> {
            let server = kor_data_postgres::postgres(std::env::var("KOR_TEST_POSTGRES")?);
            let sql = format!("CREATE DATABASE \"{name}\"");
            server.run(move |s| s.execute(&sql, &[])).await?;
            let address = format!("{} dbname={name}", std::env::var("KOR_TEST_POSTGRES")?);
            Ok(Site {
                provider: "postgres",
                native: kor_data_postgres::postgres(&address),
                address,
            })
        }
        contract(site("common").await?, site("private").await?).await
    })
}

#[entity]
struct Note {
    id: i64,
    text: String,
}

fn note(text: &str) -> Note {
    Note {
        id: 7,
        text: text.into(),
    }
}

async fn read(text: &str) -> Test {
    assert_eq!(Note::require(7).await?.text, text);
    assert_eq!(Note::records().count().await?, 1);
    Ok(())
}

async fn layout(db: &Native, table: &str, axes: &[&str]) -> Test {
    let table = table.to_owned();
    let (columns, indexes) = db
        .run(move |s| Ok((s.columns(&table)?, s.unique_keys(&table)?)))
        .await?;
    let names: Vec<_> = columns.iter().map(|c| c.name.as_str()).collect();
    assert!(!names.contains(&"__kor_tenant"), "synthetic tenant column");
    assert_eq!(columns.len(), 3 + axes.len());
    let mut key: Vec<_> = columns.iter().filter(|c| c.primary > 0).collect();
    key.sort_by_key(|c| c.primary);
    assert_eq!(
        key.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        axes.iter().copied().chain(["id"]).collect::<Vec<_>>()
    );
    assert!(indexes.is_empty());
    Ok(())
}

async fn contract(shared: Site, dedicated: Site) -> Test {
    let app = kor::app!(using = [manage::<Note>()])?
        .with(shared.config())
        .build()?;
    app.scope(async {
        let mut base = note("ordinary").save().await?;
        let catalog = app.run(|db: &Databases| db.clone())?;
        catalog.verify::<Note>().await?;
        assert!(
            in_archive(catalog.verify::<Note>()).await?.is_err(),
            "verified base instead of archive"
        );
        in_archive(async {
            note("archive").save().await?;
            catalog.verify::<Note>().await?;
            base.text = "wrong".into();
            assert!(matches!(base.insert().await, Err(e) if matches!(e.reason, Error::Conflict)));
            let grant = kor::linqr::guard::Permit::unrestricted();
            assert_eq!(
                base.compare(&grant, |n| n.text).await?,
                kor_data::Conflict::Compared {
                    proposed: "wrong".into(),
                    current: "archive".into()
                }
            );
            partition("2026")
                .scope(async {
                    note("year").save().await?;
                    partition("archive")
                        .replace()
                        .scope(read("archive"))
                        .await??;
                    unpartitioned().scope(read("ordinary")).await??;
                    read("year").await
                })
                .await??;
            read("archive").await
        })
        .await??;
        partition("Archive")
            .scope(note("distinct case").save())
            .await??;
        partition("archive__k_p2026")
            .scope(note("escaped").save())
            .await??;
        in_archive(partition("2026").scope(read("year"))).await???;
        // Cancelling a child must restore the enclosing name.
        {
            let mut child = Box::pin(partition("archive").scope(std::future::pending::<()>()));
            let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
            assert!(child.as_mut().poll(&mut cx).is_pending());
        }
        read("ordinary").await
    })
    .await??;
    layout(&shared.native, "notes", &[]).await?;
    layout(&shared.native, "notes__k_parchive__k_p2026", &[]).await?;

    assert!(
        shared
            .native
            .named_table::<Note>("notes__K_parchive")
            .is_err()
    );
    let fixed = shared.native.named_table::<Note>("fixed_notes")?;
    fixed.ensure().await?;
    let fixed = App::builder().store(fixed).build()?;
    assert!(
        fixed
            .scope(in_archive(note("refuse").save()))
            .await??
            .is_err()
    );
    assert!(
        app.scope(partition("").scope(Note::find(7)))
            .await??
            .is_err()
    );
    let named = || Container::<Note>::suffix("market", |_| Ok(Some("west".into())));
    assert!(
        kor::app!(using = [manage::<Note>()])?
            .with(shared.config())
            .with(named())
            .with(named())
            .build()
            .is_err()
    );
    let market = kor::app!(using = [manage::<Note>()])?
        .with(shared.config())
        .with(named())
        .build()?;
    market.scope(in_archive(note("west").save())).await???;
    market.scope(in_archive(read("west"))).await???;
    let inventory = market.run(|db: &Databases| db.clone())?;
    market
        .scope(in_archive(inventory.verify::<Note>()))
        .await???;
    app.scope(in_archive(read("archive"))).await???;
    layout(&shared.native, "notes__k_nmarket_west__k_parchive", &[]).await?;

    let language = || Container::<Note>::suffix("language", |_| Ok(Some("pt".into())));
    let first = kor::app!(using = [manage::<Note>()])?
        .with(shared.config())
        .with(named())
        .with(language())
        .build()?;
    let reversed = kor::app!(using = [manage::<Note>()])?
        .with(shared.config())
        .with(language())
        .with(named())
        .build()?;
    first.scope(in_archive(note("oeste").save())).await???;
    reversed.scope(in_archive(read("oeste"))).await???;
    assert!(
        app.scope(partition("a".repeat(64)).scope(Note::find(7)))
            .await??
            .is_err()
    );

    let old = shared
        .native
        .clone()
        .with_legacy_tenants()
        .named_table::<Note>("old_notes")?;
    old.ensure().await?;
    assert!(
        shared
            .native
            .named_table::<Note>("old_notes")?
            .ensure()
            .await
            .is_err()
    );
    assert!(shared.native.dedicate("tenant", "d").await.is_err());
    placement(shared, dedicated).await
}

#[entity]
struct Entry {
    id: i64,
    text: String,
}

#[entity]
struct Card {
    id: i64,
    #[unique]
    email: String,
}

struct Region(&'static str);

const BASIC: Store = Store::named("basic");
const PRIVATE: Store = Store::named("private");
const ALIAS: Store = Store::named("alias");

async fn placement(shared: Site, dedicated: Site) -> Test {
    let owned = dedicated.native.dedicate("tenant", "d").await?;
    // A dedicated offer is never eligible for an unrelated caller.
    let ordinary = kor::app!(using = [manage::<Note>()])?
        .with(shared.config().named(BASIC))
        .with(
            dedicated
                .config()
                .named(PRIVATE)
                .dedicated_to("tenant", "d"),
        )
        .build()?;
    ordinary.scope(read("ordinary")).await??;
    let split = kor::app!(using = [manage::<Card>()])?
        .with(branches::<Card>())
        .with(Container::<Card>::by_key("tenant", |p| {
            p.get("branch") == Some("east")
        }))
        .with(shared.config())
        .build()?;
    let membership = Directory::new([("Jo", "east")])
        .membership("Jo", "east")
        .unwrap();
    assert!(
        split
            .scope(
                Card {
                    id: 9,
                    email: "same@example.org".into()
                }
                .save()
            )
            .with(Account("a".into()))
            .with(membership)
            .await?
            .is_err(),
        "split a tenant-wide unique key across branches"
    );
    let app = kor::app!(
        using = [
            manage::<Entry>().place(|scope| match scope.get("tenant") {
                Some("d") => Placement::Require(PRIVATE),
                Some("e") => Placement::Require(ALIAS),
                _ => Placement::Require(BASIC),
            }),
            manage::<Card>()
        ]
    )?
    .with(branches::<Entry>())
    .with(branches::<Card>())
    .with(Container::<Card>::by_key("branch", |_| true))
    .with(Container::<Entry>::discriminator("region", || {
        Ok(Scope::get::<Region>()?.0.into())
    }))
    .with(Container::<Entry>::by_key("branch", |scope| {
        matches!(scope.get("tenant"), Some("b" | "d" | "e"))
    }))
    .with(shared.config().named(BASIC))
    .with(
        dedicated
            .config()
            .named(PRIVATE)
            .dedicated_to("tenant", "d"),
    )
    .with(dedicated.config().named(ALIAS).dedicated_to("tenant", "e"))
    .default_store(BASIC)
    .build()?;

    let directory = Directory::new([("Jo", "east"), ("Jo", "west")]);
    let member = |branch| directory.membership("Jo", branch).unwrap();
    for (account, branch, region, text) in [
        ("a", "east", "ca", "east"),
        ("a", "west", "ca", "west"),
        ("c", "east", "ca", "other"),
        ("b", "east", "ca", "own table"),
        ("d", "east", "ca", "own database"),
        ("d", "east", "us", "other region"),
        ("d", "west", "ca", "second table"),
    ] {
        app.scope(
            Entry {
                id: 7,
                text: text.into(),
            }
            .save(),
        )
        .with(Account(account.into()))
        .with(member(branch))
        .with(Region(region))
        .await??;
    }
    layout(
        &shared.native,
        "entries",
        &[
            "__kor_scope_branch",
            "__kor_scope_region",
            "__kor_scope_tenant",
        ],
    )
    .await?;
    layout(
        &shared.native,
        "entries__k_sbranch_east",
        &["__kor_scope_region", "__kor_scope_tenant"],
    )
    .await?;
    layout(&owned, "entries__k_sbranch_east", &["__kor_scope_region"]).await?;

    for (account, branch, text) in [
        ("a", "east", "east"),
        ("a", "west", "west"),
        ("c", "east", "other"),
        ("b", "east", "own table"),
        ("d", "west", "second table"),
    ] {
        app.scope(async {
            assert_eq!(Entry::records().count().await?, 1);
            assert_eq!(Entry::require(7).await?.text, text);
            Test::Ok(())
        })
        .with(Account(account.into()))
        .with(member(branch))
        .with(Region("ca"))
        .await??;
    }

    let home = Account("d".into());
    let db = app.run(|db: &Databases| db.clone())?;
    // No Membership, Account or Region is installed for administration. A
    // catalog address never enters the application's operational scope.
    let at = |store, tenant: &str, branch: &str| {
        db.at(store)
            .key("branch", branch)
            .key("tenant", tenant)
            .key("region", "ca")
    };
    app.scope(async {
        assert!(matches!(db.verify::<Entry>().await,
            Err(Error::AtStore(_, e)) if matches!(*e, Error::IncompleteCoverage)));
        assert!(matches!(
            db.at(BASIC).key("tenant", "a").verify::<Entry>().await,
            Err(Error::IncompleteCoverage)
        ));
        at(BASIC, "a", "east").verify::<Entry>().await?;
        at(BASIC, "b", "east").verify::<Entry>().await?;
        at(PRIVATE, "d", "east").verify::<Entry>().await?;
        assert!(matches!(
            at(BASIC, "d", "east").verify::<Entry>().await,
            Err(Error::StoreDenied)
        ));
        assert!(Entry::find(7).await.is_err());
        // This branch has no separate table. Inspecting it must not create
        // one, even though ordinary first use has permission to provision.
        assert!(at(PRIVATE, "d", "north").verify::<Entry>().await.is_err());
        Test::Ok(())
    })
    .await??;
    assert!(
        owned
            .run(|s| s.columns("entries__k_sbranch_north"))
            .await?
            .is_empty()
    );
    app.scope(at(PRIVATE, "d", "north").make_available::<Entry>())
        .await??;
    app.scope(at(PRIVATE, "d", "north").verify::<Entry>())
        .await??;

    let mut archived = app
        .scope(in_archive(async {
            Entry {
                id: 7,
                text: "history".into(),
            }
            .save()
            .await?;
            unpartitioned()
                .scope(async {
                    assert_eq!(Entry::require(7).await?.text, "own database");
                    Test::Ok(())
                })
                .await??;
            assert_eq!(Entry::records().count().await?, 1);
            Entry::require(7)
                .await
                .map_err(Box::<dyn std::error::Error>::from)
        }))
        .with(home.clone())
        .with(member("east"))
        .with(Region("ca"))
        .await???;
    layout(
        &owned,
        "entries__k_sbranch_east__k_parchive",
        &["__kor_scope_region"],
    )
    .await?;
    assert!(
        app.scope(in_archive(Entry::find(7)))
            .with(home.clone())
            .with(Region("ca"))
            .await??
            .is_err()
    );
    app.scope(in_archive(archived.save()))
        .with(home.clone())
        .with(member("east"))
        .with(Region("us"))
        .await???;
    assert_eq!(
        app.scope(in_archive(Entry::require(7)))
            .with(home.clone())
            .with(member("east"))
            .with(Region("us"))
            .await???
            .text,
        "history"
    );
    // E points to exactly D's address but has no allocation there.
    assert!(
        app.scope(Entry::find(7))
            .with(Account("e".into()))
            .with(member("east"))
            .with(Region("ca"))
            .await?
            .is_err(),
        "another owner read the dedicated database"
    );
    assert!(
        app.scope(at(ALIAS, "e", "east").verify::<Entry>())
            .await?
            .is_err(),
        "another owner inspected the dedicated database"
    );
    assert!(
        dedicated.native.run(|_| Ok(())).await.is_err(),
        "shared alias opened a dedicated database"
    );
    assert!(
        app.scope(Entry::find(7))
            .with(home.clone())
            .with(member("east"))
            .with(Region("ca"))
            .with(BASIC)
            .await?
            .is_err()
    );
    assert!(
        app.scope(
            Card {
                id: 1,
                email: "a@b".into()
            }
            .save()
        )
        .with(Account("a".into()))
        .with(member("east"))
        .await?
        .is_err(),
        "split a tenant-wide unique key across branches"
    );
    // Change one physical mapping. Its sibling and the built-in archive
    // still use the original writer contract.
    let next = kor::linqr::policy::Policy::<Entry>::new().must(
        "reserved",
        "Choose a different text",
        |e| e.text != "Reserved",
    )?;
    app.scope(async {
        at(PRIVATE, "d", "east").change_rules(&next).await?;
        assert!(matches!(
            at(PRIVATE, "d", "east").verify::<Entry>().await,
            Err(Error::Incompatible)
        ));
        assert!(matches!(
            at(PRIVATE, "d", "east").change_rules(&next).await,
            Err(Error::Incompatible)
        ));
        at(PRIVATE, "d", "west").verify::<Entry>().await?;
        at(BASIC, "b", "east").verify::<Entry>().await?;
        in_archive(at(PRIVATE, "d", "east").verify::<Entry>()).await??;
        Test::Ok(())
    })
    .await??;
    // A rule belongs to the table, including rows in other regions.
    for region in ["ca", "us"] {
        let stale = app
            .scope(
                Entry {
                    id: 10,
                    text: "Old host".into(),
                }
                .save(),
            )
            .with(home.clone())
            .with(member("east"))
            .with(Region(region))
            .await?;
        assert!(
            matches!(stale, Err(e) if matches!(e.reason, Error::Incompatible)),
            "changed the wrong container"
        );
    }

    // Hold a real writer lock while the owner retires this location.
    let (ready, locked) = std::sync::mpsc::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let guard = owned.clone();
    let postgres = dedicated.provider == "postgres";
    let holding = std::thread::spawn(move || {
        block_on(guard.transaction(move |session| {
            if postgres {
                session.execute(
                    "LOCK TABLE entries__k_sbranch_east__k_parchive IN ACCESS EXCLUSIVE MODE",
                    &[],
                )?;
            }
            ready.send(()).unwrap();
            wait.recv_timeout(std::time::Duration::from_secs(10))
                .unwrap();
            Ok(())
        }))
    });
    locked.recv_timeout(std::time::Duration::from_secs(10))?;
    archived.text = "finished in place".into();
    {
        let mut pending = Box::pin(
            app.scope(in_archive(archived.save()))
                .with(home.clone())
                .with(member("east"))
                .with(Region("ca")),
        );
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        assert!(pending.as_mut().poll(&mut cx).is_pending());
        app.run(|db: &Databases| db.retire(PRIVATE))??;
        release.send(())?;
        holding.join().unwrap()?;
        pending.await???;
    }
    let stored = owned
        .run(|s| s.query("SELECT __kor_scope_region, text FROM entries__k_sbranch_east__k_parchive ORDER BY __kor_scope_region", &[]))
        .await?;
    assert_eq!(
        stored,
        [("ca", "finished in place"), ("us", "history")].map(|(region, text)| vec![
            kor_data_relational::Value::Bytes(region.as_bytes().to_vec()),
            kor_data_relational::Value::Text(text.into()),
        ])
    );
    assert!(
        matches!(app.scope(in_archive(archived.save())).with(home).with(member("east")).with(Region("ca")).await??,
        Err(kor_data::Refused { reason: Error::UnknownStore(name), .. }) if name==PRIVATE)
    );
    Ok(())
}
