# KoR Data · Document

An ordinary collection stores the model and its revision. With [contributed scope keys](../../poc/0/document/tests/partitions.rs), a customer can share a collection or have a separate one. A branch key can still distinguish documents within either collection. Native managed counts currently run on the [SQL family](../../poc/0/relational/tests/count.rs).

Inside an application, `collection.ensure().await?` uses the host's scope declarations and assembled policy. Outside an application it uses the model's declarations. Use `ensure_with(&policy)` for an explicit policy. [The MongoDB cases](../../poc/0/document/tests/embedded.rs) check a local invariant, an optional draft and a view that selects just one of its fields.

An owner can [inspect the collection](../../poc/0/document/tests/partitions.rs) without supplying a member's identity. `collection.verify().await?` checks the physical layout and indexes. `collection.verify_with(&policy).await?` also compares the installed writer requirements. Both leave missing collections and missing contracts alone. A partition such as `partition("archive")` selects a different collection. It does not enable retention.

For configured locations use `databases.verify::<Page>().await?` in the app scope. A conditional name needs a specific selection. For example, `databases.at(store).key("tenant", "C").key("branch", "East").verify::<Page>().await?` checks one such mapping. Supplying those coordinates for inspection gives no access to the documents.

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

[Layout](src/shape.rs) compares the declared paths with every queryable leaf. An unverifiable nested struct or skipped field stops the binding before it reaches the provider. The family derives the key and unique indexes. It uses `left` for the revision and any required scope fields and `right` for the author's object. This is a private Prelude layout on a managed collection.

The configured provider resolves partition names and residual fields during provisioning, reads and writes. An explicit `named_collection`, a document collection declaration or a fallback relational table declaration fixes the name and refuses added scope fields. The family refuses a split that would weaken a unique claim, and cannot yet verify exclusive database ownership. Use `with_legacy_tenants()` only for the earlier numeric tenant layout.

[Managed questions](../../pillars/kor-data/src/provider/managed.rs) supply the same restrictions as a relational read. The [document compiler](src/lib.rs) translates the scoped question for the chosen dialect. A tracked answer includes the revision. A projection returns only the selected values. Unsupported shapes fail before execution.

Managed reads and writes reject retention before opening a session. This family has no archive mapping yet. See the [relational contract](../kor-data-relational/README.md#retain-removed-records).

## Contribute a provider

Implement `Provider` and pass it to `Database::new`. Implement `verify` as a passive check. The owner can ask `make_available` to run the same `ensure` as authorized first use, followed by `verify`. An incompatible collection requires a separate decision. The family submits a complete compiled pipeline for a read and the expected writer requirement for a save. A provider handles its native values, schema checks, conditional update and commit. The current boundary runs synchronous native operations on a blocking worker. Applications await the same `Record` methods as on other families.

See [the MongoDB adapter](../../adapters/kor-data-mongodb/README.md) and [the outside checks](../../poc/0/document/README.md). This family has no SQL dependency. Its current scope is a single managed collection per operation.
