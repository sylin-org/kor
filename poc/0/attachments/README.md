# P6 · Attach a file

The support application stores each [attachment](src/lib.rs) with its original bytes. `Attachment::awaiting_preview()` describes which screenshots need a preview. The application can query the same rule with or without a [preview contributor](../previews/README.md).

```rust
# async fn update(id: i64, bytes: Vec<u8>) -> Result<(), kor_data::Error> {
use kor_data::Record;
use p6_attachments::Attachment;

let mut file = Attachment::get(id).require().await?;
file.replace(bytes);
file.save().await?;
# Ok(())
# }
```

Use `replace` to attach a new image to the same file. The attachment keeps its key and refers to a new immutable object. This example stores bytes directly. A [Media catalog](../../../pillars/kor-media/README.md#save-the-picture-or-the-work-that-owns-it) can give an image its own identity when independent publication matters. The method also clears the preview and resets `ready`. An empty preview occupies an empty blob. Set `screenshot` to false for ordinary files. The `allowed` flag records whether this screenshot may be previewed.

The [standalone consumer](tests/standalone.rs) saves and replaces content on SQLite without Media or a worker. It checks that only permitted screenshots match and that this host creates no queue. Removing a required operation from an existing managed table is a separate change to its writer contract.

```sh
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p6-attachments
```
