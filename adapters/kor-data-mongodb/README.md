# KoR Data · MongoDB

Use `mongodb(uri, name)` to select a database. Use `from_client(client, name)` when the host already owns a configured client. A client opens on first use and the host's collections share its pool. The official driver's synchronous API runs on blocking workers. The application still awaits each operation.

```rust
let db = mongodb(uri, "tasks");
let todos = db.collection::<Todo>()?;
todos.ensure().await?;
let app = App::builder().store(todos).build()?;
```

## Start with a dedicated database

Use a replica set with transaction support. [Provisioning](src/catalog.rs) creates a collection with strict document validation and scoped unique indexes. An existing managed collection must match. A foreign collection is refused. MongoDB provisions collections and indexes separately. Inspect any incomplete provisioning before starting again.

Keep the schema stable while applications run. The adapter checks the native catalog before each operation. Each [write](src/write.rs) compares its required contract in `__kor_writers` within the same transaction as the change. The contract includes compiled local rules with their arguments. Keep that collection private. This version has no automatic migrations or rule upgrades.

An owner can inspect [the layout and installed rules](../../poc/0/document/tests/catalog.rs) without creating or repairing anything. MongoDB reports the validator, indexes and writer document through separate reads. Verification cannot reserve that state for later work. KoR refuses a managed rule change here because the adapter has no barrier to exclude older writers.

MongoDB supplies the physical `_id`. The domain key remains under `right`. An edit matches that key, any required scope fields and the full stored revision. An explicit replacement advances the revision. Unknown commit results need reconciliation before retry.

A fresh collection has no tenant field. To open a numeric tenant collection from an earlier Prelude build, use `mongodb(uri, name).with_legacy_tenants()`. The [partition checks](../../poc/0/document/tests/partitions.rs) inspect actual documents, validators and indexes and confirm that an ordinary host refuses the older layout.

[The BSON codec](src/codec.rs) accepts booleans, text, UUIDs, bytes and integers in the signed 64-bit range. The adapter sends the compiled aggregation stages to the server. The [command observation](../../poc/0/document/tests/native.rs) checks the actual projection and reply.

See the [test commands](../../poc/0/document/README.md). The single-node fixture establishes native behavior on a replica set. It cannot establish availability during failover.
