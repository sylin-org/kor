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
