# P7 · Prepare a campaign for publication

Give [Press](src/lib.rs) a [Marketing release](../marketing/README.md) and an image description written for your readers. It returns an HTML figure and the typed ID of the original artwork.

```rust
# fn publish(release: &p7_marketing::Release) -> Result<(), p7_press::PressError> {
use p7_press::press_copy;

let figure = press_copy(release, "A yellow sun rises above turquoise water.")?;
let source = figure.artwork;
let html = figure.html;
# Ok(())
# }
```

Press borrows the release. It takes the caption from the poster's title, preserving its original case. [Media](../../../pillars/kor-media/README.md) resizes the finished page to fit within 540 pixels and encodes the PNG. The HTML embeds those bytes, so readers need no access to the original catalog. The host can use the separate artwork ID to build its own link.

The editor supplies the description. Press rejects a blank one and escapes both text fields for HTML. It does no OCR, database work or rerendering. All it needs from Marketing is the existing title, page and catalog identity. No upstream changes or private hooks were needed.

The [outside consumer](tests/publication.rs) uses a generated scene and an uploaded PNG. It checks the Unicode descriptions, decodes the embedded pages, compares their pixels with the corresponding prints and reopens the correct originals.

```sh
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p7-press
```
