use super::*;
use futures_lite::future::zip;
use kor::{App, AppBuilder, LinqSource};
use kor_data::{Manage, Record, rules};
use kor_marketing::Campaign;
use kor_media::library::{Artwork, ArtworkId};
use relational::{Column, Database, Dialect, Error, SchemaChange, Session, Value};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[cfg(feature = "sqlite")]
#[test]
fn two_sqlite_files() -> Test {
    let left = p1_relational::scratch()?;
    let right = p1_relational::scratch()?;
    block_on(studios(
        p1_relational::sqlite(left.path()),
        p1_relational::sqlite(right.path()),
    ))?;
    left.close()?;
    right.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    let db = p1_relational::postgres();
    #[cfg(feature = "sqlite")]
    {
        let local = p1_relational::scratch()?;
        block_on(studios(p1_relational::sqlite(local.path()), db))?;
        local.close()?;
    }
    #[cfg(not(feature = "sqlite"))]
    block_on(studios(db.clone(), db))?;
    Ok(())
}

async fn studios(left: Database, right: Database) -> Test {
    let explicit = App::builder().with(kor_marketing::module());
    let discovered = kor::app!()?;
    let mut a = prepare(choice::choices(explicit)?, &left, "studio_a", None).await?;
    let selected = choice::choose(&a, "original")?;
    let mut b = prepare(discovered, &right, "studio_b", Some("kor-marketing")).await?;

    let input = original()?;
    let expected = proof(input.clone()).await?;
    let campaign = Campaign::new(HEADLINE);
    let (one, two) = zip(
        release(&mut a, selected, &campaign, input.clone(), &expected),
        release(
            &mut b,
            choice::Edition::SaveOriginal,
            &campaign,
            input.clone(),
            &expected,
        ),
    )
    .await;
    let (one, two) = (one?, two?);
    assert_ne!(one, two);

    // Reopen from the physical catalogs after both original apps shut down.
    for (db, name, own, foreign) in [
        (&left, "studio_a", one, two),
        (&right, "studio_b", two, one),
    ] {
        let reader = App::builder()
            .read_from(db.named_table::<Artwork>(name)?)
            .build()?;
        let work = reader.scope(Artwork::require(own)).await??;
        assert_eq!(work.image.bytes.open().await?, input.bytes.open().await?);
        assert!(reader.scope(Artwork::find(foreign)).await??.is_none());
        assert_eq!(reader.scope(Artwork::records().all()).await??.len(), 1);
    }
    Ok(())
}

async fn release(
    host: &mut App,
    edition: choice::Edition,
    campaign: &Campaign,
    input: Picture,
    expected: &Image,
) -> Test<ArtworkId> {
    let mut id = None;
    host.launch(async |_| {
        let (page, saved) = edition.prepare(campaign, input).await?;
        assert!(page.as_bytes() == expected.as_bytes());
        id = saved;
        Test::Ok(())
    })
    .await?;
    id.ok_or_else(|| "the host did not run its campaign".into())
}

async fn prepare(
    builder: AppBuilder,
    db: &Database,
    name: &'static str,
    dependency: Option<&str>,
) -> Test<App> {
    let opens = Arc::new(AtomicUsize::new(0));
    let count = opens.clone();
    let observed = db.clone().wrap_sessions(move |session| {
        count.fetch_add(1, Ordering::Relaxed);
        Observed(session)
    });
    let catalog = Arc::new(observed.named_table::<Artwork>(name)?);
    let app = builder.store_shared(catalog.clone()).build()?;
    let facts = app.explain();
    let [module] = facts.modules().as_slice() else {
        panic!("expected one participating contributor")
    };
    assert_eq!(module.package.as_deref(), Some("p7-marketing"));
    assert_eq!(module.dependency.as_deref(), dependency);
    let need = facts
        .edges()
        .iter()
        .find(|edge| edge.consumer.contains("render_and_save_original"))
        .expect("the campaign must declare its writer");
    assert!(need.input.contains("Writer") && need.input.contains("Artwork"));
    assert!(need.resolved);
    assert_eq!(need.providers.len(), 1);
    assert_eq!(opens.load(Ordering::Relaxed), 0);

    // This host explicitly approves creation. A normal open only verifies.
    let rules = app.run(rules::<Artwork>)??;
    // SQLite starts without a file. PostgreSQL starts with an empty database.
    let missing = match db.dialect() {
        Dialect::SqliteHeadless => Error::Unavailable,
        Dialect::Postgres => Error::Schema,
        _ => unreachable!(),
    };
    assert_eq!(catalog.verify_with(&rules).await, Err(missing));
    assert_eq!(catalog.ensure_with(&rules).await?, SchemaChange::Created);
    catalog.verify_with(&rules).await?;
    assert!(opens.load(Ordering::Relaxed) > 0);
    Ok(app)
}

struct Observed(Box<dyn Session>);

impl Session for Observed {
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
        self.0.query(sql, params)
    }
    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error> {
        self.0.execute(sql, params)
    }
    fn columns(&mut self, table: &str) -> Result<Vec<Column>, Error> {
        self.0.columns(table)
    }
    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, Error> {
        self.0.unique_keys(table)
    }
}
