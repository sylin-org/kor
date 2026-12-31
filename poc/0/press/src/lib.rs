#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use base64::{Engine, engine::general_purpose::STANDARD};
use kor_media::library::ArtworkId;
use kor_media::{ImageError, png, thumbnail};
use p7_marketing::Release;
use std::fmt;

/// A self-contained HTML figure and the catalog identity of its source artwork.
#[derive(Debug)]
pub struct Figure {
    pub html: String,
    pub artwork: ArtworkId,
}

/// Publish the existing page at up to 540 pixels on its longest side.
/// The editor supplies a description for the intended audience.
pub fn press_copy(release: &Release, alt: &str) -> Result<Figure, PressError> {
    if alt.trim().is_empty() {
        return Err(PressError::EmptyDescription);
    }
    let page = thumbnail(&release.page, 540).map_err(PressError::Image)?;
    let png = STANDARD.encode(png::encode(&page).map_err(PressError::Image)?);
    let html = format!(
        r#"<figure><img width="{}" height="{}" alt="{}" src="data:image/png;base64,{}"><figcaption>{}</figcaption></figure>"#,
        page.width(),
        page.height(),
        escape(alt),
        png,
        escape(&release.poster.title)
    );
    Ok(Figure {
        html,
        artwork: release.work.id,
    })
}

// Both a text node and a quoted attribute can use this same escaped text.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

#[derive(Debug)]
pub enum PressError {
    EmptyDescription,
    Image(ImageError),
}

impl fmt::Display for PressError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyDescription => {
                f.write_str("Describe the image for readers who cannot see it.")
            }
            Self::Image(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for PressError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::EmptyDescription => None,
            Self::Image(error) => Some(error),
        }
    }
}
