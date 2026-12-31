#![forbid(unsafe_code)]

use image::{DynamicImage, GenericImageView, ImageFormat, imageops::FilterType};
use std::env;
use std::error::Error;
use std::fs::File;
use std::io::BufReader;
use std::num::NonZeroU32;
use std::path::Path;

fn thumbnail(source: &DynamicImage, max_side: NonZeroU32) -> DynamicImage {
    let limit = max_side.get();
    source.resize(
        limit.min(source.width()),
        limit.min(source.height()),
        FilterType::Triangle,
    )
}

fn write_png(copy: &DynamicImage, output: &Path) -> image::ImageResult<()> {
    copy.write_to(File::create_new(output)?, ImageFormat::Png)
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [input, output, bound] = args.as_slice() else {
        return Err("usage: p0-thumbnail INPUT OUTPUT MAX_SIDE".into());
    };
    let max_side = bound
        .to_str()
        .and_then(|s| s.parse().ok())
        .ok_or("MAX_SIDE must be a positive integer in pixels")?;
    let source = image::load(BufReader::new(File::open(input)?), ImageFormat::Png)?;
    let copy = thumbnail(&source, max_side);
    let (width, height) = copy.dimensions();
    write_png(&copy, Path::new(output))?;
    println!("{width}x{height}");
    Ok(())
}
