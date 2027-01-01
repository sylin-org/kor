#![forbid(unsafe_code)]
use futures_executor::block_on;
use kor::prelude::*;
use kor_data::{
    Database, Error, Outcome, Record, Store, manage, partition, rollback, transaction, with,
};

type Test = Result<(), Box<dyn std::error::Error>>;

#[entity]
struct Letter {
    id: i64,
    title: String,
}

fn letter(id: i64) -> Letter {
    Letter {
        id,
        title: "Open".into(),
    }
}

#[test]
fn sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    let path = dir.path().join("letters.sqlite");
    block_on(contract(
        Database::new("sqlite", path.to_string_lossy().into_owned()).create_if_missing(),
    ))?;
    dir.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(contract(
        Database::new("postgres", std::env::var("KOR_TEST_POSTGRES")?).create_if_missing(),
    ))
}

async fn contract(db: Database) -> Test {
    let app = kor::app!(using = [manage::<Letter>()])?.with(db).build()?;
    app.scope(async {
        let result: Outcome<()> = transaction(async {
            letter(1).save().await?;
            rollback("Not ready")
        })
        .await?;
        assert!(matches!(result, Outcome::RolledBack(_)));
        // Aborting the first use must leave no cached success for rolled-back DDL.
        let mut original = letter(1).save().await?;
        original.title = "Closed".into();

        let cancel: Outcome<()> = transaction(async {
            with(partition("cold"), async {
                original.save().await?;
                Ok(())
            })
            .await?;
            assert_eq!(
                Letter::require(1).await?.title,
                "Open",
                "the scoped save changed the source"
            );
            assert_eq!(
                with(partition("cold"), Letter::require(1)).await?.title,
                "Closed"
            );
            rollback("Not approved")
        })
        .await?;
        assert!(matches!(cancel, Outcome::RolledBack(_)));
        assert_eq!(Letter::require(1).await?.title, "Open");

        with(partition("cold"), async {
            original.save().await?;
            Ok(())
        })
        .await?;
        assert_eq!(Letter::require(1).await?.title, "Open");
        original.title = "Re-opened".into();
        with(partition("cold"), async {
            original.save().await?;
            Ok(())
        })
        .await?;
        assert_eq!(Letter::require(1).await?.title, "Open");
        original.save().await?;
        assert_eq!(Letter::require(1).await?.title, "Re-opened");
        assert_eq!(
            with(partition("cold"), Letter::require(1)).await?.title,
            "Re-opened"
        );

        transaction(async {
            with(partition("archive"), async {
                original.save().await?;
                Ok(())
            })
            .await?;
            original.delete().await?;
            Ok(())
        })
        .await?;
        assert!(Letter::find(1).await?.is_none());
        assert_eq!(
            with(partition("archive"), Letter::require(1)).await?.title,
            "Re-opened"
        );
        let mut letter = letter(2).save().await?;
        letter.title = "Updated".into();
        letter.save().await?;
        letter.title = "Dispatched".into();
        let mut moved = letter
            .move_to(partition("archive"))
            .await
            .expect("could not move an edited letter");
        assert!(Letter::find(2).await?.is_none());
        assert_eq!(
            with(partition("archive"), Letter::require(2)).await?.title,
            "Dispatched"
        );
        moved.title = "Delivered".into();
        with(
            partition("archive"),
            transaction(async {
                moved.save().await?;
                Ok(())
            }),
        )
        .await?;
        let same = Letter {
            id: 3,
            title: "Home".into(),
        }
        .save()
        .await?;
        let same = same.move_to(kor_data::unpartitioned()).await?;
        assert_eq!(same.id, 3);
        assert!(Letter::find(3).await?.is_some());
        let result: Outcome<()> = transaction(async {
            same.move_to(partition("archive")).await?;
            assert!(Letter::find(3).await?.is_none());
            rollback("Leave it here")
        })
        .await?;
        assert!(matches!(result, Outcome::RolledBack(_)));
        assert!(Letter::find(3).await?.is_some());
        assert!(with(partition("archive"), Letter::find(3)).await?.is_none());

        let mut live = Letter {
            id: 2,
            title: "New".into(),
        }
        .save()
        .await?;
        transaction(async {
            let conflict = live.move_to(partition("archive")).await.err().unwrap();
            assert!(matches!(conflict.reason, Error::Conflict));
            live = conflict.proposal;
            live.title = "Still here".into();
            live.save().await?;
            Ok(())
        })
        .await?;
        assert_eq!(Letter::require(2).await?.title, "Still here");
        assert_eq!(
            with(partition("archive"), Letter::require(2)).await?.title,
            "Delivered"
        );
        Test::Ok(())
    })
    .await?
}

#[test]
fn a_handled_removal_failure_undoes_the_destination_insert() -> Test {
    let dir = p1_relational::scratch()?;
    let path = dir.path().join("refusal.sqlite");
    let app = kor::app!(using = [manage::<Letter>()])?
        .with(Database::new("sqlite", path.to_string_lossy().into_owned()).create_if_missing())
        .build()?;
    let mut draft = block_on(app.scope(letter(1).save()))??;
    draft.title = "Ready to archive".into();
    block_on(kor_data_sqlite::sqlite(&path).run(|session| {
        session.execute(
            "CREATE TRIGGER hold_letter BEFORE DELETE ON letters
             WHEN OLD.id = 1
             BEGIN SELECT RAISE(ABORT, 'pending review'); END",
            &[],
        )
    }))?;
    block_on(app.scope(async {
        transaction(async {
            let failure = draft.move_to(partition("archive")).await.err().unwrap();
            assert!(matches!(failure.reason, Error::InvalidValue), "{failure:?}");
            assert_eq!(failure.proposal.title, "Ready to archive");
            letter(2).save().await?;
            Ok(())
        })
        .await?;
        assert_eq!(Letter::require(1).await?.title, "Open");
        assert!(
            with(partition("archive"), Letter::find(1)).await?.is_none(),
            "failed move left a copy"
        );
        assert!(Letter::find(2).await?.is_some());
        Test::Ok(())
    }))??;
    dir.close()?;
    Ok(())
}

#[test]
fn one_transaction_does_not_open_a_second_database() -> Test {
    #[entity]
    struct Memo {
        id: i64,
    }
    const PRIMARY: Store = Store::named("primary");
    const OUTSIDE: Store = Store::named("outside");
    let dir = p1_relational::scratch()?;
    let outside = dir.path().join("outside.sqlite");
    let config = |name: &str| {
        Database::new(
            "sqlite",
            dir.path().join(name).to_string_lossy().into_owned(),
        )
        .create_if_missing()
    };
    let app = kor::app!(
        using = [
            manage::<Letter>().prefer(PRIMARY),
            manage::<Memo>().prefer(OUTSIDE)
        ]
    )?
    .with(config("inner.sqlite").named(PRIMARY))
    .with(config("outside.sqlite").named(OUTSIDE))
    .build()?;
    block_on(app.scope(async {
        letter(1).save().await?;
        let result = transaction(async {
            letter(2).save().await?;
            Memo { id: 1 }.save().await?;
            Ok(())
        })
        .await;
        assert!(matches!(result, Err(Error::SplitTransaction)), "{result:?}");
        assert!(Letter::find(2).await?.is_none());
        assert!(!outside.exists());
        Test::Ok(())
    }))??;
    dir.close()?;
    Ok(())
}

#[test]
fn saves_follow_the_current_partition_without_an_implicit_edit_condition() -> Test {
    let dir = p1_relational::scratch()?;
    let path = dir.path().join("ordinary.sqlite");
    let app = kor::app!(using = [manage::<Letter>()])?
        .with(Database::new("sqlite", path.to_string_lossy().into_owned()).create_if_missing())
        .build()?;
    block_on(app.scope(async {
        let original: Letter = letter(42).save().await?;
        let mut first: Letter = Letter::require(42).await?;
        let mut second: Letter = Letter::query(|l| l.id == 42).first().await?.unwrap();
        first.title = "First".into();
        first.save().await?;
        second.title = "Second".into();
        second
            .save()
            .await
            .expect("ordinary save demanded an old revision");
        assert_eq!(Letter::require(42).await?.title, "Second");
        with(partition("archive"), async {
            original.save().await?;
            Ok(())
        })
        .await?;
        assert_eq!(
            with(partition("archive"), Letter::require(42)).await?.title,
            "Open"
        );
        assert_eq!(Letter::require(42).await?.title, "Second");
        Test::Ok(())
    }))??;
    dir.close()?;
    Ok(())
}
