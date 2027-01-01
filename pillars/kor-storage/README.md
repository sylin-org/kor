# Keep immutable bytes

A Storage ID identifies one object in a library. Replacing content means publishing a new object under a fresh ID and changing the owner’s reference. The owner decides when the earlier bytes may be removed. [Media](../kor-media/README.md#save-the-picture-or-the-work-that-owns-it) gives independently saved artwork its own ID.

```rust
let library = kor_storage_file::open(directory).await?;
let saved = library.publish(original, image).await?;
let copied = library.copy(original, backup).await?;
assert_eq!(saved, copied);
let bytes = library.read(backup).await?;
```

Prelude currently spells the object ID `Version(u128)`. It carries no ordering or edit history. Supply a fresh ID for each destination. A collision leaves the winner intact. A successful copy preserves the bytes and their length. `copy_to` can stream between two libraries without collecting the whole object. `copy_locally` requires the same binding, including clones. It refuses a separately opened library before reading the source. It says nothing about the provider's network use.

An [object provider](src/lib.rs) gives its namespace a stable identity, opens an object by ID and publishes a complete object under an unused name. Storage runs blocking I/O on a worker. A provider can implement `native_copy`. Returning `Ok(None)` leaves the destination untouched and lets Storage stream the bytes. An error ends the attempt.

The [file adapter](../../adapters/kor-storage-file/README.md) and [independent caller](../../poc/0/storage/README.md) use these same operations. Neither needs an app, a database or an image codec.

## Reclaim only what you own

A caller cannot infer which objects are in use by listing a shared library. A provider can offer `Partitions` when it can isolate one owner's objects and exclude maintenance across processes. A private binding stays in use through its last worker and reader. Hold that binding through the commit that makes a new reference visible.

The owner acquires an exclusive maintenance guard before collecting the live object IDs. It can then remove unreferenced objects in that partition. An in-use partition returns `WouldBlock`. Ordinary libraries continue to support immutable publication and copying without taking on this obligation. [Managing references](../../families/kor-data-relational/README.md#reclaim-abandoned-content) belongs to the contributor that can see every owner.
