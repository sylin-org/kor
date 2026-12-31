//! Keep a picture in another model or save it as an independent work.

use crate::{GenericImageView, Image, ImageError, png};
use kor::{entity, new, value};
use kor_data::{Blob, Record, Refused, Tracked};
use std::fmt;

/// Query the title and dimensions without opening the PNG.
#[value]
#[derive(Clone)]
pub struct Picture {
    pub title: String,
    pub width: u64,
    pub height: u64,
    pub bytes: Blob,
}

/// A picture with its own identity that can be edited independently.
#[entity]
pub struct Artwork {
    pub image: Picture,
}

/// A named destination for newly saved artwork in the current catalog.
pub type Gallery = kor_data::Destination<Artwork>;

impl Picture {
    /// Validate an existing PNG and keep its original bytes.
    pub fn from_png(title: impl Into<String>, bytes: Vec<u8>) -> Result<Self, ImageError> {
        let pixels = png::decode(&bytes)?;
        Ok(Self::from_parts(title, &pixels, bytes))
    }

    /// Encode a PNG while leaving the pixels available for further work.
    pub fn encode(title: impl Into<String>, pixels: &Image) -> Result<Self, ImageError> {
        Ok(Self::from_parts(title, pixels, png::encode(pixels)?))
    }

    fn from_parts(title: impl Into<String>, pixels: &Image, bytes: Vec<u8>) -> Self {
        Self {
            title: title.into(),
            width: pixels.width().into(),
            height: pixels.height().into(),
            bytes: bytes.into(),
        }
    }

    /// Decode the recorded version and check it against the declared dimensions.
    pub async fn open(&self) -> Result<Image, OpenError> {
        let bytes = self.bytes.open().await.map_err(OpenError::Data)?;
        let pixels = png::decode(&bytes).map_err(OpenError::Decode)?;
        let expected = (self.width, self.height);
        let (width, height) = pixels.dimensions();
        if expected != (width.into(), height.into()) {
            return Err(OpenError::Dimensions {
                expected,
                actual: (width, height),
            });
        }
        Ok(pixels)
    }
}

#[allow(
    clippy::result_large_err,
    reason = "Keep Record::save's owned refusal. The tracked work already needs as much space."
)]
impl Picture {
    /// Save a new work without changing the source picture or re-encoding it.
    /// A refused save returns the proposal, including its generated identity.
    pub async fn save(&self) -> Result<Tracked<Artwork>, Refused<Artwork>> {
        self.create(None).await
    }

    /// Choose a gallery for this work alone, leaving the surrounding default intact.
    pub async fn save_to(&self, gallery: &Gallery) -> Result<Tracked<Artwork>, Refused<Artwork>> {
        self.create(Some(gallery)).await
    }

    async fn create(
        &self,
        gallery: Option<&Gallery>,
    ) -> Result<Tracked<Artwork>, Refused<Artwork>> {
        let mut proposal = new!(Artwork {
            image: self.clone()
        });
        match self
            .bytes
            .copy_for::<Artwork>(|a| a.image.bytes, gallery)
            .await
        {
            Ok(bytes) => proposal.image.bytes = bytes,
            Err(refused) => {
                proposal.image.bytes = refused.proposal;
                return Err(Refused {
                    proposal,
                    reason: refused.reason,
                });
            }
        }
        proposal.save().await
    }
}

/// The recorded bytes were unavailable, invalid or inconsistent with the picture.
#[derive(Debug)]
pub enum OpenError {
    Data(kor_data::Error),
    Decode(ImageError),
    Dimensions {
        expected: (u64, u64),
        actual: (u32, u32),
    },
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Data(error) => error.fmt(f),
            Self::Decode(error) => error.fmt(f),
            Self::Dimensions { expected, actual } => write!(
                f,
                "The picture records {} by {} pixels but the PNG contains {} by {}.",
                expected.0, expected.1, actual.0, actual.1
            ),
        }
    }
}

impl std::error::Error for OpenError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Data(error) => Some(error),
            Self::Decode(error) => Some(error),
            Self::Dimensions { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests;
