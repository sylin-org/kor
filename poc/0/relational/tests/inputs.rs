#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]
use futures_executor::block_on;
use kor::prelude::*;
use kor_data::{Manage, Record};
use kor_data_relational::{Database, Error, Value};
use p1_questions::{
    Stock::{Catalog, Shelf},
    matching,
};

type Test = Result<(), Box<dyn std::error::Error>>;

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    verify(p1_relational::sqlite(dir.path()))
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    verify(p1_relational::postgres())
}

fn verify(db: Database) -> Test {
    #[value]
    struct Draft {
        subject: String,
    }
    #[entity]
    struct Collision {
        id: i64,
        draft: Draft,
        draft_subject: String,
    }
    #[entity]
    struct Duplicate {
        id: i64,
        #[linqr(note("relational", "column", "ID"))]
        title: String,
    }
    assert!(matches!(
        db.named_table::<Collision>("nested"),
        Err(Error::Schema)
    ));
    assert!(matches!(
        db.named_table::<Duplicate>("duplicate"),
        Err(Error::Schema)
    ));

    #[entity]
    struct Article {
        id: i64,
        #[linqr(note("relational", "column", "caption"))]
        title: String,
        draft: Draft,
    }
    let table = db.named_table::<Article>("__kor_source")?;
    block_on(table.ensure())?;
    let app = kor::App::builder().store(table).build()?;
    block_on(app.scope(async {
        for id in 1..=3 {
            Article {
                id,
                title: format!("item {id}"),
                draft: Draft {
                    subject: "unread".into(),
                },
            }
            .save()
            .await?;
        }
        let titles = Article::records()
            .order_by(|a| a.id)
            .take(2)
            .query(|a| a.id > 1)
            .select(|a| a.title)
            .all()
            .await?;
        assert_eq!(titles, ["item 2"]);
        Test::Ok(())
    }))??;

    let dialect = db.dialect();
    block_on(db.run(move |s| {
        s.execute("CREATE TEMP TABLE catalog(id BIGINT PRIMARY KEY)", &[])?;
        s.execute(
            "CREATE TEMP TABLE stock(shelf BIGINT, id BIGINT, PRIMARY KEY(shelf,id))",
            &[],
        )?;
        s.execute("INSERT INTO catalog VALUES (1), (2), (3)", &[])?;
        s.execute("INSERT INTO stock VALUES (7,1), (7,2), (8,1), (8,3)", &[])?;
        for (left, right, ids) in [
            (Catalog, Catalog, vec![1, 2, 3]),
            (Shelf(Some(7)), Catalog, vec![1, 2]),
            (Catalog, Shelf(Some(8)), vec![1, 3]),
            (Shelf(Some(7)), Shelf(Some(7)), vec![1, 2]),
            (Shelf(Some(9)), Shelf(Some(9)), vec![]),
        ] {
            let (sql, values) = matching(dialect, left, right).unwrap();
            assert_eq!(
                s.query(&sql, &values)?,
                ids.into_iter()
                    .map(|id| vec![Value::I64(id)])
                    .collect::<Vec<_>>()
            );
        }
        assert!(s.execute("INSERT INTO stock VALUES (7,1)", &[]).is_err());
        Ok(())
    }))?;
    Ok(())
}
