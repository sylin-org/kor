#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Conflict, Error, Manage, Record, Tenant};
use kor_data_relational::Database;
use linqr::entity::ColumnDef;
use linqr::guard::{AccessDecision, ColumnUsage, Guard, GuardContributor, GuardedError, Permit};
use std::num::NonZeroUsize;

type Test = Result<(), Box<dyn std::error::Error>>;

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(contract(
        p1_relational::sqlite(dir.path()).with_legacy_tenants(),
    ))?;
    dir.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(contract(p1_relational::postgres().with_legacy_tenants()))
}

#[entity]
struct Translation {
    #[key]
    article: i64,
    title: String,
    #[key]
    language: String,
    published: bool,
}

fn translation(article: i64, language: &str, title: &str, published: bool) -> Translation {
    Translation {
        article,
        language: language.into(),
        title: title.into(),
        published,
    }
}

#[test]
fn no_keys_do_no_work_and_a_partial_key_cannot_match_a_prefix() {
    use linqr::exec::KeyArg;
    struct Partial;
    impl KeyArg<(i64, String)> for Partial {
        fn push_key_scalars(self, out: &mut Vec<linqr::ir::Scalar>) {
            out.push(linqr::ir::Scalar::I64(1));
        }
    }
    block_on(async {
        let empty: [(i64, &str); 0] = [];
        assert!(Translation::find_many(empty).await.unwrap().is_empty());
        assert!(matches!(
            Translation::find_many([Partial]).await,
            Err(Error::InvalidValue)
        ));
    });
}

struct Deny(&'static str, ColumnUsage);
impl GuardContributor<()> for Deny {
    fn check_column(&self, column: &ColumnDef, usage: ColumnUsage, _: &()) -> AccessDecision {
        if column.path == [self.0] && usage == self.1 {
            AccessDecision::Deny("restricted".into())
        } else {
            AccessDecision::Permit
        }
    }
}

#[test]
fn checks_the_whole_row_and_each_key_filter_before_resolving_a_store() {
    for (field, usage) in [
        ("title", ColumnUsage::Project),
        ("article", ColumnUsage::Filter),
        ("language", ColumnUsage::Filter),
    ] {
        let permit = Permit::from_guard(Guard::new().with(Deny(field, usage)), ());
        let lookup = Translation::find_many([(1, "fr"), (2, "en")]).under(&permit);
        assert!(matches!(
            block_on(lookup.into_future()),
            Err(GuardedError::Denied(d)) if d.field == field && d.usage == usage
        ));
    }
}

async fn contract(db: Database) -> Test {
    for (name, source) in [
        ("batch_translations", db.clone()),
        (
            "batch_singles",
            db.clone().keys_per_query(NonZeroUsize::MIN),
        ),
    ] {
        let table = source.named_table::<Translation>(name)?;
        table.ensure().await?;
        let app = App::builder().store(table).build()?;
        app.scope(translation(3, "en", "Other tenant", true).save())
            .with(Tenant(2))
            .await??;
        app.scope(async {
            translation(1, "en", "Hello", true).save().await?;
            translation(1, "fr", "Bonjour", true).save().await?;
            translation(2, "fr", "Draft", false).save().await?;

            let plain = Translation::find_many([(2, "fr"), (3, "en")]).await?;
            assert!(matches!(plain.as_slice(), [Some(row), None] if row.title == "Draft"));

            let published = Permit::from(Translation::rule(|t| t.published));
            let keys = [
                (1, "fr"),
                (2, "en"),
                (1, "en"),
                (2, "fr"),
                (3, "en"),
                (1, "fr"),
            ];
            let mut rows: Vec<Option<Translation>> =
                Translation::find_many(keys).under(&published).await?;
            // Missing, unpublished and other-tenant rows each keep their slot.
            let [
                Some(first),
                None,
                Some(english),
                None,
                None,
                Some(duplicate),
            ] = rows.as_mut_slice()
            else {
                panic!("expected one result per requested key in caller order");
            };
            assert_eq!(first.title, "Bonjour");
            assert_eq!(english.title, "Hello");
            first.title = "Salut".into();
            first.language = "en".into();
            // The edited key addresses the English translation. A strict
            // insert cannot replace it, and comparison uses that key too.
            let refused = first.insert().await.err().unwrap();
            assert!(matches!(refused.reason, Error::Conflict));
            assert_eq!(refused.proposal.language, "en");
            assert_eq!(
                first.compare(&published, |t| t.title).await?,
                Conflict::Compared {
                    proposed: "Salut".into(),
                    current: "Hello".into()
                }
            );
            assert_eq!(Translation::require((1, "en")).await?.title, "Hello");
            first.language = "fr".into();
            first.save().await?;
            assert_eq!(duplicate.title, "Bonjour");
            duplicate.title = "Bienvenue".into();
            let refused = duplicate.insert().await.err().unwrap();
            assert!(matches!(refused.reason, Error::Conflict));
            assert_eq!(refused.proposal.title, "Bienvenue");
            let restricted =
                Permit::from_guard(Guard::new().with(Deny("language", ColumnUsage::Filter)), ());
            assert_eq!(
                duplicate.compare(&restricted, |t| t.title).await?,
                Conflict::Unavailable,
                "a key filter bypassed the grant"
            );
            let Conflict::Compared { proposed, current } =
                duplicate.compare(&published, |t| t.title).await?
            else {
                panic!("the published translation disappeared")
            };
            assert_eq!(proposed, "Bienvenue");
            assert_eq!(current, "Salut", "comparison used a partial key");
            assert_eq!(Translation::require((1, "fr")).await?.title, "Salut");
            duplicate.save().await?;
            assert_eq!(Translation::require((1, "fr")).await?.title, "Bienvenue");
            assert_eq!(Translation::require((1, "en")).await?.title, "Hello");
            Test::Ok(())
        })
        .await??;
    }
    Ok(())
}
