#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

mod lettering;

use image::{Rgba, imageops};
use kor::entity;
use kor_media::library::OpenError;
pub use kor_media::library::Picture;
use kor_media::{Image, RgbaImage};
use std::fmt;

#[entity]
pub struct Poster {
    pub title: String,
    pub artwork: Picture,
}

const WIDTH: u32 = 864;
const HEIGHT: u32 = 1080;
const MARGIN: u32 = 48;
const SPAN: u32 = WIDTH - 2 * MARGIN;
const PAPER: Rgba<u8> = Rgba([255, 249, 231, 255]);
const INK: Rgba<u8> = Rgba([18, 34, 60, 255]);
const ACCENT: Rgba<u8> = Rgba([234, 66, 38, 255]);

impl Poster {
    pub fn new(title: impl Into<String>, artwork: Picture) -> Self {
        kor::new!(Self {
            title: title.into(),
            artwork
        })
    }

    /// Fit the entire picture above a one- or two-line headline.
    pub async fn render(&self) -> Result<Image, RenderError> {
        let lines = lettering::lines(&self.title)?;
        let pixels = self.artwork.open().await.map_err(RenderError::Artwork)?;
        let mut page = RgbaImage::from_pixel(WIDTH, HEIGHT, PAPER);
        let headline_top = lettering::draw(&mut page, &lines);
        fill(&mut page, MARGIN, headline_top - 32, SPAN, 8, INK);
        fill(&mut page, MARGIN, headline_top - 32, SPAN / 6, 8, ACCENT);

        let height = headline_top - 56 - MARGIN;
        let picture = pixels.resize(SPAN, height, imageops::FilterType::Lanczos3);
        let x = MARGIN + (SPAN - picture.width()) / 2;
        let y = MARGIN + (height - picture.height()) / 2;
        fill(&mut page, MARGIN, MARGIN, SPAN, height, INK);
        imageops::overlay(&mut page, &picture, x.into(), y.into());
        Ok(page.into())
    }
}

fn fill(page: &mut RgbaImage, x: u32, y: u32, width: u32, height: u32, color: Rgba<u8>) {
    for row in y..y + height {
        for col in x..x + width {
            page.put_pixel(col, row, color);
        }
    }
}

#[derive(Debug)]
pub enum RenderError {
    EmptyTitle,
    Unsupported(char),
    TitleTooLong,
    Artwork(OpenError),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyTitle => f.write_str("Give the poster a headline."),
            Self::Unsupported(ch) => write!(f, "The poster alphabet has no glyph for {ch:?}."),
            Self::TitleTooLong => {
                f.write_str("Use a headline that fits two lines of 20 characters each.")
            }
            Self::Artwork(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for RenderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Artwork(error) => Some(error),
            _ => None,
        }
    }
}
