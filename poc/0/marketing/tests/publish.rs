#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

#[path = "publish/acknowledgment.rs"]
mod acknowledgment;

use futures_executor::block_on;
use kor::{App, LinqSource};
use kor_data::{Error, Manage, Record};
use kor_data_relational::{Database, Table, Value};
use kor_media::library::{Artwork, Gallery};
use kor_media::{GenericImageView, Image, RgbaImage, png};
use p7_marketing::{Campaign, Release, ReleaseError};
use p7_poster::{Picture, Poster, RenderError};
use std::path::Path;

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
const PRESS: Gallery = Gallery::named("press");
const PROOFS: Gallery = Gallery::named("proofs");
const HEADLINE: &str = "Night Market";
const APRICOT: [u8; 4] = [240, 145, 53, 255];
const BLUE: [u8; 4] = [21, 102, 191, 255];

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let home = p1_relational::scratch()?;
    block_on(exercise(
        p1_relational::sqlite(home.path()).with_legacy_tenants(),
        home.path(),
    ))?;
    home.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    let home = p1_relational::scratch()?;
    block_on(exercise(
        p1_relational::postgres().with_legacy_tenants(),
        home.path(),
    ))?;
    home.close()?;
    Ok(())
}

fn pixels(color: [u8; 4]) -> Image {
    RgbaImage::from_raw(4, 2, color.repeat(8)).unwrap().into()
}

async fn host(db: &Database, works: Table<Artwork>, default: Option<Gallery>) -> Test<App> {
    let posters = db.named_table::<Poster>("campaign_posters")?;
    posters.ensure().await?;
    works.ensure().await?;
    let mut app = App::builder().store(posters).store(works);
    if let Some(gallery) = default {
        app = app.context(gallery);
    }
    Ok(app.build()?)
}

async fn check(release: &Release, title: &str, color: [u8; 4]) -> Test {
    let Release { poster, page, work } = release;
    assert_eq!(poster.title, HEADLINE);
    assert_eq!(poster.artwork.title, title);
    assert_eq!(page.dimensions(), (864, 1080));
    assert_eq!(page.get_pixel(0, 0).0, [255, 249, 231, 255]);
    assert_eq!(page.get_pixel(432, 400).0, color);
    assert_eq!(page.get_pixel(48, 976).0, [18, 34, 60, 255]);
    assert!(page.as_bytes() == poster.render().await?.as_bytes());
    assert!(Poster::find(poster.id).await?.is_none());
    let stored = Artwork::require(work.id).await?;
    assert_eq!(stored.id, work.id);
    assert_eq!(stored.image.title, title);
    assert_eq!((stored.image.width, stored.image.height), (4, 2));
    assert_eq!(stored.image.bytes.version(), work.image.bytes.version());
    assert_ne!(stored.image.bytes.version(), poster.artwork.bytes.version());
    assert_eq!(stored.image.open().await?, pixels(color));
    Ok(())
}

async fn exercise(db: Database, root: &Path) -> Test {
    let input = Picture::encode("Apricot", &pixels(APRICOT))?;
    let inline = host(&db, db.named_table("campaign_inline")?, None).await?;
    inline
        .scope(async {
            let invalid = Campaign::new("");
            let failed = invalid
                .render_and_save_original(input.clone())
                .await
                .err()
                .unwrap();
            let ReleaseError::Render {
                poster,
                reason: RenderError::EmptyTitle,
            } = failed
            else {
                panic!("expected the proposed layout")
            };
            assert_eq!(poster.artwork.bytes.version(), input.bytes.version());
            assert!(Artwork::records().all().await?.is_empty());

            let campaign = Campaign::new(HEADLINE);
            let failed = PRESS
                .scope(campaign.render_and_save_original(poster.artwork))
                .await?
                .err()
                .unwrap();
            let ReleaseError::Save(refused) = failed else {
                panic!("expected the artwork proposal")
            };
            assert!(matches!(refused.reason, Error::MissingDestination("press")));
            assert_eq!(refused.proposal.image.bytes.destination(), Some("press"));
            assert_eq!(
                refused.proposal.image.bytes.version(),
                input.bytes.version()
            );
            assert_eq!(refused.proposal.image.title, input.title);
            assert_eq!(
                refused.proposal.image.bytes.open().await?,
                input.bytes.open().await?
            );
            assert!(Artwork::find(refused.proposal.id).await?.is_none());
            assert!(Artwork::records().all().await?.is_empty());

            assert_eq!(Gallery::scoped(), None);
            let release = campaign.render_and_save_original(input.clone()).await?;
            check(&release, "Apricot", APRICOT).await?;
            Test::Ok(())
        })
        .await??;
    let rows = db
        .run(|s| {
            s.query(
                "SELECT library, payload FROM __kor_content_campaign_inline",
                &[],
            )
        })
        .await?;
    assert_eq!(
        rows,
        [vec![
            Value::Bytes(Vec::new()),
            Value::Bytes(input.bytes.open().await?.to_vec()),
        ]]
    );

    let press = kor_storage_file::open(root.join("press")).await?;
    let proofs = kor_storage_file::open(root.join("proofs")).await?;
    let catalog = |press, proofs| {
        db.named_table::<Artwork>("campaign_works")?
            .libraries(|work| work.image.bytes, [(PRESS, press), (PROOFS, proofs)])
    };
    let app = host(&db, catalog(press, proofs)?, Some(PROOFS)).await?;
    let campaign = Campaign::new(HEADLINE).in_gallery(PRESS);
    let records = app
        .scope(async {
            let first = campaign.render_and_save_original(input).await?;
            check(&first, "Apricot", APRICOT).await?;

            let upload = Picture::from_png("Blue", png::encode(&pixels(BLUE))?)?;
            let (created_in, pending) = PRESS
                .scope(async { (Gallery::scoped(), campaign.render_and_save_original(upload)) })
                .await?;
            assert_eq!(created_in, Some("press"));
            let proof = PROOFS.scope(pending).await??;
            check(&proof, "Blue", BLUE).await?;
            assert_eq!(Gallery::scoped(), None);
            assert_eq!(Gallery::preferred(), Some("proofs"));

            let mut observed = Artwork::require(proof.work.id).await?.image.clone();
            assert!(observed.bytes.pending().is_none());
            observed.title = "Reprint".into();
            let reprint = campaign.render_and_save_original(observed).await?;
            check(&reprint, "Reprint", BLUE).await?;
            assert!(proof.page.as_bytes() == reprint.page.as_bytes());

            // Without the campaign preference, a copy of the press original follows the host.
            let mut ordinary = Artwork::require(first.work.id).await?.image.clone();
            ordinary.title = "Usual".into();
            let usual = Campaign::new(HEADLINE)
                .render_and_save_original(ordinary)
                .await?;
            check(&usual, "Usual", APRICOT).await?;
            assert!(Poster::records().all().await?.is_empty());
            Test::Ok(
                [&first, &proof, &reprint, &usual]
                    .map(|release| (release.work.id, release.work.image.bytes.version())),
            )
        })
        .await??;
    drop(app);

    // A reader with a different default needs neither Marketing nor a writer.
    let press = kor_storage_file::open(root.join("press")).await?;
    let proofs = kor_storage_file::open(root.join("proofs")).await?;
    let reopened = App::builder()
        .read_from(catalog(press.clone(), proofs.clone())?)
        .context(PRESS)
        .build()?;
    for ((id, version), color) in records.into_iter().zip([APRICOT, BLUE, BLUE, APRICOT]) {
        let saved = reopened.scope(Artwork::require(id)).await??;
        assert_eq!(saved.image.bytes.version(), version);
        assert_eq!(saved.image.open().await?, pixels(color));
    }

    // Inspect the actual recorded library, independently of the in-memory selection.
    let rows = db
        .run(|session| {
            session.query(
                "SELECT a.image_title, c.library, c.payload FROM campaign_works a
                 JOIN __kor_content_campaign_works c
                   ON c.tenant = a.__kor_tenant AND c.version = a.image_bytes
                 ORDER BY a.image_title",
                &[],
            )
        })
        .await?;
    assert_eq!(rows.len(), 4);
    for (row, (title, library)) in rows.iter().zip([
        ("Apricot", &press),
        ("Blue", &proofs),
        ("Reprint", &press),
        ("Usual", &proofs),
    ]) {
        let [Value::Text(actual), Value::Bytes(key), Value::Null] = row.as_slice() else {
            panic!("expected an externally stored picture")
        };
        assert_eq!(actual, title);
        assert_eq!(
            key.get(..16),
            Some(library.identity().to_be_bytes().as_slice())
        );
    }
    acknowledgment::reconcile(db, root).await
}
