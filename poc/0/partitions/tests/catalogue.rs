#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Outcome, Record, Refused, transaction};
use kor_data_relational::{Audit, Database, Error as SqlError, Related, SchemaChange};
use p1_archive::{Archive, ArchiveRecord, Restore, archive};
use p1_branches::{Account, Directory, branches};
use p1_domain::Country;

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[entity]
struct Address {
    id: i64,
    country: Id<Country>,
}

fn catalogue(db: &Database) -> Test<Related<Country, Address>> {
    let countries = Country::reference::<Address>(|a| a.country)?.shared_parent();
    Ok(db.tables(countries)?)
}

async fn host(db: &Database, expected: SchemaChange) -> Test<App> {
    let pair = catalogue(db)?;
    let (countries, addresses) = catalogue(db)?.into_tables();
    let app = App::builder()
        .with(branches::<Address>())
        .with(archive::<Address>())
        .store(countries)
        .store(addresses)
        .build()?;
    assert_eq!(app.scope(pair.ensure()).await??, expected);
    assert_eq!(app.scope(pair.audit()).await??, Audit::default());
    Ok(app)
}

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let a = p1_relational::scratch()?;
    let b = p1_relational::scratch()?;
    block_on(contract(
        p1_relational::sqlite(a.path()),
        p1_relational::sqlite(b.path()),
    ))?;
    a.close()?;
    b.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(async {
        let a = p1_relational::isolated_postgres("catalogue_from").await?;
        #[cfg(feature = "sqlite")]
        {
            let dir = p1_relational::scratch()?;
            contract(a, p1_relational::sqlite(dir.path())).await?;
            dir.close()?;
        }
        #[cfg(not(feature = "sqlite"))]
        contract(a, p1_relational::isolated_postgres("catalogue_to").await?).await?;
        Ok(())
    })
}

async fn contract(db: Database, other: Database) -> Test {
    assert!(matches!(
        db.clone()
            .with_legacy_tenants()
            .tables(Country::reference::<Address>(|a| a.country)?.shared_parent()),
        Err(SqlError::Incompatible)
    ));
    let app = host(&db, SchemaChange::Created).await?;
    let local = db.tables(Country::reference::<Address>(|a| a.country)?)?;
    assert_eq!(
        app.scope(local.ensure()).await?,
        Err(SqlError::Incompatible)
    );

    let team = Directory::new([("Pat", "East"), ("Pat", "West")]);
    let east = team.membership("Pat", "East").unwrap();
    let west = team.membership("Pat", "West").unwrap();
    let tenant = Account("A".into());
    let brazil = Country {
        code: "BR".into(),
        name: "Brasil".into(),
    };
    let address = || Address {
        id: 1,
        country: "BR".into(),
    };
    let mut missing = address();
    missing.country = "XX".into();
    let Err(refused) = app
        .scope(missing.save())
        .with(east.clone())
        .with(tenant.clone())
        .await?
    else {
        panic!("created an address without a country")
    };
    assert!(
        matches!(refused.reason, Error::Rejected(c) if c==["missing_parent"]),
        "the address lost its required parent"
    );
    let Outcome::Committed((mut first, country)) = app
        .scope(transaction(async {
            Ok((address().save().await?, brazil.save().await?))
        }))
        .with(east.clone())
        .with(tenant.clone())
        .await??
    else {
        panic!("catalogue creation rolled back")
    };
    first.country = "XX".into();
    assert!(matches!(
        app.scope(first.save()).with(east.clone()).with(tenant.clone()).await?,
        Err(Refused { reason: Error::Rejected(c), .. }) if c == ["missing_parent"]
    ));
    // The same address ID is local. The target is visible with no member at all.
    app.scope(address().save())
        .with(west.clone())
        .with(tenant.clone())
        .await??;
    assert_eq!(app.scope(Country::require("BR")).await??.name, "Brasil");
    assert!(matches!(
        app.scope(Address::find(1)).await?,
        Err(Error::Scope(_))
    ));
    app.scope(async {
        Address::require(1).await?.archive().await?;
        let blocked = country
            .delete()
            .await
            .expect_err("removed a shared country in use");
        assert!(
            matches!(blocked.reason, Error::Rejected(c) if c==["missing_parent"]),
            "deleting from East ignored West"
        );
        Test::Ok(())
    })
    .with(east.clone())
    .with(tenant.clone())
    .await??;

    app.scope(async {
        db.handoff_to(&other)
            .include_related(catalogue(&db)?)?
            .transfer()
            .await?;
        Test::Ok(())
    })
    .await??;
    let next = host(&other, SchemaChange::Unchanged).await?;
    next.scope(async {
        Address::require(1).await?.archive().await?;
        Test::Ok(())
    })
    .with(west)
    .with(tenant.clone())
    .await??;
    let parent = next.scope(Country::require("BR")).await??;
    next.scope(parent.delete()).await??;
    next.scope(async {
        let archived = Address::archived().find(1).await?.unwrap();
        let Err(refused) = archived.restore().await else {
            panic!("restored an address without a country")
        };
        assert!(
            matches!(refused.reason, Error::Rejected(c) if c==["missing_parent"]),
            "restore lost the shared reference after handoff"
        );
        Test::Ok(())
    })
    .with(east)
    .with(tenant)
    .with(p1_archive::InspectArchive)
    .with(Restore)
    .await??;
    Ok(())
}
