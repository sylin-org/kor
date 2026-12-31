#![forbid(unsafe_code)]

use image::{ImageFormat, Rgba, RgbaImage};
use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

type Test = Result<(), Box<dyn std::error::Error>>;

fn workspace() -> io::Result<TempDir> {
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target");
    fs::create_dir_all(&target)?;
    tempfile::Builder::new()
        .prefix("thumbnail-")
        .tempdir_in(target)
}

fn run(input: &Path, output: &Path, bound: &str) -> io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_p0-thumbnail"))
        .arg(input)
        .arg(output)
        .arg(bound)
        .output()
}

fn pixels(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        let red = if x < width / 2 { 216 } else { 18 };
        let green = if y < height / 2 { 32 } else { 164 };
        Rgba([red, green, 80, 255 - red])
    })
}

#[test]
fn landscape_and_portrait_copies_keep_their_proportions_and_color_regions() -> Test {
    for (w, h) in [(12, 8), (8, 12)] {
        let dir = workspace()?;
        let input = dir.path().join("original.png");
        let output = dir.path().join("preview.png");
        let original = pixels(w, h);
        original.save(&input)?;
        let bytes = fs::read(&input)?;

        let result = run(&input, &output, "6")?;
        assert!(result.status.success(), "{result:?}");
        let (width, height) = (w / 2, h / 2);
        assert_eq!(
            String::from_utf8(result.stdout)?.trim(),
            format!("{width}x{height}")
        );
        let copy =
            image::load_from_memory_with_format(&fs::read(output)?, ImageFormat::Png)?.into_rgba8();
        assert_eq!(copy.dimensions(), (width, height));
        for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            assert_eq!(
                copy.get_pixel(x * (width - 1), y * (height - 1)),
                original.get_pixel(x * (w - 1), y * (h - 1))
            );
        }
        assert_eq!(fs::read(input)?, bytes);
    }
    Ok(())
}

#[test]
fn a_smaller_image_keeps_every_pixel_and_existing_files_are_never_replaced() -> Test {
    let dir = workspace()?;
    let input = dir.path().join("small.png");
    let output = dir.path().join("copy.png");
    let original = pixels(4, 3);
    original.save(&input)?;
    let before = fs::read(&input)?;
    let result = run(&input, &output, "99")?;
    assert!(result.status.success(), "{result:?}");
    assert_eq!(image::open(&output)?.into_rgba8(), original);
    let saved = fs::read(&output)?;
    for destination in [&input, &output] {
        assert!(!run(&input, destination, "1")?.status.success());
    }
    assert_eq!(fs::read(input)?, before);
    assert_eq!(fs::read(output)?, saved);
    Ok(())
}

#[test]
fn invalid_bounds_and_corrupt_input_leave_no_output() -> Test {
    let dir = workspace()?;
    let input = dir.path().join("source.png");
    let output = dir.path().join("copy.png");
    pixels(4, 3).save(&input)?;
    for bound in ["0", "-1", "1.5", "4294967296"] {
        let result = run(&input, &output, bound)?;
        assert!(!result.status.success());
        assert!(String::from_utf8(result.stderr)?.contains("MAX_SIDE"));
        assert!(!output.try_exists()?);
    }
    fs::write(&input, b"broken PNG")?;
    assert!(!run(&input, &output, "2")?.status.success());
    assert!(!output.try_exists()?);
    Ok(())
}
