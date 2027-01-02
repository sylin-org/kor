# KoR Relational in Prelude

The same [application](../../poc/0/relational/README.md) can use a [SQLite file](../../adapters/kor-data-sqlite/README.md) or [PostgreSQL server](../../adapters/kor-data-postgres/README.md). Both return plain Rust values. A save creates or replaces the row with the supplied key in the current partition. An insert requires an unused key.

In the [design](../../docs/architecture/ownership.md#follow-the-same-choice-all-the-way-down), applications and contributors choose the rules. The framework resolves table and index names from contributions. The family translates the requested operations to SQL. Each adapter owns execution on its engine, native transactions and engine limits.

**Prelude scope.** SQLite and PostgreSQL run the same [record and transaction cases](../../poc/0/relational/README.md). The family shares transaction SQL and still derives companion names from the resolved table.

## Choose a table

`db.table::<Order>()?` starts with the model’s mapping. `db.named_table::<Order>("purchases")?` fixes the table name. The current binding refuses a conflicting name contribution. Construction checks every declared path before flattening required `#[value]` fields. [A book with nested details](../../poc/0/relational/tests/records.rs) can be saved, edited and filtered without Media. Skipped fields and nullable nested leaves are refused. Flattening those shapes could turn an absent value into a fabricated one.

- `table.verify().await?` checks the physical layout. It accepts a matching table managed outside KoR.
- `table.verify_with(&policy).await?` also checks the installed writer requirements in the same read snapshot. A missing table, a [different required rule](../../poc/0/relational/tests/approval.rs) or a [different library behind the same name](../../poc/0/marketing/tests/approval.rs) fails the check. Neither verification method creates tables or adopts a legacy table. SQLite opens the file read-only for these checks. An absent file returns `Unavailable`. A missing table in an existing database returns `Schema`.
- `table.ensure().await?` creates or verifies a table with [the host’s combined rules](../../poc/0/relational/tests/tickets.rs) in the app scope. Outside a host it uses the model’s own requirements. Use `table.ensure_with(&policy).await?` for an explicit contract.
- Reopening an existing managed table checks the mapping and the stored writer requirements. To change a requirement use `table.change_rules(&old, &new).await?`. Audit existing rows separately.

The [writer contract](src/contract.rs) stores the schema fingerprint, compiled passing predicate and exact typed parameters in `__kor_writers`. A rule literal is data in this table. Treat it accordingly. An older managed writer must still match the installed requirement inside its write transaction. Even equivalent recompilations can require an explicit change. An application with direct SQL access owns its own writes.

Only a table with [durable work](src/reaction.rs) needs `__kor_revision`. On that table, deleting a key advances a high-water mark so that work for a later record with the same key stays distinguishable. A plain table keeps its writer contract and skips the sequence, counter updates and exclusive counter lock.

## Delete and reuse a key

[Deleting a value](../../pillars/kor-data/README.md#delete-the-record-i-read) addresses the full key in the active partition. A missing key yields a conflict. Retention preserves the stored row, including any changes since the caller read it. Explicit archive and restore compare the supplied fields and can return `Error::UnsavedChanges`.

[Durable reactions](../../poc/0/relational/tests/lifetimes.rs) distinguish work created before and after key reuse. A job that must act on a specific generation [checks its own condition](../../poc/0/databases/tests/removal.rs) inside a transaction. [Offline handoff](../../poc/0/relational/tests/lifetime_handoff.rs) preserves sequencing where durable work requires it.

## Commit changes together

[Saves inside a transaction](../../pillars/kor-data/README.md#save-edits-together) reuse the [same SQL preparation](src/write.rs) and per-table contract checks as an individual save. Each table comes from a clone of the same `Database`. Its connection factory owns the transaction. Two separate factories cannot share work, even when their connection strings or adapter types match. The [outside test](../../poc/0/partitions/tests/together.rs) observes a real rollback after one update has succeeded.

The family captures each affected parent before changing a row. It checks the [combined result](../../poc/0/partitions/tests/staffing.rs) after the last write and before commit. Edits to the same parent through a common binding share one check. A [new parent and child](../../poc/0/partitions/tests/drafts.rs) can arrive in either order. SQL constraints such as unique keys can still reject an individual statement.

## Use one session for the operation

[An application transaction](../../pillars/kor-data/README.md#save-edits-together) enlists the selected database on first use. [The worker](src/transaction.rs) opens a single native transaction. Managed reads, writes and first-use preparation share it. The family restores a failed operation to its savepoint before returning a recoverable error. It discards any new parent checks introduced by that failed operation. For example, when [a delete fails during a move](../../poc/0/databases/tests/transaction.rs), the destination copy disappears. The caller can catch the error and save an unrelated change. A failed recovery prevents commit.

[SQLite and PostgreSQL](../../poc/0/relational/tests/transaction.rs) exercise handled and propagated errors, deliberate rollback and lost replies. [Engine rollback and cancelled saves](../../poc/0/relational/tests/transaction_limits.rs) cover an unfinished or aborted operation. Raw database calls, external content and entry or exit reactions cannot join this transaction. The prototype admits inline content and `while_matching` reactions.

[Partition moves](../../poc/0/databases/tests/transaction.rs) prepare one destination insert and one source removal. They share a savepoint so a failed removal undoes the insert even when the caller handles that failure and commits unrelated work.

## Scope a table

Use `app.scope(table.ensure_managed()).await??` after the host builds to check the assembled Data mapping and policy. This checks the schema without requiring membership in a specific branch. [Two related tables](../../poc/0/partitions/tests/staffing.rs) use `app.scope(parent.ensure_related(&children)).await??`. They share a bound rule. Their discriminators must match unless the contributor [declares a shared parent](../../pillars/kor-data/README.md#refer-to-a-shared-catalogue). That choice requires an unscoped parent on the same transaction owner. The prototype excludes separate child containers from this combination.

The [mapping](src/mapping.rs) adds a private binary column for each remaining coordinate. The primary key starts with those coordinates, followed by the business key. An ordinary table has only the business key as its primary key. The old numeric tenant prefix is no longer supported. Existing tables with that prefix need an explicit migration.

The family binds exact bytes at the source of each [SQL read](src/execute.rs), before any user stage. A scoped input also constrains writes and both sides of an owner check. Removing a required declaration changes the expected layout. Both a read and a write fail on that mismatch, even if the host skipped provisioning.

[Verification and rule changes](../../poc/0/partitions/tests/archive_bindings.rs) use the active partition, declared fields and retention. An owner can [address a configured location](../../pillars/kor-data/README.md#make-storage-available) without a member session. A conditional placement needs all its coordinates. In a shared table, changing the contract affects every row. [Relationship audits](../../poc/0/partitions/tests/audit_scope.rs) group live records by every shared coordinate and parent key. Adoption repeats that check inside the transaction.

[Offline handoff](../../poc/0/partitions/tests/managed_handoff.rs) requires every managed table, including explicit partitions. It copies scoped keys, row values, archive flags and supported pending work. A missing binding stops the transfer before retirement. Handoff refuses owned blobs. Provisioning refuses unsupported scoped content and scoped outbox layouts. An [attachment consumer](../../poc/0/library/README.md) can already apply its own scoped name index independently.

## Retain removed records

A managed table with retention has a private `__kor_archived` flag. Archiving keeps the key and unique values reserved. The [read compiler](src/read.rs) adds the requested membership to mandatory LinqR conditions. A caller can also request archived rows through the installed contributor.

[Archive and restore](src/write.rs) currently compare the supplied fields and required membership in the modifying statement. An insert conflicts with an occupied key. A save cannot replace an archived row. The [staffing rule](src/limit.rs) counts every live assignment in the partition, including assignments outside the caller’s view.

The two ends of a relationship can opt in separately. A change to either end marks both writer contracts. A process managing only tickets learns from its own contract whether a referenced agent must be live. An older writer expecting the previous bytes refuses. Unrelated tables and relationships without retention keep their original layout and contract.

Use `ensure_managed` or `ensure_related` on fresh tables. Neither migrates existing rows. Tables with content or durable work refuse retention until those operations can account for it. [Archive cases](../../poc/0/partitions/tests/archive.rs) · [Related writers](../../poc/0/partitions/tests/archive_capacity.rs)

## Choose a database

The [host](../../poc/0/databases/tests/containers.rs) chooses a configured database through ordinary settings. The relational family receives a binding and the declared layout. A separate database can use ordinary names. A declared row filter still applies there. The [registry](../../poc/0/registry/README.md) owns assignments. Operators control native access.

## Keep one value unique

A `#[unique]` declaration asks the database to enforce uniqueness across the mapping. Name a scope key to narrow that requirement. In the [business key experiment](../../poc/0/partitions/tests/unique.rs), `#[unique("tenant")]` makes an email unique across branches of one account. The contributor supplies the key. The family refuses a missing key or a split across dynamic tables that could weaken the declaration. It accepts required fields, uses exact case-sensitive text comparison and checks each declaration independently.

The [customer check](../../poc/0/relational/tests/unique.rs) runs the same race against both engines. `verify` compares each non-primary unique index with the expected columns. A missing or incompatible constraint requires an explicit schema change. The stored writer contract also records each unique field.

## Read a set of keys

Data asks one LinqR question over the distinct keys and restores positions after the read. The family uses one data statement for up to 128 distinct keys by default. This is a Prelude sizing choice. `db.keys_per_query(limit)` accepts a nonzero limit. A limit of one forces individual statements. Unsupported expressions or parameter counts still return an error.

All parts of a split request run on one worker and one connection, inside a SQLite read transaction or a PostgreSQL read-only repeatable-read transaction. The [snapshot test](../../poc/0/relational/tests/snapshot.rs) uses `wrap_sessions` to put a concurrent write between reads and count data statements while delegating every operation to the real session.

## Protect the last slot

```rust,ignore
let roster = db.tables(staffing()?)?;
roster.ensure().await?;
let (agents, tickets) = roster.into_tables();
let app = App::builder().store(agents).store(tickets).build()?;
```

The [host](../../poc/0/relational/tests/capacity_process.rs) selects one real database for both tables. Use `agents.related(tickets, staffing()?)?` for custom table names from the same database. The current binding supports one enforced reference per table pair and one pair per table. The reference can carry a count limit. A [shared catalogue](../../poc/0/partitions/tests/catalogue.rs) needs only a live target. Either writer can then run in a separate process.

[One grouped query](src/limit.rs) counts the selected rows and checks references even on inactive rows. The family collects affected parents and checks them against the final state before commit. A reader's permit cannot hide a competing assignment from that count.

For existing, independently managed tables, `roster.audit().await?` counts missing owners and owners over capacity across the partitions in the selected tables. `roster.adopt().await?` checks both old writer contracts, replaces them and repeats the audit in one transaction. A refusal rolls back both changes. Use `ensure_with` or `adopt_with` to preserve local rules on each model. [Earlier writers](../../poc/0/relational/tests/parent_adoption.rs) lose write access even on a connection opened before adoption. Sharing a parent changes both writer contracts. An earlier writer could otherwise validate the wrong set of rows. Direct SQL outside KoR needs its own coordination.

## Commit work with the record

On a [configured database](../../pillars/kor-data/README.md#request-work-when-a-record-changes), contribute a `Reaction<T>` with `Module::with`. Data assembles the visible declarations at build and the family compiles them into each selected SQL binding. The owner can inspect work with `db.at(HOME).pending::<Todo>().await?` in the app scope. [The SQLite host](../../poc/0/databases/tests/reactions.rs) checks preparation, reopening, rollback and removal of a required declaration.

A prebuilt `Table<T>` keeps its own declarations. Module reactions do not change it. Attach each reaction before provisioning the table and retain its reader if the host needs to inspect work.

```rust,ignore
let todos = db.table::<Todo>()?
    .with(on_enter("reminder", Todo::pending()))?
    .with(on_exit("completed", Todo::pending()))?;
todos.ensure().await?;
let work = todos.outbox()?;
let app = App::builder().store(todos).build()?;
```

Ordinary saves now record required work in the same transaction, even with zero listeners. [The family](src/reaction.rs) compares membership before and after the write. A create begins outside every condition. An upsert checks for an existing row. The predicates share a scoped statement for each image. If enqueueing fails the record stays unchanged.

Both hosts use [the same reader](src/outbox.rs). For the prebuilt table above, call `work.pending().await?`. Each request carries the recipient name, business key and revision within the binding. Keep this administrative reader at the host. It never claims, executes or acknowledges a request. A table without reactions creates no work table and issues no membership reads. The family refuses outbox layouts with additional row keys, partition names or retention.

This version installs reactions on a fresh table. Changing the required names, transitions or bound arguments calls for an explicit migration. Registration order is immaterial. The family reserves the `__kor_work_` prefix. The combined name must fit 63 bytes. Preserve the existing requests when moving a table.

Use `while_matching("preview", Attachment::awaiting_preview())` when a current match calls for one pending request. A change that leaves the condition retires the request. The [tests](../../poc/0/relational/tests/ongoing.rs) combine the three modes and repeat an edit after a transfer. The [worker](../../poc/0/previews/README.md) chooses which conditions to check before publishing its result.

## Observe a committed answer

Enable `watch` in the relational family and in the caller's Data build. The first listener starts one thread for that watch. It samples once a second unless the host chooses a different pause with `db.observe_every(interval)?`. Branches share the same reads. Every sample runs the original permitted query through the store. A change from another process needs no notification from the writing host.

The timer skips ticks while a read is in progress. An admitted read can finish after the last listener leaves. No further samples start. A failed read ends that observation. Reattach for a fresh baseline. This version waits synchronously for the first read and can miss intermediate commits between samples. See the [live queue](../../poc/0/live/README.md).

## Move an offline store

```rust,ignore
source.handoff_to(&destination)
    .include(source.table::<Customer>()?)?
    .include_related(roster)?
    .transfer().await?;
```

List every managed table in this dedicated store. Supply the same declarations you use at startup. `include_with` and `include_related_with` take the local policies too. The family recompiles the mapping and rules for the destination. It copies stored values and pending work directly. No save, job or live announcement runs during the copy.

Use a fresh isolated destination. Pause external writers, workers and schema changes. KoR checks that the managed inventory is complete and the source is readable before it reserves a destination. It retires every managed writer together, waits for admitted writes and takes a new snapshot. In one transaction the destination imports the rows, compares every value and repeats the relationship audits before admitting writes. The source remains readable. Route applications to the destination after success.

If an insert or comparison fails, both stores refuse managed writes. Rerun the same transfer with the same stores. Their persisted transfer identifiers must agree. If the process stops between reservation and retirement, the still-active source needs a fresh destination. After a lost commit reply check which store accepts the exact writer requirements before proceeding. Preserve the reserved destination until recovery is complete.

[The handoff](src/handoff/mod.rs) holds the committed catalog in memory. It assumes stable schemas, a single operator and exclusive control of the isolated destination. It does not move external tables, coordinate arbitrary SQL or implement an online switch. See [the recovery checks](../../poc/0/relational/tests/interrupt.rs).

## Supply a session

Implement `Session` for one native connection and pass its opener and dialect to `Database::new`. The family currently shares [mapping](src/mapping.rs), [question translation](src/read.rs), [read execution](src/execute.rs), [write preparation](src/write.rs) and SQL transaction sequencing. LinqR and `linqr-store` supply the compiler. Adapters bind driver values, execute native commands and handle engine-specific failure and recovery.

A worker opens a fresh session on demand. One operation owns the session through commit or rollback. A lost reply after submission can leave the outcome unknown. Reconcile it before retrying. The current implementations have no connection pool or automatic replay.

A managed read applies the selected partition and any required filters before the caller's window. A complete read yields the model itself. Scalar and [named projections](../../poc/0/relational/tests/tickets.rs) request only the selected columns. Catalog inspection is additional work. Keep the schema stable during reads. The catalog check and data query use separate statements. The current family accepts text, binary values, UUIDs, booleans, integers in the supported signed range and [unit enum symbols](../../poc/0/relational/tests/symbols.rs). A symbol is stored as its LinqR label. Changing the order changes the writer contract. Reading an unrecognized label fails even for a nullable field. Unsupported shapes fail without an in-memory fallback.

See [the shared checks](../../poc/0/relational/README.md#run-the-checks) and [remaining PoC work](../../docs/plans/prototype.md#p1b--swap-sqlite-and-postgresql).

## Keep a binary field

With the `blob` feature, a [`Blob`](../../pillars/kor-data/src/blob.rs) stays in the database. The `storage` feature adds one choice at the host.

```rust,ignore
let documents = db.table::<Document>()?;
let documents = documents.external(|d| d.content, library)?;
```

Skip the second line for inline content. Both [hosts](../../poc/0/placement/README.md) use the same document and `save`. The row refers to immutable bytes by ID. A companion table holds their byte count, checksum, placement and either native binary data or a library reference. Inline bytes commit with the row. For an external library the file is published before the record transaction starts. A refused write can leave unreferenced content for cleanup.

A complete read binds a reader to that object. A title projection needs no reader. To replace content, publish new bytes under a fresh ID and change the reference. To copy it to another binding, open the source and supply a fresh value. Queries cannot sort or index the private object ID. The [handoff](src/handoff/mod.rs) currently refuses tables with owned content.

## Reclaim abandoned content

`documents.reclaim().await?` checks the whole table. Run this on the administrative table binding. A library must supply [private partitions](../../pillars/kor-storage/README.md#reclaim-only-what-you-own). Each writer registration has a persistent random namespace. Store the database and the matching library together. An independently writable database clone must have an independent library before it performs maintenance. The clone would otherwise have the same authority to retire files.

A save holds shared access through database commit. The collector first requests exclusive access. If a reader or writer still holds the partition, it returns `Busy`. It retires an object only after its last owner disappears. A handle can fail with `Unavailable` after collection. Keep an owning record for each object you need. A pending work request alone preserves no historical image.

The database commits the resulting inventory before Storage removes any file. If commit is uncertain, start a fresh collection. A crash during removal can leave extra files. A retry collects the remainder. The file provider counts abandoned staging files as well as removed objects.

## Move a field

```rust,ignore
let before = db.table::<Document>()?;
let after = db.table::<Document>()?.external(|d| d.content, library.clone())?;
let moved = before.relocate_to(&after).await?;
```

Construct both bindings from one database. Keep the same name and reactions. The prototype moves one field across one independent table. It preserves live object IDs in both directions and checks the inventory again before switching. A change to the owning rows can invalidate the copy. After the switch, writers expecting the previous layout fail their contract check.

To switch back, call `after.relocate_to(&before)`. After confirming which layout is active, `before.reclaim_from(&library)` cleans that table's private files in the unused library. The same call handles a failed move to the library while the inline layout remains active. Keep the policy when invoking the variants that accept one.

A Storage ID identifies immutable bytes. The database keeps a checksum as independent evidence. Opening content or moving it checks the bytes against the saved checksum. A same-length replacement cannot pass this check. Metadata reads skip the payload. A failed check cannot restore lost bytes. Restore the original content before retrying. This prototype requires the matching catalog layout. It does not migrate earlier Prelude tables.

The [prototype](src/content/relocate.rs) holds an inventory and inline payloads in memory. Use bounded data sets for this experiment. It rejects related tables, non-partitioned destinations and a concurrent change of reactions. It assumes KoR owns all writes and the library preserves immutable content. See the [restart cases](../../poc/0/placement/README.md#interrupt-the-save-or-move).

## Offer several destinations

Give the same field a choice of libraries with the `storage` feature. A gallery is a name for artwork. Each host supplies its own physical bindings.

```rust
let local = Gallery::named("local");
let proofs = Gallery::named("proofs");
let catalog = db.table::<Artwork>()?.libraries(
    |a| a.image.bytes,
    [(local, local_files), (proofs, proof_files)],
)?;
catalog.ensure().await?;
let app = App::builder().context(local).store(catalog).build()?;
```

A sole binding needs no default. When several are available, the [author](../../pillars/kor-media/README.md#choose-a-gallery) can choose directly, use a surrounding gallery, accept a contributor's preference or rely on the host default. Without a choice the save returns `AmbiguousDestination`. Each name and each physical identity must be unique for that field. The writer contract checks the mapping independently of declaration order and of the host default.

A request for an unknown name returns `MissingDestination`, including on an ordinary record save when all fields have fixed placement. On a whole record the choice applies to fields that offer named destinations. An [invoice](../../poc/0/assets/tests/destinations.rs) can keep a receipt inline and place its scan in the billing library.

A field-specific copy checks the chosen name against that field alone. With billing as the model default, `copy_blob!(invoice, scan)` works and `copy_blob!(invoice, receipt)` returns `MissingDestination("billing")`. To keep the receipt inline, assign its bytes and save the record. A prepared copy keeps its own chosen name. A new default leaves existing objects where they were.

Opening a work uses its recorded library. Changing a default does not move the bytes. The [restart test](../../poc/0/assets/tests/destinations.rs) also checks cleanup across both libraries. `relocate_to` currently handles single placements only.
