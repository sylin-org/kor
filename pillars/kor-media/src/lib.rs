#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

#[cfg(feature = "library")]
pub mod library;

#[cfg(feature = "previews")]
pub mod previews;

use image::error::{ParameterError, ParameterErrorKind};
use image::imageops::FilterType;
pub use image::{DynamicImage as Image, GenericImageView, ImageError, RgbaImage};

/// Make an independent copy whose longest side is at most `max_side` pixels.
///
/// Preserve proportions to the nearest pixel. Images already within the
/// bound retain every pixel. A zero bound or an empty source is invalid.
pub fn thumbnail(source: &Image, max_side: u32) -> Result<Image, ImageError> {
    let (width, height) = source.dimensions();
    if max_side == 0 || width == 0 || height == 0 {
        return Err(ImageError::Parameter(ParameterError::from_kind(
            ParameterErrorKind::DimensionMismatch,
        )));
    }
    Ok(source.resize(
        max_side.min(width),
        max_side.min(height),
        FilterType::Triangle,
    ))
}

/// Convert between PNG bytes and ordinary image pixels.
///
/// ```
/// use kor_media::{Image, ImageError, png, thumbnail};
///
/// fn previews(bytes: &[u8]) -> Result<(Vec<u8>, Image), ImageError> {
///     let original = png::decode(bytes)?;
///     let preview = thumbnail(&original, 320)?;
///     let sample = thumbnail(&original, 32)?;
///     Ok((png::encode(&preview)?, sample))
/// }
/// ```
#[cfg(feature = "png")]
pub mod png {
    use super::{Image, ImageError};
    use image::ImageFormat;
    use image::codecs::png::PngEncoder;

    /// Offer PNG to a composed preview service.
    #[cfg(feature = "previews")]
    pub const ENCODER: super::previews::Encoder = super::previews::Encoder {
        format: "image/png",
        encode,
    };

    /// Decode one PNG from caller-owned bytes.
    pub fn decode(bytes: &[u8]) -> Result<Image, ImageError> {
        image::load_from_memory_with_format(bytes, ImageFormat::Png)
    }

    /// Encode a PNG in memory, leaving the image available to other callers.
    pub fn encode(image: &Image) -> Result<Vec<u8>, ImageError> {
        let mut bytes = Vec::new();
        image.write_with_encoder(PngEncoder::new(&mut bytes))?;
        Ok(bytes)
    }
}
