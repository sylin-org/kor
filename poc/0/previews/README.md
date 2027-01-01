# P6 · Preview a committed screenshot

The [contributor](src/lib.rs) uses the support application's [attachment rule](../attachments/README.md) to request and prepare previews. This application chooses to check the source image and permission in the transaction that publishes the preview. Each worker author decides which conditions apply to their work.

```rust
# async fn run(id: i64) -> Result<(), kor_data::Error> {
use p6_previews::prepare;

if let Some(prepared) = prepare(id).await? {
    prepared.publish().await?;
}
# Ok(())
# }
```

The host registers `work()` on the attachment table. A screenshot that still matches after an edit keeps one pending request. Publishing a preview or revoking permission removes the request in the same commit as the edit.

```rust
# async fn bind(db: &kor_data_relational::Database) -> Result<(), Box<dyn std::error::Error>> {
use kor::App;
use kor_data::Manage;
use p6_attachments::Attachment;
use p6_previews::work;

let files = db.table::<Attachment>()?.with(work())?;
files.ensure().await?;
let queue = files.outbox()?;
let app = App::builder().store(files).build()?;
# Ok(())
# }
```

Read `queue.pending().await?` from a trusted worker. It lists the whole binding and leaves the requests available to other workers. Establish the request’s authorized scope before running the first snippet.

`prepare` checks the rule against the current attachment before opening its bytes. It decodes the PNG and renders a thumbnail outside the write transaction. Publication reads the attachment again inside a transaction. The worker compares the source object ID and checks the application’s rule. A different source, a revoked permission or an existing preview ends the attempt. A note already present on the new read survives publication. The example uses inline content to commit the preview and the queue change together.

The permission in this experiment lives on the attachment. The worker cannot see a change made only in another system. A read followed by a save gives no general assurance against intervening changes. Check the behavior of the selected engine under concurrent publication.

The [process test](tests/publication.rs) exits during creation, replacement and publication after the database has changed the request. It also exits after rendering, revokes permission, replaces the screenshot, races two processes and checks the winning pixels after restart. An explicit rollback restores the source bytes, permission and pending request. A second table containing the same attachment and image IDs must refuse a preview prepared for the original table. A malformed image leaves its request available for repair.

```sh
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p6-previews
python -B scripts/check_postgres.py cargo test --frozen --manifest-path poc/0/Cargo.toml -p p6-previews --all-features
```

## Compose a preview without saving it

The [independent composition test](tests/composition.rs) uses [Media's optional renderer](../../../pillars/kor-media/README.md#share-a-preview-renderer). The existing screenshot worker above keeps its own 320-pixel rule. WebP and the composed renderer are test dependencies here.

Messaging adds `.max_side(512).require("image/png")` to the caller's request. With a 640-pixel display and a 1280 × 10 source, the attachment decodes to 512 × 4 and a smaller request to 256 × 2. The same renderer supplies a 640 × 5 lossless WebP for export. A menu queries the visible encoder descriptions with LinqR without reading the display. A local WebP offer in a sibling module stays out of the menu.

The test connects the selected PNG encoder and display ceiling to their named installations by ID. Each fresh resolution reads the installed display once. Removing that declaration leaves zero display reads and a default bound of 1024. A conflicting WebP requirement fails before encoding. The menu also runs against an encoder that panics if called.

### Check the size of an export

The same test suite uses [Media's optional watch](../../../pillars/kor-media/README.md#watch-preview-sizes). A WebP prepared in the inbox renders in a separate export scope. The export listener sees the 32 × 16 dimensions and the encoded length. The inbox listener asks for every positive width and sees only its own 128 × 64 PNG. Preparation, a failed encoder and a later render outside the app leave both listeners quiet. The test decodes both outputs.

When one monitor panics, its peer still receives the sizes of two identical PNGs and the source counts one interrupted report. After the monitoring scope ends, rendering the same PNG again reaches neither listener. The screenshot worker still needs only the standalone PNG path. The optional watch is a test dependency here.

### Keep one choice or compose individual steps

For several images, call `p.prepare(attachment(request))?` once. A request prepared under a 320-pixel display retains 320. The test renders one image under a language override and another after dropping the app. Both decoded images match the corresponding thumbnails. Fresh preparation under the outer 640-pixel display gives 512. A [mutable limit](../../../pillars/kor-media/tests/previews.rs) exercises failure at zero and recovery at 320. The earlier decision remains intact.

For a direct export the caller chooses `thumbnail(&source, 256)?`, passes the result to `webp`, then calls `cdn.publish(version, Cursor::new(export)).await?`. The bytes match a composed WebP render. A prepared 512-pixel PNG goes to a separate inbox under the same version. The [file provider](../../../adapters/kor-storage-file/README.md) refuses a duplicate in the CDN. The test reopens it without the app and decodes the original WebP. This path buffers each encoded image. It offers no cross-library transaction.

Media adds one public type, `Prepared`. It holds one encoder and one decision. Reusing a whole binding would still read a changing display on each call. Caching inside the binding would require deciding when that read was safe to skip. Explicit preparation puts that choice with the caller. Storage stays a test dependency here. The standalone pixel tree has only `image` as a direct dependency. Adding `previews` pulls in Core and LinqR without Data or Storage.

### Measure and challenge the choices

```sh
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p6-previews --test composition
cargo test --frozen --release --manifest-path poc/0/Cargo.toml -p p6-previews --test composition repeated_resolution -- --ignored --nocapture
cargo tree --frozen -p kor-media --no-default-features --edges normal,build
cargo tree --frozen -p kor-media --no-default-features --features previews --edges normal,build
cargo tree --frozen -p kor-media --no-default-features --features watch --edges normal,build
cargo tree --frozen --manifest-path poc/0/Cargo.toml -p p6-previews --edges normal
```

One Windows x64 release observation on `35db27b` with these Media changes and updated manifests used Rust 1.100.1, LinqR 0.4.2, image 0.25.10 and PNG 0.18.1. The [earlier probe](../../../docs/plans/contributors.md#4-explain-measure-and-subtract) reported 11.1 ms for 100,000 fresh resolutions. Both runs used two encoders and one counted display.

| Work | Time | Display reads |
|---|---:|---:|
| Create and drop 100,000 unpolled scopes | 32.0 ms | 0 |
| First preparation after binding | 6.8 µs | 1 |
| 100,000 fresh resolutions | 13.6 ms | 100,000 |
| Borrow the prepared decision 100,000 times | 38.2 µs | 0 |
| First prepared PNG, 1280 × 10 to 640 × 5 | 248 µs | 0 |
| 1,000 PNGs, resolve each time | 163.7 ms | 1,000 |
| 1,000 PNGs, reuse the preparation | 126.7 ms | 0 |

The order was fixed and the timings vary. Borrowing measures a reference lookup. Both rendering paths still resize and encode. Each prepared render copies the report into the owned result. One default plan retained 112 inline bytes and 25 bytes of string and vector capacity. The test process alone reached a sampled peak working set of 6,242,304 bytes (Windows `PeakWorkingSet64`, polled every 2 ms). These figures exclude allocator overhead from the plan estimate and give no total allocation count.

In a disposable copy, reading the oldest scope fact first made the attachment choose 512 instead of 320 and the ordinary export choose 640 instead of 320. Clamping an invalid display limit to one pixel broke the expected `ZeroSize` failure. Both tests passed again after restoration.
