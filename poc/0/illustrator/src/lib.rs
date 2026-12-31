#![forbid(unsafe_code)]
//! Draw a model's instructions on a white 512-pixel square.

use kor_ai::{Answer, Error};
use kor_media::{Image, RgbaImage};
use schemars::JsonSchema;
use serde::Deserialize;

/// The caller selects an artist. The local renderer owns the palette and size limits.
pub async fn draw(artist: &impl Answer, request: &str) -> Result<Image, Error> {
    let design: Illustration = artist.ask(&format!(
        "Design an icon of {request} on white paper. Choose the color, shape and a radius between 120 and 210 pixels."
    )).await?;
    Ok(design.render())
}

#[derive(Debug, JsonSchema, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Shape {
    Circle,
    Triangle,
    Square,
    Diamond,
}

#[derive(Debug, JsonSchema, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Color {
    Red,
    Blue,
    Green,
    Black,
}

impl Color {
    fn rgba(&self) -> [u8; 4] {
        match self {
            Self::Red => [255, 0, 0, 255],
            Self::Blue => [0, 0, 255, 255],
            Self::Green => [0, 160, 0, 255],
            Self::Black => [0, 0, 0, 255],
        }
    }
}

#[derive(JsonSchema, Deserialize)]
#[serde(deny_unknown_fields)]
struct Illustration {
    shape: Shape,
    color: Color,
    radius: u8,
}

impl Illustration {
    fn render(&self) -> Image {
        let mut pixels = RgbaImage::new(512, 512);
        let r = i32::from(self.radius).clamp(100, 224);
        for (x, y, pixel) in pixels.enumerate_pixels_mut() {
            let x = x as i32 - 256;
            let y = y as i32 - 256;
            let inside = match self.shape {
                Shape::Circle => x * x + y * y <= r * r,
                Shape::Triangle => y <= r && 2 * x.abs() <= r + y,
                Shape::Square => x.abs().max(y.abs()) <= r,
                Shape::Diamond => x.abs() + y.abs() <= r,
            };
            pixel.0 = if inside { self.color.rgba() } else { [255; 4] };
        }
        pixels.into()
    }
}
