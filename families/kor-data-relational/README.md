# KoR Relational in Prelude

Two authors can supply a [SQLite file](../../adapters/kor-data-sqlite/README.md) or [PostgreSQL server](../../adapters/kor-data-postgres/README.md) to the same [application](../../poc/0/relational/README.md). The application keeps its queries, rules and edit behavior. Choosing a server leaves the file where it was.

## Choose a table

`db.table::<Order>()?` resolves the model's mapping. `db.named_table::<Order>("purchases")?` gives the host the final say. Construction checks every declared path before flattening required `#[value]` fields. [A book with nested details](../../poc/0/relational/tests/records.rs) can be saved, edited and filtered without Media. Skipped fields and nullable nested leaves are refused. Flattening those shapes could turn an absent value into a fabricated one.

- `table.verify().await?` checks the physical layout. It accepts a matching table managed outside KoR.
- `table.verify_with(&policy).await?` also checks the installed writer requirements in the same read snapshot. A missing table, a [different required rule](../../poc/0/relational/tests/approval.rs) or a [different library behind the same name](../../poc/0/marketing/tests/approval.rs) fails the check. Neither verification method creates tables or adopts a legacy table. SQLite opens the file read-only for these checks. An absent file returns `Unavailable`. A missing table in an existing database returns `Schema`.
- `table.ensure().await?` creates or verifies a table with [the host’s combined rules](../../poc/0/relational/tests/tickets.rs) in the app scope. Outside a host it uses the model’s own requirements. Use `table.ensure_with(&policy).await?` for an explicit contract.
- Reopening an existing managed table checks the mapping and the stored writer requirements. To change a requirement use `table.change_rules(&old, &new).await?`. Audit existing rows separately.

The [writer contract](src/contract.rs) stores the schema fingerprint, compiled passing predicate and exact typed parameters in `__kor_writers`. A rule literal is data in this table. Treat it accordingly. An older managed writer must still match the installed requirement inside its write transaction. Even equivalent recompilations can require an explicit change. An application with direct SQL access owns its own writes.

## Delete and reuse a key

[Deleting a tracked row](../../pillars/kor-data/README.md#delete-the-record-i-read) checks its full key, revision and original stored values. A matching revision with unsaved edits returns the proposal. A different revision or a missing row yields a conflict. The family checks the difference only after a conditional delete misses.

The first permanent deletion adds a nine-byte prefix to that table’s installed writer requirement. It records the lowest revision available for new rows. Deleting revision `n` reserves `n + 1` for the removal and advances this minimum to at least `n + 2`. Later creates and the insert path of upsert use that minimum. Live edits keep their usual increment. There is no per-key history. Ordinary reads need no extra field or lookup.

The cost is shared across the physical table. Keys can start at the same revision, and deleting one key can raise the starting revision for unrelated keys. PostgreSQL takes an exclusive lock on the writer requirement for deletion. A normal writer takes a shared lock. SQLite uses its existing immediate transaction. Overflow refuses the operation. An older writer comparing the original requirement cannot create rows after the first such deletion.

[Rule changes](../../poc/0/relational/tests/lifetimes.rs) preserve the minimum. [Offline handoff](../../poc/0/relational/tests/lifetime_handoff.rs) reads it again after retirement, including for tables with no remaining rows. A [pending exit](../../poc/0/relational/tests/ongoing.rs) keeps the revision of the deletion. Any failure rolls the change back with the row. Managed writers rely on control of the catalog. Direct SQL that bypasses this protocol can invalidate the guarantee.

## Commit a group of edits

[Grouped saves](../../pillars/kor-data/README.md#save-edits-together) reuse the [same SQL preparation](src/write.rs) and per-table contract checks as an individual save. Each table comes from a clone of the same `Database`. Its connection factory owns the transaction. Two separate factories cannot share work, even when their connection strings or adapter types match. The [outside test](../../poc/0/partitions/tests/together.rs) observes a real rollback after one update has succeeded.

## Scope a table

Use `app.scope(table.ensure_managed()).await??` after the host builds to take both scope keys and policy from its registrations. This checks the schema without requiring membership in a specific branch. [Two related tables](../../poc/0/partitions/tests/staffing.rs) use `app.scope(parent.ensure_related(&children)).await??`. They must share a bound rule and the same set of keys.

The [mapping](src/mapping.rs) adds a private binary column for each remaining coordinate. The primary key starts with those coordinates, followed by the business key. An ordinary table has only the business key as its primary key. `.with_legacy_tenants()` explicitly retains the numeric tenant prefix for older catalogs. Bind exact bytes at the source of each [SQL read](src/execute.rs), before any user stage. A scoped input also constrains writes and both sides of an owner check. Removing a required declaration changes the expected layout. Both a read and a write fail on that mismatch, even if the host skipped provisioning.

[Verification and rule changes](../../poc/0/partitions/tests/archive_bindings.rs) use the active partition, declared fields and retention. An owner can [address a configured location](../../pillars/kor-data/README.md#make-storage-available) without a member session. A conditional placement needs all its coordinates. In a shared table, changing the contract affects every row. [Relationship audits](../../poc/0/partitions/tests/audit_scope.rs) group live records by every shared coordinate and parent key. Adoption repeats that check inside the transaction.

[Offline handoff](../../poc/0/partitions/tests/managed_handoff.rs) requires every managed table, including explicit partitions. It copies scoped keys, revisions, archive flags and supported pending work. A missing binding stops the transfer before retirement. Handoff refuses owned blobs. Provisioning refuses unsupported scoped content and scoped outbox layouts. An [attachment consumer](../../poc/0/library/README.md) can already apply its own scoped name index independently.

## Retain removed records

A managed table with retention has a private `__kor_archived` flag. It keeps one row, key and revision sequence. Archiving leaves unique values reserved. The [read compiler](src/read.rs) adds membership to the mandatory LinqR conditions. Complete rows carry the flag alongside the revision. A plain projection can filter on the flag without returning it.

[Archive and restore](src/write.rs) compare the full record in the modifying statement. A create conflicts with an occupied key. An upsert can replace only a live row. An ordinary edit also needs the matching revision. The [staffing rule](src/limit.rs) uses every live assignment in the partition, including assignments outside the caller’s view.

The two ends of a relationship can opt in separately. A change to either end marks both writer contracts. A process managing only tickets learns from its own contract whether a referenced agent must be live. An older writer expecting the previous bytes refuses. Unrelated tables and relationships without retention keep their original layout and contract.

Use `ensure_managed` or `ensure_related` on fresh tables. Neither migrates existing rows. Tables with content or durable work refuse retention until those operations can account for it. [Archive cases](../../poc/0/partitions/tests/archive.rs) · [Related writers](../../poc/0/partitions/tests/archive_capacity.rs)

## Assign an empty database

An owner preparing an unused SQLite file or PostgreSQL database offline can call `db.dedicate("tenant", "d").await?`. This operation requires an empty resource. It writes one durable assignment and returns a handle for that allocation. It cannot adopt a live database, move records or reassign a customer.

A configured application supplies `.dedicated_to("tenant", "d")` on that location and a placement contribution requiring the resource for D. [The session opener](src/ownership.rs) verifies the stored assignment before it exposes a session. Each new connection checks for the marker. A dedicated connection also reads its value. A mismatched or ordinary alias fails, even if it points to exactly the same address. PostgreSQL uses the public schema for this marker, independent of the selected model schema. This check covers KoR connections. The operator still controls native database access and the trustworthiness of the catalog.

The [outside application](../../poc/0/databases/tests/containers.rs) puts a branch in the name and a region in the primary key of D's database. Only the region needs a field. An explicit table name refuses a conflicting placement. Related limits, outboxes and binary content reject dynamic container names until their companion objects can follow the same decision.

## Keep one value unique

A required field marked `#[unique]` can occur once in the database table or, with a declared `tenant` key, once in that tenant. A database assigned to that tenant can enforce the rule locally. Dynamic table names are refused because a conditional contribution could vary within the tenant. A narrower branch cannot split that guarantee, even for a [business key](../../poc/0/partitions/tests/unique.rs). The database enforces the declaration on creates, edits and replacements. Text comparisons are exact and case-sensitive. Multiple declarations protect each field independently. Optional fields need a decision about nulls and are refused here.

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

The [host](../../poc/0/relational/tests/capacity_process.rs) selects one real database for both tables. Use `agents.related(tickets, staffing()?)?` for custom table names from the same database. The current binding supports one limit per table. Either writer can then run in a separate process.

[One grouped query](src/limit.rs) counts only the selected rows and checks references even on inactive rows. A save checks the proposed owner in the same transaction as the edit. A departed owner can only gain room. A capacity edit checks that parent. For a tracked edit the family reads the relevant fields under the transaction and skips the count when none changed. The write still compares the full revision. A reader's permit cannot hide a competing assignment from the count.

For existing, independently managed tables, `roster.audit().await?` counts missing owners and owners over capacity across all business scopes in the selected tables. `roster.adopt().await?` checks both old writer contracts, replaces them and repeats the audit in one transaction. A refusal rolls back both changes. Use `ensure_with` or `adopt_with` to preserve local rules on each model. Old applications cannot keep writing through the earlier managed bindings. Direct SQL outside KoR needs its own coordination.

## Commit work with the record

```rust,ignore
let todos = db.table::<Todo>()?
    .with(on_enter("reminder", Todo::pending()))?
    .with(on_exit("completed", Todo::pending()))?;
todos.ensure().await?;
let work = todos.outbox()?;
let app = App::builder().store(todos).build()?;
```

Ordinary saves now record required work in the same transaction, even with zero listeners. [The family](src/reaction.rs) compares membership before and after the write. A create begins outside every condition. An upsert checks for an existing row. The predicates share a scoped statement for each image. If enqueueing fails the record stays unchanged.

[`work.pending().await?`](src/outbox.rs) reads every tenant's pending requests for this binding. Keep this administrative reader at the host. It never claims, executes or acknowledges a request. An ordinary table without reactions creates no work table and issues no membership reads.

This version installs reactions on a fresh table. Changing the required names, transitions or bound arguments calls for an explicit migration. Registration order is immaterial. The family reserves the `__kor_work_` prefix. The combined name must fit 63 bytes. Preserve the existing requests when moving a table.

Use `while_matching("preview", Attachment::awaiting_preview())` when the latest match is the work. A matching edit advances the exact pending request. An edit that leaves the condition retires it. Both operations check tenant, recipient, full key and old revision in the writer transaction. Losing an expected request aborts the edit. Historical entries and exits keep their original revisions. The [tests](../../poc/0/relational/tests/ongoing.rs) combine the three modes and repeat an edit after a transfer.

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

Implement `Session` for one native connection and pass its opener and dialect to `Database::new`. The family supplies [mapping](src/mapping.rs), [question translation](src/read.rs), [read execution](src/execute.rs), [conditional writes](src/write.rs) and transaction handling. LinqR and `linqr-store` supply the compiler. The adapters connect directly to their respective driver libraries.

A worker opens a fresh session on demand. One operation owns the session through commit or rollback. A lost reply after submission can leave the outcome unknown. Reconcile it before retrying. The current implementations have no connection pool or automatic replay.

A managed read places the tenant filter before the caller's window. One data statement retrieves both an editable value and its revision. Scalar and [named projections](../../poc/0/relational/tests/tickets.rs) request only the selected columns. Catalog inspection is additional work. Keep the schema stable during reads. The catalog check and data query use separate statements. The current family accepts text, binary values, UUIDs, booleans, integers in the supported signed range and [unit enum symbols](../../poc/0/relational/tests/symbols.rs). A symbol is stored as its LinqR label. Changing the order changes the writer contract. Reading an unrecognized label fails even for a nullable field. Unsupported shapes fail without an in-memory fallback.

See [the shared checks](../../poc/0/relational/README.md#run-the-checks) and [remaining PoC work](../../docs/plans/prototype.md#p1b--swap-sqlite-and-postgresql).

## Keep a binary field

With the `blob` feature, a [`Blob`](../../pillars/kor-data/src/blob.rs) stays in the database. The `storage` feature adds one choice at the host.

```rust,ignore
let documents = db.table::<Document>()?;
let documents = documents.external(|d| d.content, library)?;
```

Skip the second line for inline content. Both [hosts](../../poc/0/placement/README.md) use the same document and `save`. The model row carries the content version. A companion table keys each immutable version by tenant, field and version. It holds the byte count, SHA-256 checksum, placement and either native binary data or a reference to the library version. Inline bytes commit with the row. External publication finishes before the record transaction starts. A duplicate version requires matching bytes. The record still has to win its own revision or create check.

A complete read binds a reader for the observed version. A title projection has no reader. An observed reference can be shared in the same binding, field and tenant. To copy bytes across bindings, explicitly open the source and supply a fresh value. Querying, sorting or indexing the private version is unsupported. The [handoff](src/handoff/mod.rs) also refuses these tables until it can move their content.

## Reclaim abandoned content

`documents.reclaim().await?` checks all tenants. Run this on the administrative table binding. A library must supply [private partitions](../../pillars/kor-storage/README.md#reclaim-only-what-you-own). Each writer registration has a persistent random namespace. Store the database and the matching library together. An independently writable database clone must have an independent library before it performs maintenance. The clone would otherwise have the same authority to retire files.

A save holds shared access until the database worker has committed. The collector tries to acquire exclusive access first. If a reader or writer still holds the partition, it returns `Busy`. It retires a version only after the last owner in that field and tenant disappears. A small record of the retired key prevents reuse. A retained observation can fail with `Unavailable` after collection. To keep a version available, retain an owning record. Today's outbox requests identify revisions and make no claim to preserve a full historical image.

The database commits the resulting inventory before Storage removes any file. If commit is uncertain, start a fresh collection. A crash during removal can leave extra files. A retry collects the remainder. The file provider counts abandoned staging files as well as removed versions.

## Move a field

```rust,ignore
let before = db.table::<Document>()?;
let after = db.table::<Document>()?.external(|d| d.content, library.clone())?;
let moved = before.relocate_to(&after).await?;
```

Construct both bindings from one database. Keep the same name and reactions. The current operation handles one changed field, across all tenants of one independent table. Both directions preserve every live logical version. A change to any owner's revision, even a title edit, invalidates the copy. The writer contract changes with the locations. Old writers then fail their contract check. A reader bound to the old layout can report `RouteChanged`.

To switch back, call `after.relocate_to(&before)`. After confirming which layout is active, `before.reclaim_from(&library)` cleans that table's private files in the unused library. The same call handles a failed move to the library while the inline layout remains active. Keep the policy when invoking the variants that accept one.

Storage promises immutable versions. The database keeps a checksum as independent evidence. Opening content or moving it checks the bytes against the saved checksum. A same-length replacement cannot pass this check. Metadata reads skip the payload. A failed check cannot restore lost bytes. Restore the original content before retrying. This prototype requires the matching catalog layout. It does not migrate earlier Prelude tables.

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

A field-specific copy checks the chosen name against that field alone. With billing as the model default, `copy_blob!(invoice, scan)` works and `copy_blob!(invoice, receipt)` returns `MissingDestination("billing")`. To keep the receipt inline, assign its bytes and save the record. A prepared copy keeps its own chosen name. A new default leaves earlier versions where they were.

Opening a work uses its recorded library. A tracked edit checks the old location at the observed revision, even when the edit replaces the bytes. The guarded write must still win that same revision. An incompatible temporary choice returns `RouteChanged`. The [restart test](../../poc/0/assets/tests/destinations.rs) also checks cleanup across both libraries. `relocate_to` currently handles single placements only.
