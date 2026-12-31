#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::App;
use kor::prelude::*;
use kor_data::{Error, Manage, Record, Tenant};
use kor_data_relational::{Database, Dialect, Error as RelationalError, SchemaChange};
use std::sync::Barrier;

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

#[entity]
struct Customer {
    #[unique]
    email: String,
}

const EMAIL: &str = "buyer@example.org";

fn race(first: &App, second: &App) -> (CustomerId, Customer) {
    let start = Barrier::new(2);
    let create = |app: &App| {
        let draft = new!(Customer {
            email: EMAIL.into()
        });
        let id = draft.id;
        start.wait();
        match block_on(app.scope(draft.save()).with(Tenant(1))).unwrap() {
            Ok(saved) => {
                assert_eq!(saved.id, id);
                Ok(id)
            }
            Err(refused) => {
                assert!(matches!(refused.reason, Error::Conflict));
                assert_eq!(refused.proposal.id, id);
                assert_eq!(refused.proposal.email, EMAIL);
                Err(refused.proposal)
            }
        }
    };
    std::thread::scope(|threads| {
        let a = threads.spawn(|| create(first));
        let b = threads.spawn(|| create(second));
        match (a.join().unwrap(), b.join().unwrap()) {
            (Ok(id), Err(draft)) | (Err(draft), Ok(id)) => (id, draft),
            _ => panic!("expected one customer and one recoverable conflict"),
        }
    })
}

async fn contract(db: Database) -> Test {
    catalog(&db).await?;
    for name in [None, Some("shop buyers")] {
        let table = || match name {
            None => db.table::<Customer>(),
            Some(name) => db.named_table::<Customer>(name),
        };
        let initial = table()?;
        assert_eq!(initial.name(), name.unwrap_or("customers"));
        assert_eq!(initial.ensure().await?, SchemaChange::Created);
        let first = App::builder().store(initial).build()?;
        let second = App::builder().store(table()?).build()?;
        let (winner, draft) = race(&first, &second);
        assert_ne!(winner, draft.id);

        let reopened = table()?;
        assert_eq!(reopened.ensure().await?, SchemaChange::Unchanged);
        let app = App::builder().store(reopened).build()?;
        app.scope(async {
            let customers = Customer::query(|c| c.email == EMAIL).all().await?;
            assert_eq!(customers.len(), 1);
            assert_eq!(customers[0].id, winner);
            assert!(Customer::find(draft.id).await?.is_none());

            let mut other = new!(Customer {
                email: "other@example.org".into()
            })
            .save()
            .await?;
            other.email = EMAIL.into();
            assert!(matches!(other.save().await, Err(Error::Conflict)));
            assert_eq!(other.email, EMAIL);
            let replacement = Customer {
                id: other.id,
                email: EMAIL.into(),
            };
            let refused = replacement.upsert().await.err().unwrap();
            assert!(matches!(refused.reason, Error::Conflict));
            assert_eq!(refused.proposal.id, other.id);
            assert_eq!(
                Customer::require(other.id).await?.email,
                "other@example.org"
            );
            assert_eq!(Customer::require(winner).await?.email, EMAIL);
            Test::Ok(())
        })
        .with(Tenant(1))
        .await??;

        app.scope(async {
            let accepted = draft.save().await?;
            assert_eq!(Customer::require(accepted.id).await?.email, EMAIL);
            assert!(Customer::find(winner).await?.is_none());
            Test::Ok(())
        })
        .with(Tenant(2))
        .await??;
    }
    Ok(())
}

#[entity]
struct Alias {
    id: i64,
    #[unique]
    nickname: String,
}

#[entity]
struct LegacyAlias {
    id: i64,
    nickname: String,
}

#[entity]
struct OptionalAlias {
    id: i64,
    #[unique]
    nickname: Option<String>,
}

async fn catalog(db: &Database) -> Test {
    assert!(matches!(
        db.table::<OptionalAlias>(),
        Err(RelationalError::Unsupported)
    ));
    let table = || db.named_table::<Alias>("aliases");
    let mapped = table()?;
    mapped.ensure().await?;
    let original = db.run(|s| s.unique_keys("aliases")).await?;
    assert_eq!(original, [vec!["__kor_tenant", "nickname"]]);
    assert_eq!(mapped.ensure().await?, SchemaChange::Unchanged);
    assert_eq!(db.run(|s| s.unique_keys("aliases")).await?, original);
    let app = App::builder().store(mapped).build()?;

    // Rebuild the same empty table without its unique constraint.
    // Leave the installed writer requirements intact.
    let physical = match db.dialect() {
        Dialect::SqliteHeadless => {
            "CREATE TABLE aliases (
            __kor_tenant INTEGER NOT NULL, __kor_revision INTEGER NOT NULL,
            id INTEGER NOT NULL, nickname TEXT NOT NULL, PRIMARY KEY (__kor_tenant,id)) STRICT"
        }
        Dialect::Postgres => {
            r#"CREATE TABLE aliases (
            __kor_tenant BIGINT NOT NULL, __kor_revision BIGINT NOT NULL,
            id BIGINT NOT NULL, nickname TEXT COLLATE "C" NOT NULL, PRIMARY KEY (__kor_tenant,id))"#
        }
        _ => return Err(RelationalError::Unsupported.into()),
    };
    db.transaction(move |s| {
        s.execute("DROP TABLE aliases", &[])?;
        s.execute(physical, &[])
    })
    .await?;
    assert_eq!(table()?.ensure().await, Err(RelationalError::Schema));
    assert!(db.run(|s| s.unique_keys("aliases")).await?.is_empty());
    // The old model now matches the weakened catalog. Its writer must
    // still match the original declaration that went with the table.
    let legacy = db.named_table::<LegacyAlias>("aliases")?;
    legacy.verify().await?;
    let old = App::builder().store(legacy).build()?;
    let stale = old
        .scope(
            LegacyAlias {
                id: 1,
                nickname: "River".into(),
            }
            .save(),
        )
        .await?
        .err()
        .unwrap();
    assert!(matches!(stale.reason, Error::Incompatible));
    let draft = Alias {
        id: 10,
        nickname: "River".into(),
    };
    let refused = app.scope(draft.save()).await?.err().unwrap();
    assert!(
        matches!(refused.reason, Error::Provider(ref e) if e.downcast_ref() == Some(&RelationalError::Schema))
    );
    for definition in [
        "(nickname)",
        "(__kor_tenant, nickname) WHERE id > 0",
        "(__kor_tenant, lower(nickname))",
        match db.dialect() {
            Dialect::SqliteHeadless => "(__kor_tenant, nickname COLLATE NOCASE)",
            Dialect::Postgres => "(__kor_tenant, nickname text_pattern_ops)",
            _ => unreachable!(),
        },
    ] {
        db.run(move |s| {
            s.execute(
                &format!("CREATE UNIQUE INDEX claims ON aliases {definition}"),
                &[],
            )
        })
        .await?;
        assert_eq!(
            table()?.verify().await,
            Err(RelationalError::Schema),
            "{definition}"
        );
        db.run(|s| s.execute("DROP INDEX claims", &[])).await?;
    }
    db.run(|s| {
        s.execute(
            "CREATE UNIQUE INDEX claims ON aliases (__kor_tenant, nickname)",
            &[],
        )
    })
    .await?;
    assert_eq!(table()?.ensure().await?, SchemaChange::Unchanged);
    app.scope(refused.proposal.save()).await??;
    app.scope(
        Alias {
            id: 11,
            nickname: "river".into(),
        }
        .save(),
    )
    .await??;
    Ok(())
}
