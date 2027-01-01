# Scoped operations and layered decisions

**Historical results.** [ADR-021](../../architecture/execution.md) revises the per-record assumption in this first implementation. See the [provider execution review](../provider-execution/README.md) for current commit counts, memory and recovery.

[Mandates](../../plans/operations.md) · [KOR-ADR-019](../../architecture/contribution.md) · [KOR-ADR-020](../../architecture/operations.md) · [Data guide](../../../pillars/kor-data/README.md#compose-a-read-and-a-write)

**Keep composition at the verb and reuse at the recipient.** Data can recognize an unchanged physical layout. Media can consume a request and retain the decisions the caller explicitly fixed. Neither needs Core to infer what a closure reads or how long its answer is valid. This is an implementation study over `35db27b`. No change to Core or LinqR was needed.

```rust
use kor_data::{Record, WriteQuery, partition, store};

let staged = Todo::query(|t| t.completed).with(partition("prep_for_cold"));
let confirmed = staged.save().with(store("cold_storage")).await?;
```

The caller supplied one filter and two independent location choices. The model knows none of them. A branch belongs in the filter. Tenancy can require a particular source or contribute a prefix in the enclosing scope. Choosing cold storage never grants permission.

## What another author can build

| Author | Smallest useful decision | Evidence |
|---|---|---|
| Model and caller | Declare the fields, then choose `save` for replacement or `insert` for an unused key. | [One record](../../../poc/0/databases/tests/operation.rs) · [collection, projection and composed queries](../../../poc/0/databases/tests/composed.rs) |
| Solution | Name the stores, choose a default and require any allocations. Each verb inherits the caller and refines its own choices in order. | [Different hosts, same keys and two adapters](../../../poc/0/streaming/tests/streaming.rs) |
| Contributor | Supply a typed fact reader or a constraint. Order only the particles that actually compete. | [Preflight, local visibility and snapshots](../../../poc/0/databases/tests/particles.rs) · [preview constraints](../../../poc/0/previews/tests/composition.rs) |
| Family | Bind the effective layout once, share it with administration and lower the same LinqR selection for incremental reads. | [Relational](../../../families/kor-data-relational/src/execute.rs) · [document](../../../families/kor-data-document/src/lib.rs) |
| Adapter | Open a native cursor, stop on lost demand and supply evidence for distinct locations. | [SQLite](../../../adapters/kor-data-sqlite/src/lib.rs) · [MongoDB](../../../adapters/kor-data-mongodb/src/lib.rs) |
| Independent recipient | Inspect the chosen layout and native keys, publish a prepared preview or coordinate a recoverable job. | [Layout and indexes](layout.md) · [Storage](../../../poc/0/previews/README.md#measure-and-challenge-the-choices) · [removal](removal.md) |

Two fresh agent readers saw the operator request first. Their initial guesses used `save_to(&cold_storage)` and `cold_storage.save_all(completed)`. Both expected the original to remain. Neither predicted the exact spelling. These are design probes, with no human usability sample. The biggest discovery cost is importing `WriteQuery` for filtered queries. A plain `Todo::all()` needs only `Record`. A vector already has an inherent `insert` with unrelated arguments, so `records(items)` makes the producer explicit. A projected title lacks a key. Map it to a complete record before passing the stream to `stream`. A scoped block remains useful when several operations must share a choice.

In a disposable outside crate on Rust 1.100.1, `save_to` produced E0599 and suggested `save`. Calling `save` on the query without the trait produced a misleading headline about a missing key for `find`. The help text suggested importing `kor_data::WriteQuery`, which compiled. Trying to save a projected string produced that key diagnostic even with the import. The [projection example](../../../poc/0/databases/tests/composed.rs) shows the repair. There is still room to improve these diagnostics.

## When an answer becomes reusable

A [description](../../../pillars/kor-data/src/batch.rs) can outlive its construction host. The first poll establishes the enclosing environment. The write captures a destination and returns to the common parent to apply the read's choices. The source pin protects subsequent pulls. Each write reenters the destination and checks the binding again. Changing a default cannot redirect the rest of a copy. No entity stores a route.

* **Inherited.** The current scope supplies facts not replaced locally. The configured instance already owns immutable provider settings. An absent path inherits its parent. An explicit reset clears it.
* **Pending.** A new effective shape needs a binding. Only callers of that key wait for its first bind. A failed attempt leaves the slot empty for retry. A missing required fact, a denied store or an invalid prefix fails locally.
* **Ready.** The instance retains the binding by model and encoded coordinates. The family checks the shape on use. Row values, live grants and explanations still come from this operation. A dedicated store can have a complete answer with no prefix.

This realizes the overlay through effective inputs. There is no automatic login cache. [Five saves](layout.md) made five prefix reads and two name renders on each engine, down from eleven renders. Preparation, verification and subsequent reads added zero renders. The warm inspection allocation count held steady. First inspection cost three more allocations. All 1,000 tested partition names survived session closure and were released on retirement. Unbounded partition cardinality and empty slots after failed binding remain costs. Do not turn arbitrary user input into an unbounded inventory.

[Preflight](../../../poc/0/databases/tests/particles.rs) uses LinqR over `app.of::<ResourcePart>().providers()` and compares the actual assembly edges. Four installed offers included one local declaration. Three reached the consumer. Inspection needed no caller facts and opened no file. Only after supplying facts could the caller ask `resource::<Todo>()` which three particles applied. Two declarations produced the same cached name with different receipts. IDs belong to that host. Avoid logging raw customer values. A graph cannot reveal hidden reads inside a callback. A generic pending-state inspector and vector execution remain unproven.

The [session test](../../../poc/0/streaming/tests/streaming.rs) held Company A and its model fixed. The default login chose MongoDB and `companya#data.schedule.todo`. A nested allocation selected SQLite and `companya_todo`. Adding a partition produced `companya_todo_cold`. A forced write back to the default was denied. Retiring SQLite made the next nested read fail. Leaving the session revealed the earlier MongoDB binding and original value. Native inspection confirmed the two SQLite tables and separate MongoDB document.

## What the operator can count on

[SQLite to MongoDB and back](../../../poc/0/streaming/tests/streaming.rs) copied 74 staged records. Returning completed records encountered an occupied key after 33 confirmed inserts. A fresh save replaced that key and returned all 37 matches. A separate invalid SQLite value stopped a copy after 37 MongoDB confirmations. Both directions were checked through native clients.

[SQLite flow measurements](flow.md) held at three outstanding records and 12,312 logical bytes for 16, 512 and 4,096 records, including a deliberately slow first commit. The implementation uses one reader thread per active blocking scan, a one-slot channel, and one confirmed write at a time. MongoDB requests cursor batches of 32. The SQLite payload bound does not measure MongoDB driver buffers, large individual records or a provider's internal sort. A submitted write may complete after cancellation. A lost reply can mean the next commit happened.

Three counterexamples changed the implementation.

1. LinqR 0.4.2 can hold decoded rows across a cancelled page pull and return them before consulting the cursor again. [ReadRows](../../../pillars/kor-data/src/rows.rs) takes the LinqR plan and exposes a checked single-item stream. The check runs on each poll. The caller owns any buffering after delivery.
2. The same binding can outlive permission to inspect the archive. [A second pull without the grant](../../../poc/0/databases/tests/composed.rs) fails even in the same host.
3. Another adapter ID can wrap the same SQLite file. Both endpoints must declare their physical storage space and a coordinate. Within one space both comparisons must establish separation. A hard link and an unclassified wrapper failed before writing. The check trusts truthful adapters and stable file mappings. It conservatively rejects distinct partitions in the same database and identically named MongoDB databases on separate servers. An explicitly supplied stream has no managed source identity, so its author must ensure separation.

A [foreign attachment](../../../poc/0/assets/tests/copy.rs) stops the managed copy before confirmation. An explicit `copy_for` publishes a new version and the bytes remain readable with the source file offline. Deleting that content-bearing record is unsupported. Generic copy refuses a surrounding transaction. PostgreSQL has no incremental scan here. An independent native SQLite export was faster, but rolled back the entire insert on conflict and bypassed managed checks. Reusing one writer session with separate commits is the next experiment. The measured 512-record run used 513 sessions.

## Ownership, removal and a second pillar

[Restart evidence](isolation.md) covers dedicated SQLite files. Removing the governing assignment denied access to data and a configuration override despite identical physical names. Restoring it recovered the original assets. This needs durable evidence at the asset. A prefix, a process-local collision map or an unrelated contributor set alone provides no such guarantee.

[Incremental removal](removal.md) lives in an independent job with stable files, protected destination copies and nonrepeating generations. The owner names the observed source and attempts removal only after a confirmed insert. Tests cover a new generation, lost replies, retention, cancellation, a conflicting destination and a process restart. A generic chained delete would hide which observation to remove and what happens on ambiguity. Keep the existing atomic move for compatible operations. A restart after a destination commit can require reconciliation.

[Prepared previews](../../../poc/0/previews/README.md#keep-one-choice-or-compose-individual-steps) retain the chosen encoder and effective maximum. The default of 1024 narrowed to 640 for the display, 512 for the attachment and 256 for the caller. A menu inspected encoders without reading the display. Two images reused the decision. Pixels, file publication and storage choice remained independent. A changed display needs fresh preparation. This differs from a Data operation whose authority must remain current.

## Verification

The workspace tests passed with all features and with defaults disabled. The independent consumers ran on stable and targeted Rust 1.89.0 builds. Real PostgreSQL checks covered existing database and transaction behavior. Both native cursor adapters passed the cross-provider tests on both compilers. The portable Core and watch builds passed on WebAssembly. Workspace and affected consumer Clippy, rustdoc, formatting, local links and the subtraction probe passed. The probes in the linked studies include additional opt-in tests.

## Cost and reproducibility

* [Single saves](../../../pillars/kor-data/src/operation.rs) retain the existing future contract and add one boxed running future on first poll. The choices vector allocates only for explicit choices. A composed write owns its query or independent producer, two scopes and a count. It adds no transfer columns or durable journal.
* Data's `store` feature adds `async-channel` and `futures-lite`. SQLite uses `same-file`. The two-provider test has its own package to preserve the SQL-free document test. Plain pixels still build independently. The preview feature alone requires no Data. The [layout study](layout.md) describes the provider catalog signature change.
* Disposable regressions broke partition chaining, local precedence, bounded demand, acknowledgement order, producer loss and deletion checks. The linked studies give their failure signals. Removing the partition accumulator lost the outer path segment. A second build that counted a failed destination insert reported 34 confirmations instead of 33.
* The probes above used Windows, Rust 1.100.1, LinqR 0.4.2, SQLite 3.55.0 and MongoDB 9.0.9. The flow table records the initial cursor implementation. Repeating all ten flow tests with per-delivery checks retained the same peak record and payload counts. Timing samples are local observations.

```sh
cargo test --locked --workspace --all-features
cargo test --locked --workspace --no-default-features
cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-databases -p p4-assets -p p6-previews
python -B scripts/check_mongodb.py cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-document -p p1-streaming
python -B scripts/check_postgres.py cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-databases --features postgres
python -B scripts/check_subtraction.py
```

See the [engineering checks](../../../CONTRIBUTING.md#rust-checks) for target isolation and provider prerequisites. The remaining design questions are bounded retention for high-cardinality layouts, writer session reuse and a discoverability study with independent human authors. None currently calls for a general Core cache or a transfer service.
