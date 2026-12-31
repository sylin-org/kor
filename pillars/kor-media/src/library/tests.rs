use super::*;
use kor::linqr::{FromRow, Queryable};
use std::error::Error;
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

fn immediate<T>(work: impl Future<Output = T>) -> T {
    let Poll::Ready(result) = pin!(work).poll(&mut Context::from_waker(Waker::noop())) else {
        panic!("an in-memory picture without a store should finish immediately")
    };
    result
}

#[test]
fn gallery_scope_belongs_to_one_model_and_the_host_that_polls_it() -> Result<(), Box<dyn Error>> {
    struct Handbill;
    type Press = kor_data::Destination<Handbill>;
    const LOAN: Gallery = Gallery::named("loan");
    let home = kor::App::builder()
        .context(Gallery::named("home"))
        .context(Press::named("printing"))
        .build()?;
    let guest = kor::App::builder()
        .context(Gallery::named("guest"))
        .build()?;
    let tour = LOAN.scope(async {
        assert_eq!(Gallery::preferred(), Some("loan"));
        assert_eq!(Press::preferred(), Some("printing"));
        guest
            .scope(async {
                assert_eq!(Gallery::preferred(), Some("guest"));
                assert_eq!(Gallery::scoped(), None);
                assert_eq!(Press::preferred(), None);
            })
            .await
            .unwrap();
        {
            let temporary = Gallery::named("temporary");
            let mut nested = pin!(temporary.scope(async {
                assert_eq!(Gallery::scoped(), Some("temporary"));
                std::future::pending::<()>().await
            }));
            assert!(
                nested
                    .as_mut()
                    .poll(&mut Context::from_waker(Waker::noop()))
                    .is_pending()
            );
        }
        assert_eq!(Gallery::scoped(), Some("loan"));
    });
    immediate(home.scope(async {
        assert_eq!(Gallery::scoped(), None);
        tour.await.unwrap();
        assert_eq!(Gallery::preferred(), Some("home"));
    }))?;
    assert_eq!(Gallery::preferred(), None);
    Ok(())
}

#[test]
fn opening_distinguishes_incorrect_dimensions_from_invalid_bytes() -> Result<(), ImageError> {
    let mut picture = Picture::encode("Rail", &Image::new_rgb8(7, 5))?;
    assert_eq!((picture.width, picture.height), (7, 5));
    picture.height = 6;
    assert!(matches!(
        immediate(picture.open()),
        Err(OpenError::Dimensions {
            expected: (7, 6),
            actual: (7, 5)
        })
    ));
    let broken = b"broken PNG".to_vec();
    assert!(Picture::from_png("Rail", broken.clone()).is_err());
    picture.bytes = broken.into();
    let error = immediate(picture.open()).unwrap_err();
    assert!(matches!(error, OpenError::Decode(_)));
    assert!(error.source().unwrap().is::<ImageError>());
    Ok(())
}

#[test]
fn a_refused_save_keeps_the_original_bytes_and_the_proposed_work() -> Result<(), ImageError> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};

    // Re-encoding with the usual defaults would change this PNG.
    let pixels = Image::new_rgba8(32, 12);
    let mut png = Vec::new();
    pixels.write_with_encoder(PngEncoder::new_with_quality(
        &mut png,
        CompressionType::Uncompressed,
        FilterType::NoFilter,
    ))?;
    assert_ne!(png, png::encode(&pixels)?);
    let picture = Picture::from_png("Dock", png.clone())?;
    let bytes = picture.bytes.pending().unwrap();
    assert_eq!(&*bytes, png);
    let Err(refused) = immediate(picture.save()) else {
        panic!("there is no store for Artwork")
    };
    let image = refused.proposal.image;
    assert_eq!(image.title, "Dock");
    assert_eq!(image.bytes.version(), picture.bytes.version());
    assert!(Arc::ptr_eq(&bytes, &image.bytes.pending().unwrap()));
    assert_eq!(immediate(picture.open()).unwrap(), pixels);
    let archive = Gallery::named("archive");
    let refused = immediate(picture.save_to(&archive)).err().unwrap();
    assert!(matches!(refused.reason, kor_data::Error::NoSource));
    let proposed = refused.proposal.image.bytes;
    assert_eq!(proposed.destination(), Some("archive"));
    assert_eq!(picture.bytes.destination(), None);
    assert!(Arc::ptr_eq(&bytes, &proposed.pending().unwrap()));
    let refused = immediate(picture.save_preferring(archive)).err().unwrap();
    assert!(matches!(refused.reason, kor_data::Error::NoSource));
    let proposed = refused.proposal.image.bytes;
    assert_eq!(proposed.destination(), Some("archive"));
    assert_eq!(proposed.version(), picture.bytes.version());
    assert!(Arc::ptr_eq(&bytes, &proposed.pending().unwrap()));
    Ok(())
}

#[test]
fn an_unbound_version_cannot_be_opened_or_saved_as_a_new_work() -> Result<(), ImageError> {
    let original = Picture::encode("Bay", &Image::new_rgba8(3, 2))?;
    let row = original.try_leaf_scalars().unwrap();
    let picture = Picture::try_from_row(&mut row.into_iter()).unwrap();
    let error = immediate(picture.open()).unwrap_err();
    assert!(matches!(
        error,
        OpenError::Data(kor_data::Error::Unavailable)
    ));
    assert!(error.source().unwrap().is::<kor_data::Error>());
    let Err(refused) = immediate(picture.save()) else {
        panic!("the original bytes are unavailable")
    };
    assert!(matches!(refused.reason, kor_data::Error::Unavailable));
    assert_eq!(
        refused.proposal.image.bytes.version(),
        original.bytes.version()
    );
    let archive = Gallery::named("archive");
    let refused = immediate(picture.save_to(&archive)).err().unwrap();
    assert!(matches!(refused.reason, kor_data::Error::Unavailable));
    let proposed = refused.proposal.image.bytes;
    assert_eq!(proposed.destination(), Some("archive"));
    assert_eq!(picture.bytes.destination(), None);
    assert_eq!(proposed.version(), original.bytes.version());
    assert!(proposed.pending().is_none());
    Ok(())
}
