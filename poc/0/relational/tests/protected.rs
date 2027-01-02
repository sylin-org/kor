#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Manage, Record};
use kor_data_relational::{Database, SchemaChange};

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
struct PlainContact {
    #[key]
    handle: String,
    email: String,
}

#[entity]
struct Contact {
    #[key]
    handle: String,
    #[protected]
    email: String,
}

impl Contact {
    fn change_email(&mut self, email: String) {
        self.email = email;
    }
}

fn mask(email: &str) -> String {
    let (_, domain) = email.split_once('@').unwrap();
    format!("…@{domain}")
}

async fn contract(db: Database) -> Test {
    const TABLE: &str = "protected_contacts";
    const ORIGINAL: &str = "Alex+sales@example.org";
    assert!(!PlainContact::is_protected(&["email"]));
    assert!(Contact::is_protected(&["email"]));
    {
        let table = db.named_table::<PlainContact>(TABLE)?;
        table.ensure().await?;
        let app = App::builder().store(table).build()?;
        let contact = PlainContact {
            handle: "alex".into(),
            email: ORIGINAL.into(),
        };
        app.scope(contact.save()).await??;
    }

    let table = db.named_table::<Contact>(TABLE)?;
    assert_eq!(table.ensure().await?, SchemaChange::Unchanged);
    let app = App::builder().store(table).build()?;
    app.scope(async {
        let matching = || Contact::query(|c| c.email == ORIGINAL);
        let mut edit = matching().first().await?.expect("existing email");
        let mut stale = Contact::get("alex").require().await?;
        assert_eq!(edit.email, ORIGINAL);
        let masked = mask(&edit.email);
        edit.change_email(masked);
        edit.save().await?;
        assert!(matching().first().await?.is_none());

        stale.change_email("other@example.org".into());
        let mut current = Contact::query(|c| c.email == "…@example.org")
            .first()
            .await?
            .expect("masked email");
        assert_eq!(current.handle, "alex");
        assert_eq!(current.email, "…@example.org");
        // Both proposals are ordinary values. The last save wins.
        stale.save().await?;
        assert_eq!(
            Contact::get("alex").require().await?.email,
            "other@example.org"
        );
        current.change_email(ORIGINAL.into());
        current.save().await?;
        Test::Ok(())
    })
    .await??;
    drop(app);

    let table = db.named_table::<PlainContact>(TABLE)?;
    let app = App::builder().store(table).build()?;
    app.scope(async {
        let mut plain = PlainContact::get("alex").require().await?;
        assert_eq!(plain.email, ORIGINAL);
        plain.email = mask(&plain.email);
        plain.save().await?;
        let found = PlainContact::query(|c| c.email == "…@example.org")
            .first()
            .await?
            .expect("masked email without a hint");
        assert_eq!(found.handle, "alex");
        assert_eq!(found.email, "…@example.org");
        Test::Ok(())
    })
    .await??;
    Ok(())
}
