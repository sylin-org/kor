#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor_data_relational::{Database, Dialect, Error, SchemaChange, Value};
use p1_domain::{Country, Todo, TodoId};

#[cfg(feature = "sqlite")]
#[test]
fn file() {
    let dir = p1_relational::scratch().unwrap();
    let db = p1_relational::sqlite(dir.path()).with_legacy_tenants();
    assert_eq!(
        block_on(db.table::<Todo>().unwrap().verify()),
        Err(Error::Unavailable)
    );
    assert!(
        !dir.path().join("records.sqlite").exists(),
        "inspection created a file"
    );
    // An existing, empty file is accessible but has no matching table.
    block_on(db.run(|_| Ok(()))).unwrap();
    block_on(contract(db.clone())).unwrap();
    block_on(async {
        for (column, key) in [(" COLLATE NOCASE", ""), ("", " COLLATE NOCASE")] {
            let sql = format!(
                "CREATE TABLE incompatible (
                __kor_tenant INTEGER NOT NULL, __kor_revision INTEGER NOT NULL,
                code TEXT{column} NOT NULL, name TEXT NOT NULL,
                PRIMARY KEY (__kor_tenant, code{key})) STRICT"
            );
            db.run(move |s| s.execute(&sql, &[])).await.unwrap();
            let table = db.named_table::<Country>("incompatible").unwrap();
            assert_eq!(table.verify().await, Err(Error::Schema));
            db.run(|s| s.execute("DROP TABLE incompatible", &[]))
                .await
                .unwrap();
        }
    });
    dir.close().unwrap();
}

#[cfg(feature = "postgres")]
#[test]
fn server() {
    block_on(contract(p1_relational::postgres().with_legacy_tenants())).unwrap();
}

async fn contract(db: Database) -> Result<(), Error> {
    let table = db.table::<Todo>()?;
    assert_eq!(table.name(), "todos");
    assert_eq!(table.verify().await, Err(Error::Schema));
    assert_eq!(table.ensure().await?, SchemaChange::Created);
    table.verify().await?;
    let wrong = db.named_table::<Country>("todos")?;
    assert_eq!(wrong.ensure().await, Err(Error::Schema));
    let named = db.named_table::<Country>("countries by code")?;
    assert_eq!(named.ensure().await?, SchemaChange::Created);
    named.verify().await?;

    let id = TodoId::fresh().0;
    let (key, flag, insert) = match db.dialect() {
        Dialect::SqliteHeadless => (
            Value::Bytes(id.to_bytes().into()),
            Value::I64(0),
            "INSERT INTO todos (__kor_tenant, __kor_revision, id, title, done) VALUES (?1,?2,?3,?4,?5)",
        ),
        Dialect::Postgres => (
            Value::Uuid(id.as_u128()),
            Value::Bool(false),
            "INSERT INTO todos (__kor_tenant, __kor_revision, id, title, done) VALUES ($1,$2,$3,$4,$5)",
        ),
        _ => return Err(Error::Unsupported),
    };
    let values = vec![
        Value::I64(1),
        Value::I64(1),
        key,
        Value::Text("The author's draft".into()),
        flag,
    ];
    let first = values.clone();
    let worker = std::thread::current().id();
    let rollback = db
        .transaction(move |session| {
            assert_ne!(worker, std::thread::current().id());
            assert_eq!(session.execute(insert, &first)?, 1);
            Err::<(), _>(Error::InvalidValue)
        })
        .await;
    assert_eq!(rollback, Err(Error::InvalidValue));
    let read = "SELECT __kor_tenant, __kor_revision, id, title, done FROM todos";
    assert!(db.run(move |s| s.query(read, &[])).await?.is_empty());

    let second = values.clone();
    let count = db.transaction(move |s| s.execute(insert, &second)).await?;
    assert_eq!(count, 1);
    let duplicate = values.clone();
    assert_eq!(
        db.transaction(move |s| s.execute(insert, &duplicate)).await,
        Err(Error::Unique)
    );
    assert_eq!(table.ensure().await?, SchemaChange::Unchanged);
    assert_eq!(db.run(move |s| s.query(read, &[])).await?, [values]);
    Ok(())
}
