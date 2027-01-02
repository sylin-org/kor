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

## Share a preview renderer

Enable `previews` when several contributors choose encoders or size limits. A caller can ask for a smaller copy or a particular format.

```rust
# #[cfg(all(feature = "previews", feature = "png"))]
# fn main() -> Result<(), Box<dyn std::error::Error>> {
use kor::App;
use kor_media::{Image, png, previews::{self, Preview, Previews, limit}};

struct Display(u32);
let app = App::builder()
    .with(previews::module())
    .with(png::ENCODER)
    .with(limit(|screen: &Display| screen.0))
    .context(Display(640))
    .build()?;

let image = Image::new_rgba8(1280, 10);
let sent = app.run(|p: &Previews| {
    p.render(&image, Preview::default().max_side(512).require("image/png"))
})??;
assert_eq!(sent.dimensions, (512, 4));
assert_eq!(sent.decision.max_side, 512);

let attachment = app.run(|p: &Previews| {
    p.prepare(Preview::default().max_side(512).require("image/png"))
})??;
let sketch = Image::new_rgba8(10, 1280);
let first = attachment.render(&image)?;
let second = attachment.render(&sketch)?;
assert_eq!(first.dimensions, (512, 4));
assert_eq!(second.dimensions, (4, 512));
assert_eq!(attachment.decision(), &second.decision);
# Ok(())
# }
# #[cfg(not(all(feature = "previews", feature = "png")))]
# fn main() {}
```

Offer another `Encoder { format, encode }` with a function like `png::encode`. Media checks visible declarations at build and rejects duplicate format names. It compares names exactly. By default it chooses PNG if available, then a sole remaining offer. Otherwise the caller must choose. Conflicting requirements, an absent encoder and an encoding failure each return a distinct error.

The default size is 1024 pixels. Explicit `max_side` calls replace that default and the smallest wins. Each installed `limit` also caps the result and requires its fact at use. Removing the declaration removes that read. With no limits, rendering reads no display facts. The standalone `thumbnail` always uses the bound its caller supplies.

Inspect `p.encoders()` with LinqR or call `p.resolve(request)` to check a particular request without processing pixels. Each render reports the decision it used, including the requested ceilings and each contributed limit. Match the installation IDs against the same app's capabilities. The report contains no display object or image bytes.

Use `p.prepare(request)` when several images should share a decision. Preparation consumes the request and reads the current limits once. The returned `Prepared` owns the decision and the selected encoder. It can outlive the app. Each render resizes and encodes its own input and copies the decision into the result. Prepare again to pick up a changed display or a new set of offers. An encoder is an ordinary function and can still fail on each call.

The [independent example](../../poc/0/previews/tests/composition.rs) adds WebP, an export menu and a PNG-only Messaging call. The `previews` feature adds Core and LinqR. It works without Data or the default PNG codec.

### Watch preview sizes

Enable `watch` to let an export monitor check its byte budget. The host chooses the audience by supplying `Encodings` in the rendering scope. Give the monitor a question it can narrow.

```rust
# #[cfg(all(feature = "watch", feature = "png"))]
# fn main() -> Result<(), Box<dyn std::error::Error>> {
use kor::{App, watch::EventWatch};
use kor_media::{Image, png, previews::{self, Encoded, Encodings, Preview, Previews}};

fn monitor(outputs: EventWatch<Encoded>) {
    outputs.watch(|e| e.bytes > 65536).when(|e| {
        eprintln!("{} × {} preview used {} bytes", e.width, e.height, e.bytes);
    });
}

let exports = Encodings::default();
let outputs = exports.watch(|e| e.width > 0);
let app = App::builder()
    .with(previews::module())
    .with(png::ENCODER)
    .context(exports)
    .react(|| monitor(outputs))
    .build()?;
let image = Image::new_rgba8(1280, 10);
app.run(|p: &Previews| p.render(&image, Preview::default()))??;
# Ok(())
# }
# #[cfg(not(all(feature = "watch", feature = "png")))]
# fn main() {}
```

Use one source per audience. An inherited source covers every render in its scope, including nested work unless the host replaces it. Code with access to the scope can read that fact. Give listeners outside the trusted scope a narrower question and use `allowed_by` for revocable access. Here the app owns the listener. Calling `when` inside a running operation limits its lifetime to that operation.

Both render paths report the dimensions sent to the encoder and the byte count it returned on success. Preparation reports nothing and retains no listeners. Reusing a plan after leaving the app still works. This evidence says nothing about storage, the original pixels or which display limit applied. Delivery is synchronous. A busy source or an unwinding callback can lose a report. Check `Encodings::missed()` for refused or interrupted reports.

## Save the picture or the work that owns it

Enable `library` to keep a PNG with its title and dimensions. The [picture](src/library.rs) is an ordinary embedded value. Saving a handbill with a picture creates a handbill. Save the picture itself when you want a work you can find again independently.

```rust
# #[cfg(feature = "library")]
# async fn exhibit(bytes: Vec<u8>) -> Result<(), Box<dyn std::error::Error>> {
use kor_media::library::{Artwork, Picture};
use kor_data::Record;

let cover = Picture::from_png("North", bytes)?;
let work = cover.save().await?;
let found = Artwork::get(work.id).require().await?;
let original = found.image.open().await?;
let labels = Artwork::query(|a| a.image.width > a.image.height)
    .select(|a| a.image.title).all().await?;
# Ok(())
# }
```

The [host](../../poc/0/assets/README.md) chooses where the bytes live. `Picture::save` borrows the picture and inserts a new `Artwork`. The caller can still render the handbill. Media shares fresh encoded bytes or copies stored bytes without encoding the PNG again. A refused insert returns the proposed artwork, including its generated ID.

To rename a work, edit the title on a mutable `Artwork` and call `work.save().await?`. To [replace an image](../../docs/architecture/ownership.md#what-changed), save the new picture and update the reference to its new ID. The new `Artwork.id` identifies the catalog entry. Its `image.bytes` refers to a separate immutable object. The previous work remains available while its owner keeps it. The prototype uses public fields, so this pattern relies on the caller choosing `Picture::save` for replacement.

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

The first save follows the application's default. In the exhibition scope only the middle save goes to the archive. The cover offers a preference, so the caller's exhibition wins. The sketch requests the archive explicitly. [Marketing](../../poc/0/marketing/src/lib.rs) passes its optional gallery straight to `save_preferring`. With `None` the result is the same as `save()`. These are independent creates. Each work gets its own artwork ID and a fresh object ID for its bytes, even when two saves share the same in-memory PNG. The two `?` operators handle entering the scope and saving the work.

The host binds the offered names for `Artwork.image.bytes` and can set a default with `.context(exhibition)`. An unknown name fails before reading the source image. Gallery choices leave the handbill and other models alone. Continue to look up any work with `Artwork::get(id).require()`. Opening it uses its recorded placement.

If the gallery is unavailable or the source cannot open, the refused proposal keeps the requested name and the source object ID. Correct the choice or restore access, then repeat the picture save. If the copy was prepared and the record write failed, the proposal already carries the new object ID and its selected destination. Reconcile an unknown commit by the proposed artwork ID before retrying.
