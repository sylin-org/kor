use super::*;
use kor::{CompositionError, LinqSource, RunError};
use kor_data_pgvector::{PgVector, pgvector};
use kor_data_vector::{Space, Vector};
use kor_media::{GenericImageView, Image};
use linqr::{Queryable, Under, guard::Permit};
use std::{any::type_name, env, sync::Arc};

type Colors = Space<Artwork, 8, PgVector>;
type Hit = (ArtworkId, f64);

// One bin for each combination of low and high RGB channels.
fn histogram(image: &Image) -> Vector<8> {
    let mut bins = [0.0; 8];
    for (_, _, pixel) in image.pixels() {
        let [r, g, b, _] = pixel.0;
        let bin = (r >> 7) * 4 + (g >> 7) * 2 + (b >> 7);
        bins[usize::from(bin)] += 1.0;
    }
    let count = image.width() as f32 * image.height() as f32;
    Vector::new(bins.map(|n| n / count))
}

#[test]
fn every_rgb_corner_has_its_own_bin() -> Test {
    let mut cube = RgbaImage::new(8, 1);
    for (i, pixel) in cube.pixels_mut().enumerate() {
        let high = |mask: usize| if i & mask != 0 { 255 } else { 0 };
        pixel.0 = [high(4), high(2), high(1), 255];
    }
    let picture = Picture::encode("Cube", &cube.into())?;
    let image = block_on(picture.open())?;
    assert_eq!(histogram(&image), Vector::new([0.125; 8]));
    Ok(())
}

async fn index(colors: &Colors, id: ArtworkId) -> Test {
    let work = Artwork::get(id).require().await?;
    colors.put(id, histogram(&work.image.open().await?)).await?;
    Ok(())
}

// The catalog decides who may compete for a place before top-k truncation.
async fn nearest(
    colors: &Colors,
    point: Vector<8>,
    permitted: &Permit<'_, Artwork>,
    take: usize,
) -> Test<Vec<Hit>> {
    let allowed = Artwork::records()
        .under(permitted)
        .select(|a| a.id)
        .all()
        .await?;
    Ok(colors.nearest(point, &allowed, take).await?)
}

// The application asks for a single commit through a single owner.
struct PublishAndIndex(fn(&Artwork, Vector<8>) -> Test);

pub(super) async fn search(db: &Database) -> Test {
    let config = env::var("KOR_TEST_POSTGRES")?;
    let colors = Colors::new("colors", pgvector(config))?;
    extension(db, false).await?;
    colors.ensure().await?;
    extension(db, true).await?;
    let works = db.named_table::<Artwork>(CATALOG)?;
    works.ensure().await?;
    let app = App::builder().store(works).with(Arc::new(colors)).build()?;
    let colors = app.run(|space: &Arc<Colors>| space.clone())?;
    let work = artwork(10, "Private", 16)?;
    let point = histogram(&picture("Example", 16)?.open().await?);
    assert_eq!(point.as_slice(), &[0., 0., 0., 0., 1., 0., 0., 0.]);
    // A UUID alone cannot distinguish two copies in separate catalogs.
    let unsupported = async || {
        assert!(matches!(
            colors.nearest(point, &[work.id], 1).await,
            Err(kor_data_vector::Error::Unsupported)
        ));
        assert!(matches!(
            colors.put(work.id, point).await,
            Err(kor_data_vector::Error::Unsupported)
        ));
    };
    struct Branch;
    let scoped = App::builder()
        .manage::<Artwork>()
        .with(kor_data::Container::<Artwork>::discriminator(
            "branch",
            || {
                kor::Scope::get::<Branch>()?;
                Ok("East".into())
            },
        ))
        .build()?;
    scoped.scope(unsupported()).with(Branch).await?;
    let named = App::builder()
        .stores(
            kor_data::Stores::new()
                .at(
                    kor_data::Store::named("gallery"),
                    Arc::new(db.named_table::<Artwork>(CATALOG)?),
                )
                .at(
                    kor_data::Store::named("other"),
                    Arc::new(db.named_table::<Artwork>("other_catalog")?),
                )
                .prefer(kor_data::Store::named("gallery")),
        )
        .build()?;
    named.scope(unsupported()).await?;
    // A naming contribution can select another container on a later call,
    // even when this request keeps the base name.
    let dynamic = App::builder()
        .store(db.named_table::<Artwork>(CATALOG)?)
        .with(kor_data::Container::<Artwork>::suffix("market", |_| {
            Ok(None)
        }))
        .build()?;
    dynamic.scope(unsupported()).await?;
    app.scope(kor_data::partition("archive").scope(unsupported()))
        .await??;
    let refused = app.run(|publish: &PublishAndIndex| (publish.0)(&work, point));
    assert!(matches!(refused,
        Err(RunError::Composition(CompositionError::MissingDependency { path }))
            if path.last() == Some(&type_name::<PublishAndIndex>())
    ));
    app.scope(async {
        assert!(Artwork::get(work.id).await?.is_none());
        assert!(colors.nearest(point, &[work.id], 1).await?.is_empty());

        // Explicitly publish and index in independent commits.
        let hidden = work.save().await?.id;
        index(&colors, hidden).await?;
        for (key, red) in [(11, 14), (13, 12), (12, 12), (14, 4)] {
            let id = artwork(key, "Public", red)?.save().await?.id;
            index(&colors, id).await?;
        }
        assert_eq!(colors.nearest(point, &[hidden], 1).await?, [(hidden, 0.0)]);
        Test::Ok(())
    })
    .await??;

    let permitted = Permit::from(Artwork::rule(|a| a.image.title == "Public"));
    // An independent catalog can reuse an ID without reusing the first point.
    let other = db.named_table::<Artwork>("other_catalog")?;
    other.ensure().await?;
    let separate = App::builder().store(other).build()?;
    let other_colors = Colors::new("other_colors", pgvector(env::var("KOR_TEST_POSTGRES")?))?;
    other_colors.ensure().await?;
    separate
        .scope(async {
            let colors = other_colors;
            let same_id = artwork(14, "Public", 16)?.save().await?.id;
            index(&colors, same_id).await?;
            assert_eq!(
                nearest(&colors, point, &permitted, 3).await?,
                [(same_id, 0.0)]
            );
            Test::Ok(())
        })
        .await??;

    app.scope(async {
        let hits = nearest(&colors, point, &permitted, 3).await?;
        exact(&hits, point, &permitted).await?;
        assert_eq!(keys(&hits), [11, 12, 13]);
        assert_eq!(hits[1].1, hits[2].1);
        assert_eq!(nearest(&colors, point, &permitted, 2).await?, hits[..2]);

        // An eligibility decision may change while the index answers.
        let mut first = Artwork::get(hits[0].0).require().await?;
        first.image.title = "Private".into();
        first.save().await?;
        let reopened = Artwork::get(hits.iter().map(|hit| hit.0))
            .mapped()
            .under(&permitted)
            .await?;
        assert!(reopened.get(hits[0].0).is_none());
        for (row, (id, distance)) in reopened.into_entries().into_iter().zip(&hits).skip(1) {
            let current = row.value.unwrap();
            assert_eq!(current.id, *id);
            let pixels = current.image.open().await?;
            assert_eq!(histogram(&pixels).l2_distance(&point)?, *distance);
        }
        first.image.title = "Public".into();
        first.save().await?;

        // Index a newly visible work, then publish a different image.
        let new = artwork(15, "Public", 15)?.insert().await?.id;
        assert_eq!(nearest(&colors, point, &permitted, 3).await?, hits);
        index(&colors, new).await?;
        let before = nearest(&colors, point, &permitted, 3).await?;
        assert_eq!(keys(&before), [15, 11, 12]);
        let replacement = artwork(16, "Public", 1)?.insert().await?.id;
        assert_ne!(replacement, new);
        assert_eq!(nearest(&colors, point, &permitted, 3).await?, before);
        let mut prior = Artwork::get(new).require().await?;
        prior.image.title = "Private".into();
        prior.save().await?;
        // Revoking visibility hides even an indexed image. Its replacement
        // has a different ID and cannot inherit the old point.
        assert_eq!(
            keys(&nearest(&colors, point, &permitted, 5).await?),
            [11, 12, 13, 14]
        );
        index(&colors, replacement).await?;
        let after = nearest(&colors, point, &permitted, 5).await?;
        exact(&after, point, &permitted).await?;
        assert_eq!(keys(&after), [11, 12, 13, 14, 16]);
        Test::Ok(())
    })
    .await?
}

fn keys(hits: &[Hit]) -> Vec<u128> {
    hits.iter().map(|(id, _)| id.0.as_u128()).collect()
}

// Reference calculation on freshly decoded permitted records. All shares
// are multiples of 1/16, so their squared distances are exact in f32.
async fn exact(hits: &[Hit], point: Vector<8>, permitted: &Permit<'_, Artwork>) -> Test {
    let mut direct = Vec::new();
    for work in Artwork::records().under(permitted).all().await? {
        let distance = histogram(&work.image.open().await?).l2_distance(&point)?;
        direct.push((work.id, distance));
    }
    direct.sort_by(|(a, x), (b, y)| x.total_cmp(y).then(a.0.as_u128().cmp(&b.0.as_u128())));
    assert_eq!(hits, &direct[..hits.len()]);
    Ok(())
}
