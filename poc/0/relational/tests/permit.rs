#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::prelude::*;
use kor_data::{Manage, QueryChoice, Record, unpartitioned};
use kor_data_relational::Database;
use linqr::{
    Under,
    guard::{Guard, GuardedError, Permit},
};
use p1_records::{Account, accounts};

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

#[linqr::guard]
#[entity]
struct Issue {
    id: i64,
    title: String,
    #[guard("internal")]
    assigned: bool,
}

fn issue(id: i64, title: &str, assigned: bool) -> Issue {
    Issue {
        id,
        title: title.into(),
        assigned,
    }
}

async fn contract(db: Database) -> Test {
    let table = db.table::<Issue>()?;
    let table = std::sync::Arc::new(table);
    let app = accounts::<Issue>().store_shared(table.clone()).build()?;
    app.scope(table.ensure()).await??;
    app.scope(issue(0, "A", true).save())
        .with(Account("west"))
        .await??;
    app.scope(async {
        issue(1, "B", false).save().await?;
        issue(2, "C", true).save().await?;
        issue(3, "D", true).save().await?;
        issue(4, "E", false).save().await?;
        Test::Ok(())
    })
    .await??;

    // An untrusted question is reviewed against the business columns.
    // The host can use a private field to decide membership.
    let assigned = Issue::rule(|i| i.assigned);
    let staff = Permit::from(assigned.clone());
    let public = Permit::new(assigned.clone(), Guard::allow_unclassified(), ());
    let first = Issue::plan().order_by(|i| (i.title, i.id)).take(1);
    let rows = first.all();
    let titles = first.select(|i| i.title).all();
    assert!(rows.under(&public).is_err());
    let checked = titles.under(&public)?;
    // Denial precedes even looking for a host or opening a connection.
    assert!(matches!(
        Issue::records().under(&public).all().await,
        Err(GuardedError::Denied(_))
    ));

    app.scope(async {
        let plain = Issue::records().ask(&rows).await?;
        assert_eq!(plain[0].id, 1);
        let allowed: Vec<Issue> = Issue::records().ask(&rows.under(&staff)?).await?;
        assert_eq!(allowed.len(), 1);
        assert_eq!(allowed[0].id, 2);
        assert_eq!(Issue::records().ask(&checked).await?, ["C"]);
        let (measured, _) = Issue::records().measure().ask(&checked).await?;
        assert_eq!(measured, ["C"]);
        assert_eq!(Issue::records().under(&public).ask(&titles).await?, ["C"]);
        assert!(Issue::records().under(&staff).find(1).await?.is_none());
        assert!(Issue::records().under(&staff).find(0).await?.is_none());
        assert_eq!(
            Issue::records().under(&staff).find(2).await?.unwrap().title,
            "C"
        );

        // The mandatory row rule precedes both lookahead and the optional count.
        let visible = Issue::records()
            .under(&public)
            .order_by(|i| i.title)
            .select(|i| i.title)
            .with(unpartitioned());
        let page = visible.clone().page(1).with_total().await?;
        assert_eq!(page.items, ["C"]);
        assert_eq!(page.total, 2);
        let last = visible.page(1).after(page.next).await?;
        assert_eq!(last.items, ["D"]);
        assert!(last.next.is_none());
        assert!(matches!(
            Issue::records()
                .under(&public)
                .order_by(|i| i.assigned)
                .select(|i| i.title)
                .with(unpartitioned())
                .page(1)
                .await,
            Err(GuardedError::Denied(_))
        ));

        let later = Issue::rule(|i| i.id > 2);
        let narrowed = Issue::records()
            .under(&assigned)
            .under(&later)
            .all()
            .await?;
        assert_eq!(narrowed.len(), 1);
        assert_eq!(narrowed[0].id, 3);
        let (one, _) = Issue::records()
            .under(&public)
            .under(&later)
            .order_by(|i| i.id)
            .select(|i| i.title)
            .measure()
            .with(unpartitioned())
            .first()
            .await?;
        assert_eq!(one.as_deref(), Some("D"));
        assert!(matches!(
            Issue::records()
                .under(&public)
                .query(|i| i.assigned)
                .select(|i| i.title)
                .all()
                .await,
            Err(GuardedError::Denied(_))
        ));
        assert!(matches!(
            Issue::records()
                .under(&public)
                .order_by(|i| i.assigned)
                .select(|i| i.title)
                .all()
                .await,
            Err(GuardedError::Denied(_))
        ));
        assert!(matches!(
            Issue::records()
                .under(&public)
                .select(|i| i.assigned)
                .first()
                .await,
            Err(GuardedError::Denied(_))
        ));
        // A read boundary does not rewrite the developer's ordinary model.
        let mut issue = Issue::get(1).require().await?;
        issue.assigned = true;
        issue.save().await?;
        assert_eq!(Issue::records().ask(&checked).await?, ["B"]);
        Test::Ok(())
    })
    .await?
}
