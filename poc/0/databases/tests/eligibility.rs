#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::{
    App, Contribution, assemble,
    linqr::{ScopeExt, policy::Policy},
    prelude::*,
};
use kor_data::{Database, Error, Record, Store, WriteQuery, manage, provider::GroupLimit};
use kor_data_relational::Value;
use kor_data_sqlite::sqlite;
use std::{convert::Infallible, num::NonZeroUsize, path::Path};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
const HOME: Store = Store::named("home");
const COLD: Store = Store::named("cold");

#[entity]
struct Folder {
    id: i64,
    parent: i64,
}

// Each operator limits how many inputs they can reconcile if a commit reply goes missing.
struct RecoveryBudget(NonZeroUsize);

fn ceiling(budgets: &[Contribution<'_, RecoveryBudget>]) -> Result<GroupLimit, Infallible> {
    Ok(GroupLimit(
        budgets
            .iter()
            .map(|b| b.value.0)
            .min()
            .unwrap_or(NonZeroUsize::MAX),
    ))
}

fn host(dir: &Path, budgets: &[usize]) -> Test<App> {
    let file = |name: Store| {
        Database::new("sqlite", dir.join(name.name()).to_string_lossy())
            .named(name)
            .create_if_missing()
    };
    let policy =
        Policy::<Folder>::new().must("parent", "Use a positive parent key", |p| p.parent > 0)?;
    let mut host = kor::app!(using = [manage::<Folder>()])?
        .with(policy)
        .with(file(HOME))
        .with(file(COLD));
    if !budgets.is_empty() {
        host = host.with(assemble(ceiling)).context_from::<GroupLimit>();
        for &limit in budgets {
            host = host.with(RecoveryBudget(limit.try_into()?));
        }
    }
    Ok(host.build()?)
}

async fn seed(dir: &Path) -> Test {
    assert!(Folder::all().with(HOME).await?.is_empty());
    // Key zero violates the destination policy.
    sqlite(dir.join(HOME.name()))
        .run(|s| {
            s.execute(
                "WITH RECURSIVE ids(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM ids WHERE i < 40)
                 INSERT INTO folders (__kor_revision, id, parent) SELECT 7, i, i FROM ids",
                &[],
            )
        })
        .await?;
    Ok(())
}

async fn stored(dir: &Path, store: Store) -> Test<Vec<Vec<Value>>> {
    Ok(sqlite(dir.join(store.name()))
        .run(|s| {
            s.query(
                "SELECT id, parent, __kor_revision FROM folders ORDER BY id",
                &[],
            )
        })
        .await?)
}

fn row(id: i64, parent: i64, revision: i64) -> Vec<Value> {
    vec![Value::I64(id), Value::I64(parent), Value::I64(revision)]
}

#[test]
fn one_insert_respects_both_the_provider_and_the_solution_ceiling() -> Test {
    for (budgets, confirmed) in [
        (&[][..], 32),
        (&[1], 33),
        (&[64], 32),
        (&[10, 16], 30),
        (&[16, 10], 30),
    ] {
        let dir = p1_relational::scratch()?;
        let app = host(dir.path(), budgets)?;
        block_on(app.scope(async {
            seed(dir.path()).await?;
            Folder {
                id: 34,
                parent: 900,
            }
            .insert()
            .with(COLD)
            .await?;
            let visible = Folder::records().seal(&Folder::rule(|p| p.id > 0));
            let stopped = visible
                .query(|p| p.id <= 36)
                .order_by(|p| p.id)
                .with(HOME)
                .insert()
                .with(COLD)
                .await
                .unwrap_err();
            assert!(matches!(stopped.reason, Error::Conflict));
            assert_eq!(stopped.uncertain, 0);
            assert_eq!(stopped.confirmed, confirmed, "budgets {budgets:?}");
            let mut expected: Vec<_> = (1..=confirmed as i64).map(|id| row(id, id, 1)).collect();
            expected.push(row(34, 900, 1));
            assert_eq!(stored(dir.path(), COLD).await?, expected);
            let originals: Vec<_> = (0..=40).map(|id| row(id, id, 7)).collect();
            assert_eq!(stored(dir.path(), HOME).await?, originals);
            Test::Ok(())
        }))??;
    }
    Ok(())
}

#[test]
fn grouped_saves_use_the_destination_revision_and_respect_the_model_policy() -> Test {
    let dir = p1_relational::scratch()?;
    let app = host(dir.path(), &[10])?;
    block_on(app.scope(async {
        seed(dir.path()).await?;
        COLD.scope(async {
            Folder { id: 1, parent: 90 }.insert().await?;
            Folder { id: 2, parent: 80 }
                .insert()
                .await?
                .delete()
                .await?;
            Test::Ok(())
        })
        .await??;

        let denied = Folder::records()
            .order_by(|p| p.id)
            .with(HOME)
            .save()
            .with(COLD)
            .await
            .unwrap_err();
        assert!(matches!(denied.reason, Error::Rejected(codes) if codes == ["parent"]));
        assert_eq!((denied.confirmed, denied.uncertain), (0, 0));
        assert_eq!(stored(dir.path(), COLD).await?, [row(1, 90, 1)]);

        let copy = || {
            Folder::query(|p| p.id > 0 && p.id < 4)
                .order_by(|p| p.id)
                .with(HOME)
                .save()
                .with(COLD)
        };
        assert_eq!(copy().await?, 3);
        // Replacement increments the existing revision. Recreation and a
        // new key use the seed advanced by deletion, never the source's 7.
        assert_eq!(
            stored(dir.path(), COLD).await?,
            [row(1, 1, 2), row(2, 2, 3), row(3, 3, 3)]
        );

        // An exhausted revision suppresses one RETURNING row. Neither of
        // the other two replacements may survive a refused group.
        sqlite(dir.path().join(COLD.name()))
            .run(|s| {
                s.execute(
                    "UPDATE folders SET __kor_revision=?1 WHERE id=2",
                    &[Value::I64(i64::MAX)],
                )
            })
            .await?;
        let stopped = copy().await.unwrap_err();
        assert!(matches!(stopped.reason, Error::InvalidValue));
        assert_eq!((stopped.confirmed, stopped.uncertain), (0, 0));
        assert_eq!(
            stored(dir.path(), COLD).await?,
            [row(1, 1, 2), row(2, 2, i64::MAX), row(3, 3, 3)]
        );
        Test::Ok(())
    }))?
}

#[test]
fn a_later_input_cannot_supply_a_missing_parent() -> Test {
    let dir = p1_relational::scratch()?;
    let app = host(dir.path(), &[10])?;
    block_on(app.scope(async {
        for id in [1, 2] {
            Folder { id, parent: 2 }.insert().with(HOME).await?;
        }
        assert!(Folder::all().with(COLD).await?.is_empty());
        sqlite(dir.path().join(COLD.name()))
            .transaction(|s| {
                s.execute("DROP TABLE folders", &[])?;
                s.execute(
                    "CREATE TABLE folders (__kor_revision INTEGER NOT NULL,
                    id INTEGER NOT NULL PRIMARY KEY,
                    parent INTEGER NOT NULL REFERENCES folders(id)) STRICT",
                    &[],
                )?;
                // SQLite checks this constraint at statement end. One VALUES list
                // accepts the same child-first input that two statements reject.
                assert_eq!(
                    s.execute("INSERT INTO folders VALUES (1,1,2),(1,2,2)", &[])?,
                    2
                );
                s.execute("DELETE FROM folders", &[])?;
                Ok(())
            })
            .await?;
        let denied = Folder::records()
            .order_by(|f| f.id)
            .with(HOME)
            .insert()
            .with(COLD)
            .await
            .unwrap_err();
        assert!(matches!(denied.reason, Error::InvalidValue), "{denied:?}");
        assert_eq!((denied.confirmed, denied.uncertain), (0, 0));
        assert!(stored(dir.path(), COLD).await?.is_empty());
        let accepted = Folder::records()
            .order_by(|f| f.id.desc())
            .with(HOME)
            .insert()
            .with(COLD)
            .await?;
        assert_eq!(accepted, 2);
        assert_eq!(
            stored(dir.path(), COLD).await?,
            [row(1, 2, 1), row(2, 2, 1)]
        );
        Test::Ok(())
    }))?
}
#[test]
fn a_schema_can_explicitly_defer_a_reference_until_commit() -> Test {
    let dir = p1_relational::scratch()?;
    let app = host(dir.path(), &[])?;
    block_on(app.scope(async {
        for id in [1, 2] {
            Folder { id, parent: 2 }.insert().with(HOME).await?;
        }
        Folder::all().with(COLD).await?;
        sqlite(dir.path().join(COLD.name()))
            .transaction(|s| {
                s.execute("DROP TABLE folders", &[])?;
                s.execute(
                    "CREATE TABLE folders (__kor_revision INTEGER NOT NULL,
                id INTEGER NOT NULL PRIMARY KEY,
                parent INTEGER NOT NULL REFERENCES folders(id)
                    DEFERRABLE INITIALLY DEFERRED) STRICT",
                    &[],
                )?;
                Ok(())
            })
            .await?;
        let copy = || {
            Folder::records()
                .order_by(|f| f.id)
                .with(HOME)
                .insert()
                .with(COLD)
        };
        // The declared check is per commit. With individual commits the
        // parent is still absent when the first transaction tries to finish.
        let refused = kor::Scope::current()?
            .carry(copy().into_future())
            .with(GroupLimit(NonZeroUsize::MIN))
            .await?
            .unwrap_err();
        assert_eq!((refused.confirmed, refused.uncertain), (0, 0));
        assert!(stored(dir.path(), COLD).await?.is_empty());
        assert_eq!(copy().await?, 2);
        assert_eq!(
            stored(dir.path(), COLD).await?,
            [row(1, 2, 1), row(2, 2, 1)]
        );
        Test::Ok(())
    }))?
}
