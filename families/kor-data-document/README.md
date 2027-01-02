# KoR Data · Document

A whole-document read returns the model itself. `save()` creates or replaces a live document under its key in the current partition. `upsert()` is the same operation. Use `insert()` to require a new key. Applications and contributors choose any additional conditions.

The [placement experiment](../../poc/0/document/tests/partitions.rs) exercises shared and separate collections. A name contribution can change which collection receives a write. A required discriminator can isolate documents within the collection. Native managed counts currently run on the [SQL family](../../poc/0/relational/tests/count.rs).

Inside an application, `collection.ensure().await?` uses the host's scope declarations and assembled policy. Outside an application it uses the model's declarations. Use `ensure_with(&policy)` for an explicit policy. [The MongoDB cases](../../poc/0/document/tests/embedded.rs) check a local invariant, an optional draft and a view that selects just one of its fields.

An owner can [inspect the collection](../../poc/0/document/tests/partitions.rs) without supplying a member's identity. `collection.verify().await?` checks the physical layout and indexes. `collection.verify_with(&policy).await?` also compares the installed writer requirements. Both leave missing collections and missing contracts alone. A partition such as `partition("archive")` selects a different collection. It does not enable retention.

For configured locations use `databases.verify::<Page>().await?` in the app scope. A conditional name needs a specific selection. The [partition fixture](../../poc/0/document/tests/partitions.rs) explicitly supplies two coordinates for one mapping with `databases.at(store).key("tenant", "C").key("branch", "East").verify::<Page>().await?`. Supplying those coordinates for inspection gives no access to the documents.

An article can have a draft. The draft belongs to the article and has no ID of its own.

```rust
#[value]
struct Draft {
    summary: String,
    note: Option<String>,
}

#[entity]
struct Article {
    id: i64,
    title: String,
    draft: Option<Draft>,
}
```

The [embedded record](../../poc/0/document/tests/embedded.rs) survives an unrelated title edit and a fresh application. An absent draft and an explicit null both mean `None`. Rewriting the whole record can normalize a missing field to null. A present draft requires a summary. An empty string in the note remains distinct from null.

## What the family owns

[Layout](src/shape.rs) compares the declared paths with every queryable leaf. An unverifiable nested struct or skipped field stops the binding before it reaches the provider. The family translates the key and declared uniqueness requirements into index specifications. Model fields live directly in the document. Each contributed row discriminator adds its own `__kor_scope_<key>` path to the validator and native predicate. A plain model carries none. The [adapter](../../adapters/kor-data-mongodb/README.md) requires migration of previously wrapped data.

The [design](../../docs/architecture/ownership.md#follow-the-same-choice-all-the-way-down) assigns collection and index naming to framework contributors. The family applies the partition to provisioning, reads and writes. In the prototype, `named_collection`, a collection declaration or a fallback table declaration fixes the name and prevents additional scope fields. The family refuses a split that would weaken a unique claim. The MongoDB prototype currently leaves index names to the engine.

[Managed questions](../../pillars/kor-data/src/provider/managed.rs) supply the same restrictions as a relational read. The [document compiler](src/lib.rs) translates the scoped question for the chosen dialect. A projection returns only the selected values. Unsupported shapes fail before execution.

Delete removes the full key in the active collection and row scope. A missing key returns `Error::Conflict`. This family currently refuses retention and caller transactions. See the [relational contract](../kor-data-relational/README.md#retain-removed-records) for archive and restore.

## Contribute a provider

Implement `Provider` and pass it to `Database::new`. Implement `verify` as a passive check. The owner can ask `make_available` to run the same `ensure` as authorized first use, followed by `verify`. An incompatible collection requires a separate decision. The family submits a complete compiled pipeline for a read and the expected writer requirement for a save. The provider applies native limits, checks the schema, executes insert or replacement and owns its transaction and recovery. The current boundary runs synchronous native operations on a blocking worker. Applications await the same `Record` methods as on other families.

See [the MongoDB adapter](../../adapters/kor-data-mongodb/README.md) and [the outside checks](../../poc/0/document/README.md). This family has no SQL dependency. Its current scope is a single managed collection per operation.
