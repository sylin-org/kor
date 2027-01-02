# PoC 0 / P1c · The same authors on MongoDB

The [application cases](../records/src/lib.rs) target [SQLite and PostgreSQL](../relational/README.md) and [MongoDB](tests/records.rs). The fixtures select the store, prepare the schema and supply an executor. The cases use the resulting applications.

The [record contract](../../../docs/plans/delivery.md#m0-contracts) chooses a destination when the operation runs. A complete read returns an ordinary entity. Saving it in another partition writes there. Use `insert` to require an unused key and recover the proposal if the key is occupied.

## Run the checks

From the repository root with Docker running, pull the image once. The [helper](../../../scripts/check_mongodb.py) starts an authenticated single-node replica set on a random loopback port. Only the test command receives the connection string. The container and private network expire after the command.

```sh
docker pull mongo:9.0
python -B scripts/check_mongodb.py cargo +1.89.0 test --locked --manifest-path poc/0/Cargo.toml -p p1-document
python -B scripts/check_mongodb.py cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-document
```

## What the tests cover

- [Discovery](tests/discovery.rs) uses a direct MongoDB dependency and connection settings to save, edit and read a memo.
- [Resource selection](tests/resources.rs) supplies `source` and `prefix` from one scoped allocation. In `partition("cold_storage")`, a shared database uses `a1#data.schedule.todo#cold_storage`. A dedicated database and a host without the integration both use `data.schedule.todo#cold_storage` in different databases. The test checks preparation, verification, repeated reads, stored BSON and unique indexes. Missing facts, conflicting choices and a retired destination must fail even when the default contains a matching key.
- [Partitions](tests/partitions.rs) reuse one ID in nested collections, inspect native documents and indexes, and exercise shared and separate collections in one host. A branch key remains active in both.
- [Owner inspection](tests/partitions.rs) checks fresh, scoped and archive collections without a member's identity. Missing storage stays absent. The layout can still pass after a writer contract disappears, while checks that require the contract fail.
- [Records](tests/records.rs) cover independent hosts, permitted lookups and competing claims for one unique address. A save can replace a live value. An insert must refuse an occupied key. Deleting a translation leaves other languages, articles and accounts intact.
- [Native commands](tests/native.rs) check the actual filter, sort, limit, projected fields and returned data. A denied projection sends no aggregation command.
- [Embedded values](tests/embedded.rs) check BSON before and after an edit, missing and null values, required children and a refused partial mapping and an upsert rejected by the model. The test inspects the server replies for a query and a [comparison](../../../pillars/kor-data/README.md#compare-an-edit). Both return the permitted title and optional summary. The private note stays in MongoDB.
- [Catalog drift](tests/catalog.rs) changes a rule argument, removes a required index and disables validation. Each change must stop the incompatible operation.

The [document family](../../../families/kor-data-document/README.md) and [MongoDB adapter](../../../adapters/kor-data-mongodb/README.md) have separate responsibilities. Relational limits, pending work and offline handoff remain separate capabilities.
