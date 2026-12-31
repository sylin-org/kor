#![forbid(unsafe_code)]

use image::Rgba;
use kor_media::{GenericImageView, Image, ImageError, RgbaImage, thumbnail};

fn original(width: u32, height: u32) -> Image {
    RgbaImage::from_fn(width, height, |x, y| {
        let red = if x < width / 2 { 216 } else { 18 };
        let green = if y < height / 2 { 32 } else { 164 };
        Rgba([red, green, 80, 255 - red])
    })
    .into()
}

// An existing pixel consumer can take the result without a conversion.
fn alpha_range(image: &image::DynamicImage) -> (u8, u8) {
    image.pixels().fold((255, 0), |(low, high), (_, _, pixel)| {
        (low.min(pixel[3]), high.max(pixel[3]))
    })
}

#[test]
fn one_source_supplies_two_sizes_and_a_pixel_reader() -> Result<(), ImageError> {
    for (w, h) in [(12, 8), (8, 12)] {
        let source = original(w, h);
        let preview = thumbnail(&source, 6)?;
        let sample = thumbnail(&source, 3)?;
        assert_eq!(preview.dimensions(), (w / 2, h / 2));
        assert_eq!(sample.dimensions(), (w / 4, h / 4));
        assert_eq!(alpha_range(&preview), (39, 237));

        for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            assert_eq!(
                preview.get_pixel(x * (w / 2 - 1), y * (h / 2 - 1)),
                source.get_pixel(x * (w - 1), y * (h - 1))
            );
        }
        assert_eq!(source, original(w, h));
    }
    Ok(())
}

#[test]
fn a_small_source_keeps_every_pixel_when_its_copy_changes() -> Result<(), ImageError> {
    let source = original(4, 3);
    let mut copy = thumbnail(&source, 99)?;
    assert_eq!(copy.dimensions(), (4, 3));
    assert_eq!(copy, source);
    copy.invert();
    assert_ne!(copy, source);
    assert_eq!(source, original(4, 3));
    assert_eq!(thumbnail(&source, 1)?.dimensions(), (1, 1));
    Ok(())
}

#[test]
fn zero_bounds_and_empty_sources_are_rejected() {
    for (source, limit) in [
        (original(4, 3), 0),
        (original(0, 3), 2),
        (original(4, 0), 2),
    ] {
        assert!(matches!(
            thumbnail(&source, limit),
            Err(ImageError::Parameter(_))
        ));
    }
}

#[cfg(feature = "png")]
#[test]
fn one_decode_can_feed_a_png_encoder_and_an_independent_reader() -> Result<(), ImageError> {
    use kor_media::png;

    let pixels = original(12, 8);
    let input = png::encode(&pixels)?;
    let source = png::decode(&input)?;
    let preview = thumbnail(&source, 6)?;
    let sample = thumbnail(&source, 3)?;
    let bytes = png::encode(&preview)?;
    let reopened = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)?;
    assert_eq!(reopened, preview);
    assert_eq!(reopened.dimensions(), (6, 4));
    assert_eq!(sample.dimensions(), (3, 2));
    assert_eq!(alpha_range(&sample), (39, 237));
    assert_eq!(source, pixels);
    assert!(png::decode(b"broken PNG").is_err());
    Ok(())
}
