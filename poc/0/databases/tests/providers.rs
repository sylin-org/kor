#![forbid(unsafe_code)]
#![cfg(feature = "postgres")]

use futures_executor::block_on;
use kor::{App, Module, prelude::*};
use kor_data::{Database, Databases, Manage, Record, Store, manage};

type Test = Result<(), Box<dyn std::error::Error>>;
const LOCAL: Store = Store::named("sqlite");
const SERVER: Store = Store::named("postgres");

#[entity]
struct Reminder {
    title: String,
}

#[entity]
struct Bulletin {
    text: String,
}

#[test]
fn a_scope_can_choose_differently_from_the_model_and_the_host() -> Test {
    let dir = p1_relational::scratch()?;
    let path = dir.path().join("local.sqlite");
    let config = std::env::var("KOR_TEST_POSTGRES")?;
    let local = || Database::new("sqlite", path.to_string_lossy().into_owned()).create_if_missing();
    let server = || Database::new("postgres", config.clone()).create_if_missing();

    let elected = kor::app!(using = [manage::<Reminder>()])?
        .with(local())
        .with(server())
        .build()?;
    let mut providers = elected.run(Databases::providers)?;
    providers.sort_unstable();
    assert_eq!(providers, ["postgres", "sqlite"]);

    // An embedder can supply the same adapters in reverse discovery order.
    let providers = kor_data::module()
        .with(Module::from(kor_data_sqlite::module()))
        .with(Module::from(kor_data_postgres::module()));
    let reminders = manage::<Reminder>();
    let bulletins = manage::<Bulletin>().prefer(SERVER);
    let embedded = bulletins.install(App::builder().with(providers));
    let reversed = reminders
        .install(embedded)
        .with(server())
        .with(local())
        .build()?;
    let owner = kor::app!(using = [manage::<Reminder>(), manage::<Bulletin>().prefer(SERVER)])?
        .with(server())
        .with(local())
        .default_store(LOCAL)
        .build()?;

    block_on(async {
        let remote = new!(Reminder {
            title: "Shared".into()
        });
        let id = remote.id;
        elected.scope(remote.save()).await??;
        assert_eq!(
            reversed.scope(Reminder::get(id).require()).await??.title,
            "Shared"
        );
        assert!(!path.exists());

        // Inspect all locations even when one is not the default. Probing
        // an absent SQLite database must not create so much as a file.
        let inventory = owner.run(|db: &Databases| db.clone())?;
        owner
            .scope(inventory.at(SERVER).verify::<Reminder>())
            .await??;
        assert!(matches!(owner.scope(inventory.verify::<Reminder>()).await?,
            Err(kor_data::Error::AtStore(store, _)) if store == LOCAL));
        assert!(!path.exists(), "verification created the missing file");
        assert!(
            owner
                .scope(inventory.at(SERVER).verify::<Bulletin>())
                .await?
                .is_err()
        );
        owner
            .scope(inventory.at(SERVER).make_available::<Bulletin>())
            .await??;
        owner
            .scope(inventory.at(SERVER).verify::<Bulletin>())
            .await??;
        assert!(!path.exists(), "preparing PostgreSQL touched SQLite");
        let private = Reminder {
            id,
            title: "Personal".into(),
        };
        owner.scope(private.save()).await??;
        assert_eq!(
            owner.scope(Reminder::get(id).require()).await??.title,
            "Personal"
        );
        assert_eq!(
            owner
                .scope(Reminder::get(id).require())
                .with(SERVER)
                .await??
                .title,
            "Shared"
        );
        assert!(path.is_file());
        owner.scope(inventory.verify::<Reminder>()).await??;
        assert!(
            matches!(reversed.scope(inventory.verify::<Reminder>()).await?,
            Err(kor_data::Error::AtStore(_, e)) if matches!(*e, kor_data::Error::Incompatible))
        );

        let news = new!(Bulletin {
            text: "For everyone".into()
        });
        let id = news.id;
        owner.scope(news.save()).await??;
        assert_eq!(
            reversed.scope(Bulletin::get(id).require()).await??.text,
            "For everyone"
        );
        owner
            .scope(async {
                Bulletin {
                    id,
                    text: "For me".into(),
                }
                .save()
                .await?;
                assert_eq!(Bulletin::get(id).require().await?.text, "For me");
                Ok::<_, Box<dyn std::error::Error>>(())
            })
            .with(LOCAL)
            .await??;
        assert_eq!(
            owner.scope(Bulletin::get(id).require()).await??.text,
            "For everyone"
        );
        Ok(())
    })
}
