# KoR Media

Give two callers different sizes of the same image and keep the original.

```rust
use kor_media::{Image, ImageError, thumbnail};

fn previews(original: &Image) -> Result<(Image, Image), ImageError> {
    let preview = thumbnail(original, 320)?;
    let sample = thumbnail(original, 32)?;
    Ok((preview, sample))
}
```

The default `png` feature lets you start from `kor_media::png::decode(bytes)?` and encode just the preview with `kor_media::png::encode(&preview)?`. Both operations work in memory.

Already have pixels? Set `default-features = false` on `kor-media` to leave out the codec.

```rust
use kor_media::{GenericImageView, Image, ImageError, RgbaImage, thumbnail};

fn main() -> Result<(), ImageError> {
    let pixels = RgbaImage::from_raw(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 128]).unwrap();
    let original = Image::from(pixels);
    let small = thumbnail(&original, 1)?;
    assert_eq!(small.dimensions(), (1, 1));
    assert_eq!(original.dimensions(), (2, 1));
    Ok(())
}
```

`Image` is the `image` crate's `DynamicImage`. An existing function that accepts `&DynamicImage` can borrow any result. A caller who needs a different filter can use the image's own `resize` method.

## What changed from direct Rust?

The [direct caller](../../poc/0/direct/thumbnail/src/main.rs) chooses a size, clamps both dimensions, picks a filter and writes a new file. Here `thumbnail` owns the fit rule. It rejects zero or empty input, preserves proportions to the nearest pixel and uses triangle filtering when shrinking. An image that already fits gets an independent copy at its original size.

The caller still chooses the bound and whether to encode, display or save the result. A file destination, overwrite checks and argument parsing still belong to that caller. These operations need no application host, database, storage service or registration.

The [integration tests](tests/thumbnail.rs) repeat the portrait, landscape and small-image cases from [P0](../../poc/0/direct/README.md). They also pass a result to an ordinary pixel reader and edit a copy independently. Run both configurations from the workspace root.

```sh
cargo test --locked -p kor-media
cargo test --locked -p kor-media --no-default-features
cargo tree --locked -p kor-media --no-default-features --edges normal,build
```

## Save the picture or the work that owns it

Enable `library` to keep a PNG with its title and dimensions. The [picture](src/library.rs) is an ordinary embedded value. Saving a handbill with a picture creates a handbill. Save the picture itself when you want a work you can find again independently.

```rust
# #[cfg(feature = "library")]
# async fn exhibit(bytes: Vec<u8>) -> Result<(), Box<dyn std::error::Error>> {
use kor_media::library::{Artwork, Picture};
use kor_data::Record;

let cover = Picture::from_png("North", bytes)?;
let work = cover.save().await?;
let found = Artwork::require(work.id).await?;
let original = found.image.open().await?;
let labels = Artwork::query(|a| a.image.width > a.image.height)
    .select(|a| a.image.title).all().await?;
# Ok(())
# }
```

The [host](../../poc/0/assets/README.md) chooses where the bytes live. The catalog uses Data's ordinary identity, query and edit operations. `Picture::save` borrows the value. Your next line can still render the whole handbill. It shares fresh encoded bytes and copies an observed version into the new owner's care. Neither case encodes the PNG again. A refused save returns the proposed artwork, including its generated ID.

`Picture::encode(title, &image)` starts from pixels. `open` checks the stored dimensions against the decoded image. The library feature needs Data and PNG support. Media still has no database driver or Storage dependency.

## Choose a gallery

Use `save_to` for one exception. Use `scope` when several pictures belong together. A contributor can offer a default with `save_preferring`.

```rust
# #[cfg(feature = "library")]
# async fn exhibit(cover: &kor_media::library::Picture, sketch: &kor_media::library::Picture)
#     -> Result<(), Box<dyn std::error::Error>> {
use kor_media::library::Gallery;

let exhibition = Gallery::named("exhibition");
let archive = Gallery::named("archive");

let original = cover.save().await?;
exhibition.scope(async {
    cover.save_preferring(archive).await?;
    sketch.save_to(&archive).await?;
    sketch.save().await
}).await??;
# Ok(())
# }
```

The first save follows the application's default. In the exhibition scope only the middle save goes to the archive. The cover offers a preference, so the caller's exhibition wins. The sketch requests the archive explicitly. [Marketing](../../poc/0/marketing/src/lib.rs) passes its optional gallery straight to `save_preferring`. With `None` the result is the same as `save()`. These are independent creates. Each work gets its own ID and content version, even when two saves share the same in-memory PNG. The two `?` operators handle entering the scope and saving the work.

The host binds the offered names for `Artwork.image.bytes` and can set a default with `.context(exhibition)`. An unknown name fails before reading the source image. Gallery choices leave the handbill and other models alone. Continue to look up any work with `Artwork::require(id)`. Opening it uses its recorded placement.

If the gallery is unavailable or the source cannot open, the refused proposal keeps the requested name and the source version. Correct the choice or restore access, then repeat the picture save. If the copy was prepared and the record write failed, the proposal already carries the new version and its selected destination. Reconcile an unknown commit by the proposed artwork ID before retrying.
