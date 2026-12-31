#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::App;
use kor_data::{Manage, Record, rules};
use kor_data_relational::{Database, Dialect, Error, SchemaChange};
use linqr::policy::Policy;
use p1_domain::Todo;
use std::sync::Arc;

type Test = Result<(), Box<dyn std::error::Error>>;

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(approval(
        p1_relational::sqlite(dir.path()).with_legacy_tenants(),
    ))?;
    dir.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(approval(p1_relational::postgres().with_legacy_tenants()))
}

async fn approval(db: Database) -> Test {
    let table = Arc::new(db.named_table::<Todo>("approved_todos")?);
    let app = App::builder()
        .store_shared(table.clone())
        .with(p1_completion::rules()?)
        .build()?;
    let completion = app.run(rules::<Todo>)??;
    assert!(!completion.is_empty());
    let before = db.run(|s| s.columns("__kor_writers")).await?;
    assert_eq!(table.verify_with(&completion).await, Err(Error::Schema));
    assert!(db.run(|s| s.columns("approved_todos")).await?.is_empty());

    // A compatible table supplied by another application has no KoR writer.
    let ddl = match db.dialect() {
        Dialect::SqliteHeadless => {
            "CREATE TABLE legacy_todos (
            __kor_tenant INTEGER NOT NULL, __kor_revision INTEGER NOT NULL,
            id BLOB NOT NULL, title TEXT NOT NULL, done INTEGER NOT NULL,
            PRIMARY KEY (__kor_tenant, id)) STRICT"
        }
        Dialect::Postgres => {
            r#"CREATE TABLE legacy_todos (
            __kor_tenant BIGINT NOT NULL, __kor_revision BIGINT NOT NULL,
            id UUID NOT NULL, title TEXT COLLATE "C" NOT NULL, done BOOLEAN NOT NULL,
            PRIMARY KEY (__kor_tenant, id))"#
        }
        _ => return Err(Error::Unsupported.into()),
    };
    db.run(move |s| s.execute(ddl, &[])).await?;
    let legacy = db.named_table::<Todo>("legacy_todos")?;
    legacy.verify().await?;
    assert_eq!(
        legacy.verify_with(&completion).await,
        Err(Error::Incompatible)
    );
    assert_eq!(db.run(|s| s.columns("__kor_writers")).await?, before);

    assert_eq!(table.ensure_with(&completion).await?, SchemaChange::Created);
    assert!(
        db.run(|s| s.query(
            "SELECT model FROM __kor_writers WHERE model = 'legacy_todos'",
            &[]
        ))
        .await?
        .is_empty()
    );
    table.verify_with(&completion).await?;

    // Keep the mapping and predicate shape identical. Only the literal changes.
    let changed = Policy::<Todo>::new().must("completed_title", "Reserved title.", |t| {
        !t.done || t.title != "Reserved"
    })?;
    assert_eq!(table.verify_with(&changed).await, Err(Error::Incompatible));
    table.change_rules(&completion, &changed).await?;
    assert_eq!(
        table.verify_with(&completion).await,
        Err(Error::Incompatible)
    );
    table.verify_with(&changed).await?;

    // The previous verification cannot authorize a later write.
    let draft = p1_records::task("Market", false);
    let id = draft.id;
    let refused = app.scope(draft.save()).await?.err().unwrap();
    assert!(matches!(refused.reason, kor_data::Error::Incompatible));
    assert!(app.scope(Todo::find(id)).await??.is_none());
    Ok(())
}
