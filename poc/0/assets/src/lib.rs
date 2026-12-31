#![forbid(unsafe_code)]
//! The gallery's two uses for a borrowed image. The caller supplies the
//! analysis step and chooses whether to keep either result.
use kor_media::{Image, ImageError, thumbnail};

pub struct Views {
    pub preview: Image,
    pub sample: Image,
}

pub fn recipe(
    original: &Image,
    analyze: impl FnOnce(&Image) -> Result<Image, ImageError>,
) -> Result<Views, ImageError> {
    Ok(Views {
        preview: thumbnail(original, 320)?,
        sample: analyze(original)?,
    })
}
