#![forbid(unsafe_code)]

//! Drive the same record operations through already configured applications.

#[cfg(feature = "completion")]
pub use p1_completion::rules as completion;

use kor::prelude::*;
use kor::{App, AppBuilder, Scope};
use kor_data::{Container, Error, Record, Refused};
use p1_domain::{Todo, TodoId};
use std::sync::Barrier;

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// An explicit account contribution shared by the provider contracts.
#[derive(Clone, Copy)]
pub struct Account(pub &'static str);

pub fn account<T>() -> Container<T> {
    Container::discriminator("account", || Ok(Scope::get::<Account>()?.0.to_owned()))
}

pub fn accounts<T: 'static>() -> AppBuilder {
    App::builder().with(account::<T>()).context(Account("home"))
}

#[entity]
pub struct Translation {
    #[key]
    pub article: i64,
    pub title: String,
    #[key]
    pub language: String,
    pub published: bool,
}

pub fn translation(article: i64, language: &str, title: &str, published: bool) -> Translation {
    Translation {
        article,
        language: language.into(),
        title: title.into(),
        published,
    }
}

/// A partial key or a missing account filter would also delete a neighbor.
pub async fn delete_translation(app: &App) -> Test {
    app.scope(translation(7, "fr", "Other", true).save())
        .with(Account("other"))
        .await??;
    app.scope(async {
        let french = translation(7, "fr", "Bonjour", true).save().await?;
        translation(7, "en", "Hello", true).save().await?;
        translation(8, "fr", "Salut", true).save().await?;
        french.delete().await?;
        assert!(Translation::get((7, "fr")).await?.is_none());
        assert_eq!(Translation::get((7, "en")).require().await?.title, "Hello");
        assert_eq!(Translation::get((8, "fr")).require().await?.title, "Salut");
        Test::Ok(())
    })
    .await??;
    let other = app
        .scope(Translation::get((7, "fr")).require())
        .with(Account("other"))
        .await??;
    assert_eq!(other.title, "Other");
    Ok(())
}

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
            .expect("insert replaced an occupied key");
            assert!(matches!(collision.reason, Error::Conflict));
            assert_eq!(collision.proposal.title, "Another");
            assert_eq!(Todo::get(id).require().await?.title, "Blue");
            let mut stale: Todo = Todo::get(id).require().await?;
            first.done = true;
            first.save().await?;
            first.title = "Changed".into();
            first.save().await?;
            assert_eq!(Todo::get(id).require().await?.title, "Changed");
            // A second host can save an older value. Both fields come from
            // that value, including the original completion flag.
            assert_eq!(stale.title, "Blue");
            stale.title = "Kept".into();
            other.scope(stale.save()).await??;
            let updated = Todo::get(id).require().await?;
            assert_eq!(updated.title, "Kept", "an older value could not be saved");
            assert!(!updated.done);
            collision.proposal.upsert().await?;
            assert_eq!(Todo::get(id).require().await?.title, "Another");

            // A different key creates a separate row in the chosen account.
            first.id = TodoId::fresh();
            app.scope(first.save()).with(Account("south")).await??;
            assert!(Todo::get(first.id).await?.is_none());
            assert_eq!(
                app.scope(Todo::get(first.id).require())
                    .with(Account("south"))
                    .await??
                    .title,
                "Changed"
            );
            assert!(
                app.scope(Todo::get(id))
                    .with(Account("south"))
                    .await??
                    .is_none()
            );
            assert_eq!(Todo::get(id).require().await?.title, "Another");
            Test::Ok((id, untitled))
        })
        .await??;

    app.scope(async {
        assert!(Todo::get(id).await?.is_none());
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
    .with(Account("west"))
    .await??;

    Ok((id, untitled))
}

#[entity]
pub struct Customer {
    #[unique("account")]
    pub email: String,
}

const EMAIL: &str = "buyer@example.org";

/// Race two hosts for one address. The caller runs each scoped save with its executor.
pub fn race(
    first: &App,
    second: &App,
    save: impl Fn(&App, Account, Customer) -> Result<Customer, Refused<Customer>> + Sync,
) -> (CustomerId, Customer) {
    let start = Barrier::new(2);
    let create = |app: &App| {
        let draft = new!(Customer {
            email: EMAIL.into()
        });
        let id = draft.id;
        start.wait();
        match save(app, Account("east"), draft) {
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

/// Reopen the winning store and check updates, replacements and reuse in a second account.
pub async fn unique(app: &App, winner: CustomerId, draft: Customer) -> Test {
    app.scope(async {
        let customers = Customer::query(|c| c.email == EMAIL).all().await?;
        assert_eq!(customers.len(), 1);
        assert_eq!(customers[0].id, winner);
        assert!(Customer::get(draft.id).await?.is_none());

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
            Customer::get(other.id).require().await?.email,
            "other@example.org"
        );
        assert_eq!(Customer::get(winner).require().await?.email, EMAIL);
        Test::Ok(())
    })
    .with(Account("east"))
    .await??;

    app.scope(async {
        let accepted = draft.save().await?;
        assert_eq!(Customer::get(accepted.id).require().await?.email, EMAIL);
        assert!(Customer::get(winner).await?.is_none());
        Test::Ok(())
    })
    .with(Account("west"))
    .await??;
    Ok(())
}
