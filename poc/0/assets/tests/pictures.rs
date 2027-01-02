#![forbid(unsafe_code)]

mod observe;

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Manage, Record};
use kor_data_relational::Database;
use kor_media::library::{Artwork, ArtworkId, Picture};
use kor_media::{Image, RgbaImage, png};
use linqr::Under;
use linqr::entity::ColumnDef;
use linqr::guard::{AccessDecision, ColumnUsage, Guard, GuardContributor, GuardedError, Permit};
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

type Test = Result<(), Box<dyn std::error::Error>>;

#[entity]
struct Handbill {
    id: i64,
    image: Picture,
}

#[entity]
struct Exhibition {
    id: i64,
    featured: Id<Artwork>,
}

fn pixels() -> Image {
    // Six distinct pixels, including partial and complete transparency.
    RgbaImage::from_raw(
        3,
        2,
        vec![
            255, 0, 0, 255, 0, 255, 0, 127, 0, 0, 255, 0, 0, 0, 0, 255, 255, 255, 255, 32, 5, 7,
            11, 250,
        ],
    )
    .unwrap()
    .into()
}

#[test]
fn ownership_and_selection_survive_restart() -> Test {
    if let Some(home) = env::var_os("KOR_PICTURE_HOME") {
        let home = PathBuf::from(home);
        let phase = env::var("KOR_PICTURE_PHASE")?;
        block_on(run(
            p1_relational::sqlite(&home),
            &home.join("sqlite"),
            &phase,
        ))?;
        #[cfg(feature = "postgres")]
        block_on(run(
            p1_relational::postgres(),
            &home.join("postgres"),
            &phase,
        ))?;
        return Ok(());
    }
    let home = p1_relational::scratch()?;
    for phase in ["save", "edit", "verify"] {
        let status = Command::new(env::current_exe()?)
            .args([
                "--exact",
                "ownership_and_selection_survive_restart",
                "--nocapture",
            ])
            .env("KOR_PICTURE_HOME", home.path())
            .env("KOR_PICTURE_PHASE", phase)
            .status()?;
        assert!(status.success(), "failed during {phase}");
    }
    home.close()?;
    Ok(())
}

async fn run(db: Database, _files: &Path, phase: &str) -> Test {
    catalog(&db, None, phase).await?;
    #[cfg(feature = "storage")]
    {
        catalog(&db, Some(_files), phase).await?;
        mixed(&db, _files, phase).await?;
    }
    Ok(())
}

async fn catalog(db: &Database, files: Option<&Path>, phase: &str) -> Test {
    let (db, reads) = observe::payloads(db);
    let prefix = if files.is_some() {
        "external"
    } else {
        "inline"
    };
    let bills = db.named_table::<Handbill>(format!("{prefix}_handbills"))?;
    let art = db.named_table::<Artwork>(format!("{prefix}_artworks"))?;
    let shows = db.named_table::<Exhibition>(format!("{prefix}_exhibitions"))?;
    #[cfg(feature = "storage")]
    let (bills, art) = if let Some(path) = files {
        let library = kor_storage_file::open(path).await?;
        (
            bills.external(|h| h.image.bytes, library.clone())?,
            art.external(|a| a.image.bytes, library)?,
        )
    } else {
        (bills, art)
    };
    bills.ensure().await?;
    art.ensure().await?;
    shows.ensure().await?;
    let app = App::builder()
        .store(bills)
        .store(art)
        .store(shows)
        .build()?;
    app.scope(async {
        match phase {
            "save" => save().await?,
            "edit" => {
                edit().await?;
                reads.expect(0);
            }
            "verify" => verify(&reads).await?,
            _ => panic!("unknown phase"),
        }
        Test::Ok(())
    })
    .await?
}

async fn save() -> Test {
    let image = Picture::encode("Opening night", &pixels())?;
    Handbill { id: 1, image }.save().await?;
    assert!(Artwork::records().all().await?.is_empty());

    let north = Picture::from_png("North", png::encode(&pixels())?)?;
    let south = Picture::encode("South", &pixels())?;
    // A named publication never silently becomes an unnamed one. This also
    // holds for the inline-only build where Storage is absent.
    let missing = kor_media::library::Gallery::named("missing");
    let refused = north.save_to(&missing).await.err().unwrap();
    assert!(matches!(
        refused.proposal.save().await.err().unwrap().reason,
        kor_data::Error::MissingDestination("missing")
    ));
    let first: ArtworkId = north.save().await?.id;
    let second = south.save().await?.id;
    assert_ne!(first, second);
    Exhibition {
        id: 1,
        featured: first,
    }
    .save()
    .await?;
    Ok(())
}

async fn edit() -> Test {
    let mut show = Exhibition::get(1).require().await?;
    let mut north = Artwork::get(show.featured).require().await?;
    assert_eq!(north.image.title, "North");
    north.image.title = "Revised".into();
    north.save().await?;
    let south = Artwork::query(|a| a.image.title == "South")
        .first()
        .await?
        .unwrap();
    show.featured = south.id;
    show.save().await?;
    Ok(())
}

async fn labels() -> Test {
    struct Labels;
    impl GuardContributor<()> for Labels {
        fn check_column(&self, column: &ColumnDef, _: ColumnUsage, _: &()) -> AccessDecision {
            if column.path == ["image", "bytes"] {
                AccessDecision::Deny("catalog labels only".into())
            } else {
                AccessDecision::Permit
            }
        }
    }
    let labels = Permit::from_guard(Guard::new().with(Labels), ());
    assert!(matches!(
        Artwork::records().under(&labels).all().await,
        Err(GuardedError::Denied(_))
    ));
    let titles = Artwork::records()
        .under(&labels)
        .query(|a| a.image.width == 3 && a.image.height == 2)
        .order_by(|a| a.image.title)
        .select(|a| a.image.title)
        .all()
        .await?;
    assert_eq!(titles, ["Revised", "South"]);
    let widths = Artwork::records()
        .under(&labels)
        .select(|a| a.image.width)
        .all()
        .await?;
    assert_eq!(widths, [3, 3]);
    Ok(())
}

async fn verify(reads: &observe::Payloads) -> Test {
    let bill = Handbill::get(1).require().await?;
    assert_eq!(bill.image.title, "Opening night");
    assert_eq!((bill.image.width, bill.image.height), (3, 2));
    labels().await?;
    let original = Artwork::query(|a| a.image.title == "Revised")
        .first()
        .await?
        .unwrap();
    let featured = Artwork::get(Exhibition::get(1).require().await?.featured)
        .require()
        .await?;
    assert_eq!(featured.image.title, "South");
    assert_ne!(featured.id, original.id);
    reads.expect(0);

    let expected = png::encode(&pixels())?;
    for picture in [&bill.image, &original.image, &featured.image] {
        assert_eq!(&*picture.bytes.open().await?, &expected);
        assert_eq!(picture.open().await?, pixels());
    }
    reads.expect(6);
    // A loaded picture can also become an independent work.
    let saved = bill.image.save().await?;
    assert_eq!(
        Artwork::get(saved.id).require().await?.image.open().await?,
        pixels()
    );
    Ok(())
}

#[cfg(feature = "storage")]
#[entity]
struct Spread {
    id: i64,
    cover: Picture,
    proof: Picture,
}

#[cfg(feature = "storage")]
async fn mixed(db: &Database, files: &Path, phase: &str) -> Test {
    use kor_data_relational::Value;

    let source = db.named_table::<Spread>("spreads")?;
    let next = db
        .named_table::<Spread>("spreads")?
        .external(|p| p.cover.bytes, kor_storage_file::open(files).await?)?;
    let proof = pixels().rotate90();
    match phase {
        "save" => {
            source.ensure().await?;
            let app = App::builder().store(source).build()?;
            let spread = Spread {
                id: 1,
                cover: Picture::encode("Cover", &pixels())?,
                proof: Picture::encode("Proof", &proof)?,
            };
            app.scope(spread.save()).await??;
        }
        "edit" => assert_eq!(source.relocate_to(&next).await?, 1),
        "verify" => {
            next.ensure().await?;
            let app = App::builder().store(next).build()?;
            let spread = app.scope(Spread::get(1).require()).await??;
            assert_eq!(spread.cover.open().await?, pixels());
            assert_eq!(spread.proof.open().await?, proof);
            let rows = db
                .run(|s| {
                    s.query(
                        "SELECT payload FROM __kor_content_spreads ORDER BY field",
                        &[],
                    )
                })
                .await?;
            assert_eq!(
                rows,
                [vec![Value::Null], vec![Value::Bytes(png::encode(&proof)?)]]
            );
        }
        _ => panic!("unknown phase"),
    }
    Ok(())
}
