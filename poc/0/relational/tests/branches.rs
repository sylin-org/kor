#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Manage, Record};
use kor_data_relational::Database;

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
struct Ticket {
    id: i64,
    branch: String,
}

struct User {
    branch: &'static str,
}

// The branch is business data. A supervisor can ask about every branch and
// transfer a ticket by editing it. This crate has no isolation contributor.
async fn contract(db: Database) -> Test {
    let tickets = db.named_table::<Ticket>("business_tickets")?;
    tickets.ensure().await?;
    let app = App::builder().store(tickets).build()?;
    let user = User { branch: "East" };
    app.scope(async {
        for (id, branch) in [(1, "East"), (2, "West")] {
            Ticket {
                id,
                branch: branch.into(),
            }
            .save()
            .await?;
        }
        let mine = || Ticket::query(|t| t.branch == user.branch);
        assert_eq!(mine().select(|t| t.id).all().await?, [1]);
        assert_eq!(Ticket::records().count().await?, 2);

        let mut ticket = Ticket::get(1).require().await?;
        ticket.branch = "West".into();
        ticket.save().await?;
        assert_eq!(mine().count().await?, 0);
        assert_eq!(Ticket::query(|t| t.branch == "West").count().await?, 2);
        assert_eq!(Ticket::get(1).require().await?.branch, "West");
        Test::Ok(())
    })
    .await?
}
