#![forbid(unsafe_code)]

//! Drive the same record operations through already configured applications.

#[cfg(feature = "completion")]
pub use p1_completion::rules as completion;

use kor::App;
use kor::prelude::*;
use kor_data::{Error, Record, Refused, Tenant};
use p1_domain::{Todo, TodoId};
use std::sync::Barrier;

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

pub fn task(title: &str, done: bool) -> Todo {
    new!(Todo {
        title: title.into(),
        done
    })
}

/// Both applications manage the same empty Todo store without a completion rule.
/// Return the updated and untitled records' keys for subsequent checks.
pub async fn todos(app: &App, other: &App) -> Test<(TodoId, TodoId)> {
    let before_poll = Todo::query(|t| !t.done).order_by(|t| t.title).take(1).all();
    let (id, untitled) = app
        .scope(async {
            task("A", false).save().await?;
            let untitled = task("", true).save().await?.id;
            let todo = task("Blue", false);
            let id = todo.id;
            let mut first: Todo = todo.save().await?;
            assert_eq!(first.id, id);
            let collision = Todo {
                id,
                title: "Another".into(),
                done: true,
            }
            .insert()
            .await
            .err()
            .unwrap();
            assert!(matches!(collision.reason, Error::Conflict));
            assert_eq!(collision.proposal.title, "Another");
            assert_eq!(Todo::require(id).await?.title, "Blue");
            let mut stale: Todo = Todo::require(id).await?;
            first.done = true;
            first.save().await?;
            first.title = "Changed".into();
            first.save().await?;
            assert_eq!(Todo::require(id).await?.title, "Changed");
            // A second host can save an older value. Both fields come from
            // that value, including the original completion flag.
            assert_eq!(stale.title, "Blue");
            stale.title = "Kept".into();
            other.scope(stale.save()).await??;
            let updated = Todo::require(id).await?;
            assert_eq!(updated.title, "Kept", "an older value could not be saved");
            assert!(!updated.done);
            collision.proposal.upsert().await?;
            assert_eq!(Todo::require(id).await?.title, "Another");

            // A different key creates a separate row in the chosen tenant.
            first.id = TodoId::fresh();
            app.scope(first.save()).with(Tenant(8)).await??;
            assert!(Todo::find(first.id).await?.is_none());
            assert_eq!(
                app.scope(Todo::require(first.id))
                    .with(Tenant(8))
                    .await??
                    .title,
                "Changed"
            );
            assert!(app.scope(Todo::find(id)).with(Tenant(8)).await??.is_none());
            assert_eq!(Todo::require(id).await?.title, "Another");
            Test::Ok((id, untitled))
        })
        .await??;

    app.scope(async {
        assert!(Todo::find(id).await?.is_none());
        let hidden = Todo {
            id,
            title: "Z".into(),
            done: false,
        };
        let pending = Todo::pending();
        let expected = vec![hidden];
        assert_eq!(expected.query(pending.test()).count()?, 1);
        for row in expected {
            row.save().await?;
        }
        let found = before_poll.await?;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, id);
        assert_eq!(found[0].title, "Z");
        let (measured, _report) = Todo::records().measure().ask(&pending.all()).await?;
        assert_eq!(measured.len(), 1);
        assert_eq!(measured[0].id, id);
        let mut same = Todo::records().ask(&pending.first()).await?.unwrap();
        assert_eq!(same.id, id);
        same.done = true;
        same.save().await?;
        let titles: Vec<String> = Todo::query(|t| t.done)
            .select(|t| t.title)
            .distinct()
            .all()
            .await?;
        assert_eq!(titles, ["Z"]);
        Test::Ok(())
    })
    .with(Tenant(9))
    .await??;

    Ok((id, untitled))
}

#[entity]
pub struct Customer {
    #[unique]
    pub email: String,
}

const EMAIL: &str = "buyer@example.org";

/// Race two hosts for one address. The caller runs each scoped save with its executor.
pub fn race(
    first: &App,
    second: &App,
    save: impl Fn(&App, Tenant, Customer) -> Result<Customer, Refused<Customer>> + Sync,
) -> (CustomerId, Customer) {
    let start = Barrier::new(2);
    let create = |app: &App| {
        let draft = new!(Customer {
            email: EMAIL.into()
        });
        let id = draft.id;
        start.wait();
        match save(app, Tenant(1), draft) {
            Ok(saved) => {
                assert_eq!(saved.id, id);
                Ok(id)
            }
            Err(refused) => {
                assert!(matches!(refused.reason, Error::Conflict));
                assert_eq!(refused.proposal.id, id);
                assert_eq!(refused.proposal.email, EMAIL);
                Err(refused.proposal)
            }
        }
    };
    std::thread::scope(|threads| {
        let a = threads.spawn(|| create(first));
        let b = threads.spawn(|| create(second));
        match (a.join().unwrap(), b.join().unwrap()) {
            (Ok(id), Err(draft)) | (Err(draft), Ok(id)) => {
                assert_ne!(id, draft.id);
                (id, draft)
            }
            _ => panic!("expected one customer and one recoverable conflict"),
        }
    })
}

/// Reopen the winning store and check updates, replacements and reuse in a second tenant.
pub async fn unique(app: &App, winner: CustomerId, draft: Customer) -> Test {
    app.scope(async {
        let customers = Customer::query(|c| c.email == EMAIL).all().await?;
        assert_eq!(customers.len(), 1);
        assert_eq!(customers[0].id, winner);
        assert!(Customer::find(draft.id).await?.is_none());

        let mut other = new!(Customer {
            email: "other@example.org".into()
        })
        .save()
        .await?;
        other.email = EMAIL.into();
        let refused = other.save().await.err().unwrap();
        assert!(matches!(refused.reason, Error::Conflict));
        assert_eq!(refused.proposal.email, EMAIL);
        assert_eq!(other.email, EMAIL);
        let replacement = Customer {
            id: other.id,
            email: EMAIL.into(),
        };
        let refused = replacement.upsert().await.err().unwrap();
        assert!(matches!(refused.reason, Error::Conflict));
        assert_eq!(refused.proposal.id, other.id);
        assert_eq!(
            Customer::require(other.id).await?.email,
            "other@example.org"
        );
        assert_eq!(Customer::require(winner).await?.email, EMAIL);
        Test::Ok(())
    })
    .with(Tenant(1))
    .await??;

    app.scope(async {
        let accepted = draft.save().await?;
        assert_eq!(Customer::require(accepted.id).await?.email, EMAIL);
        assert!(Customer::find(winner).await?.is_none());
        Test::Ok(())
    })
    .with(Tenant(2))
    .await??;
    Ok(())
}
