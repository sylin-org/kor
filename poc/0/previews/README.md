# P6 · Preview a committed screenshot

The [contributor](src/lib.rs) uses the support application's [attachment rule](../attachments/README.md) to request and prepare previews. Each publication is an ordinary tracked save.

```rust
# async fn run(id: i64) -> Result<(), kor_data::Error> {
use p6_previews::prepare;

if let Some(prepared) = prepare(id).await? {
    prepared.publish().await?;
}
# Ok(())
# }
```

The host registers `work()` on the attachment table. A screenshot that still matches after an edit keeps one request at its latest revision. Publishing a preview or revoking permission removes the request in the same commit as the edit.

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

Read `queue.pending().await?` from a trusted worker. Run the first snippet with the request's key inside the corresponding tenant's application scope. The queue spans tenants. Reading it leaves the request available to other workers.

`prepare` checks the rule against the current row before opening its bytes. It decodes the PNG and renders a thumbnail outside the write transaction. The prepared result keeps the original observation private. Publishing consumes it. Any intervening edit, including a change to `allowed`, causes a revision conflict. Read the current queue again after a conflict. This example stores the permission decision with the attachment. It cannot detect a change made only in another system.

The [process test](tests/publication.rs) exits during creation, replacement and publication after the database has changed the request. It also exits after rendering, revokes permission, replaces the screenshot, races two processes and checks the winning pixels after restart. A malformed image leaves its request available for repair.

```sh
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p6-previews
python -B scripts/check_postgres.py cargo test --frozen --manifest-path poc/0/Cargo.toml -p p6-previews --all-features
```
