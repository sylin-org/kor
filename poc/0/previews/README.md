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

The test connects the selected PNG encoder and display ceiling to their named installations by ID. It changes the display inside one scope and changes only the language in another. Each resolution reads the installed display once. Removing that declaration leaves zero display reads. The default bound is then 1024. Neither the request nor any display information is persisted.

```sh
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p6-previews --test composition
cargo test --frozen --release --manifest-path poc/0/Cargo.toml -p p6-previews --test composition repeated_resolution -- --ignored --nocapture
cargo tree --frozen -p kor-media --no-default-features --features previews --edges normal,build
```

One local release run took 11.1 ms for 100,000 default resolutions over two encoders, including 100,000 counted display reads. The timed loop excludes binding, resizing and encoding. Media retains the checked declarations for the host and recomputes the decision for each call.
