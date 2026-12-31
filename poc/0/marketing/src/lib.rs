#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use kor_data::{Refused, Tracked};
use kor_media::Image;
use kor_media::library::{Artwork, Gallery};
use p7_poster::{Picture, Poster, RenderError};
use std::fmt;

/// A headline and an optional gallery for the campaign's original pictures.
pub struct Campaign {
    headline: String,
    gallery: Option<Gallery>,
}

/// A caller can print the page, revise the layout or edit the catalog entry.
pub struct Release {
    pub poster: Poster,
    pub page: Image,
    pub work: Tracked<Artwork>,
}

impl Campaign {
    /// Follow the application's usual placement.
    pub fn new(headline: impl Into<String>) -> Self {
        Self {
            headline: headline.into(),
            gallery: None,
        }
    }

    /// Choose a campaign default. The caller can still override it for one release.
    pub fn in_gallery(mut self, gallery: Gallery) -> Self {
        self.gallery = Some(gallery);
        self
    }

    /// Make an independent layout from the headline and supplied picture.
    pub fn poster(&self, artwork: Picture) -> Poster {
        Poster::new(&self.headline, artwork)
    }

    /// Render before saving. Only the picture receives a catalog entry.
    pub async fn render_and_save_original(
        &self,
        artwork: Picture,
    ) -> Result<Release, ReleaseError> {
        let poster = self.poster(artwork);
        let page = match poster.render().await {
            Ok(page) => page,
            Err(reason) => {
                return Err(ReleaseError::Render {
                    poster: Box::new(poster),
                    reason,
                });
            }
        };
        let work = match &self.gallery {
            Some(gallery) if Gallery::scoped().is_none() => poster.artwork.save_to(gallery).await,
            _ => poster.artwork.save().await,
        }
        .map_err(|refused| ReleaseError::Save(Box::new(refused)))?;
        Ok(Release { poster, page, work })
    }
}

/// Recover the proposed layout on a rendering error, or the exact artwork
/// proposal and its generated identity on a refused save.
pub enum ReleaseError {
    Render {
        poster: Box<Poster>,
        reason: RenderError,
    },
    Save(Box<Refused<Artwork>>),
}

impl fmt::Display for ReleaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Render { reason, .. } => write!(f, "Could not render the poster. {reason}"),
            Self::Save(refused) => write!(f, "Could not confirm the artwork save. {refused}"),
        }
    }
}

impl fmt::Debug for ReleaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl std::error::Error for ReleaseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(match self {
            Self::Render { reason, .. } => reason,
            Self::Save(refused) => &**refused,
        })
    }
}
