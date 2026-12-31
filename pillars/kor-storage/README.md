# Keep an immutable version

```rust
let library = kor_storage_file::open(directory).await?;
let saved = library.publish(original, image).await?;
let copied = library.copy(original, backup).await?;
assert_eq!(saved, copied);
let bytes = library.read(backup).await?;
```

Supply a fresh `Version(u128)` for each destination. A collision leaves the winner intact. A successful copy preserves the bytes and their length. `copy_to` can stream between two libraries without collecting the whole object. `copy_locally` requires the same binding, including clones. It refuses a separately opened library before reading the source. It says nothing about the provider's network use.

An [object provider](src/lib.rs) gives its namespace a stable identity, opens a version and publishes a complete object under an unused name. Storage runs blocking I/O on a worker. A provider can implement `native_copy`. Returning `Ok(None)` leaves the destination untouched and lets Storage stream the bytes. An error ends the attempt.

The [file adapter](../../adapters/kor-storage-file/README.md) and [independent caller](../../poc/0/storage/README.md) use these same operations. Neither needs an app, a database or an image codec.
