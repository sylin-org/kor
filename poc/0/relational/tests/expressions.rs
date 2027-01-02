#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::App;
use kor::prelude::entity;
use kor_data::{Manage, Record};
use kor_data_relational::Database;

type Test = Result<(), Box<dyn std::error::Error>>;

#[entity]
struct Label {
    #[key]
    number: u64,
    name: String,
}

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(lengths(p1_relational::sqlite(dir.path())))?;
    dir.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(lengths(p1_relational::postgres()))
}

async fn lengths(db: Database) -> Test {
    let labels = db.table::<Label>()?;
    labels.ensure().await?;
    let app = App::builder().store(labels).build()?;
    app.scope(async {
        let last = i64::MAX as u64;
        for (number, name) in [(1, "日本"), (last, "Perú")] {
            Label {
                number,
                name: name.into(),
            }
            .save()
            .await?;
        }
        assert_eq!(Label::get(last).require().await?.number, last);
        let ids = Label::query(|c| c.number > 1)
            .select(|c| c.number)
            .all()
            .await?;
        assert_eq!(ids, [last]);
        let bytes = Label::query(|c| c.name.len() > 5)
            .select(|c| c.name.len())
            .all()
            .await?;
        assert_eq!(bytes, ["日本".len()]);
        let chars = Label::query(|c| c.name.chars().count() > 2)
            .select(|c| c.name.chars().count())
            .all()
            .await?;
        assert_eq!(chars, ["Perú".chars().count()]);
        let large = i32::MAX as usize + 1;
        assert!(
            Label::query(|c| c.name.len() > large)
                .first()
                .await?
                .is_none()
        );
        Ok::<_, Box<dyn std::error::Error>>(())
    })
    .await?
}
