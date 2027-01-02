#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Record};
use kor_data_relational::{Database, Error as SqlError, Value};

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

#[value]
enum Phase {
    #[linqr(rename = "owner's review")]
    Review,
    #[linqr(rename = "approved")]
    Approved,
}

#[entity]
struct Article {
    id: i64,
    phase: Phase,
    previous: Option<Phase>,
}

async fn contract(db: Database) -> Test {
    let table = db.named_table::<Article>("symbol_articles")?;
    table.ensure().await?;
    let app = App::builder().store(table).build()?;
    app.scope(async {
        for (id, phase, previous) in [
            (1, Phase::Approved, Some(Phase::Review)),
            (2, Phase::Review, None),
        ] {
            Article {
                id,
                phase,
                previous,
            }
            .save()
            .await?;
        }
        // The declared order differs from both key order and text order.
        let ordered = || Article::records().order_by(|a| a.phase);
        assert_eq!(
            ordered().select(|a| a.phase).all().await?,
            [Phase::Review, Phase::Approved]
        );
        assert_eq!(
            ordered().select(|a| a.previous).all().await?,
            [None, Some(Phase::Review)]
        );
        let pending = Article::query(|a| a.phase < Phase::Approved)
            .select(|a| a.id)
            .all()
            .await?;
        assert_eq!(pending, [2]);
        let mut article = Article::query(|a| a.phase == Phase::Review)
            .first()
            .await?
            .unwrap();
        assert_eq!(article.id, 2);
        assert_eq!(article.previous, None);
        article.previous = Some(article.phase);
        article.phase = Phase::Approved;
        article.save().await?;
        Test::Ok(())
    })
    .await??;

    let stored = db
        .run(|s| {
            s.query(
                "SELECT phase, previous FROM symbol_articles WHERE id = 2",
                &[],
            )
        })
        .await?;
    assert_eq!(
        stored,
        [vec![
            Value::Text("approved".into()),
            Value::Text("owner's review".into())
        ]]
    );
    check_mapping(&db).await?;

    // A stored Rust variant name is unknown when its symbol was renamed.
    db.run(|s| {
        s.execute(
            "UPDATE symbol_articles SET previous = 'Review' WHERE id = 2",
            &[],
        )
    })
    .await?;
    app.scope(async {
        assert!(matches!(
            Article::get(2).require().await,
            Err(Error::Decode)
        ));
        let row = || Article::query(|a| a.id == 2);
        assert!(matches!(
            row().select(|a| a.previous).all().await,
            Err(Error::Decode)
        ));
        assert_eq!(row().select(|a| a.phase).all().await?, [Phase::Approved]);
        Test::Ok(())
    })
    .await??;
    Ok(())
}

async fn check_mapping(db: &Database) -> Test {
    #[value]
    enum Reordered {
        #[linqr(rename = "approved")]
        Approved,
        #[linqr(rename = "owner's review")]
        Review,
    }
    #[entity]
    struct Changed {
        id: i64,
        phase: Reordered,
        previous: Option<Phase>,
    }
    let changed = db.named_table::<Changed>("symbol_articles")?;
    assert_eq!(changed.ensure().await, Err(SqlError::Incompatible));

    #[value]
    enum Invalid {
        #[linqr(rename = "bad\0label")]
        Bad,
    }
    #[entity]
    struct InvalidArticle {
        id: i64,
        phase: Invalid,
    }
    assert!(matches!(
        db.table::<InvalidArticle>(),
        Err(SqlError::Unsupported)
    ));
    Ok(())
}
