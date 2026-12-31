# KoR Relational in Prelude

Two authors can supply a [SQLite file](../../adapters/kor-data-sqlite/README.md) or [PostgreSQL server](../../adapters/kor-data-postgres/README.md) to the same [application](../../poc/0/relational/README.md). The application keeps its queries, rules and edit behavior. Choosing a server leaves the file where it was.

## Choose a table

`db.table::<Order>()?` resolves the model's mapping. `db.named_table::<Order>("purchases")?` gives the host the final say. Construction checks that the flat model accounts for every declared field. A skipped field would otherwise come back with a default value. Nested and skipped fields need a separate representation before this family can edit them.

- `table.verify().await?` inspects the catalog without changing the schema.
- `table.ensure().await?` explicitly creates a missing table for a host with no required rules. To install rules from the start use `table.ensure_with(&policy).await?`.
- Reopening an existing managed table checks the mapping and the stored writer requirements. To change a requirement use `table.change_rules(&old, &new).await?`. Audit existing rows separately.

The [writer contract](src/contract.rs) stores the schema fingerprint, compiled passing predicate and exact typed parameters in `__kor_writers`. A rule literal is data in this table. Treat it accordingly. An older managed writer must still match the installed requirement inside its write transaction. Even equivalent recompilations can require an explicit change. An application with direct SQL access owns its own writes.

## Keep one value unique

A required field marked `#[unique]` can occur once per tenant. The database enforces the declaration on creates, edits and replacements. Text comparisons are exact and case-sensitive. Multiple declarations protect each field independently. Optional fields need a decision about nulls and are refused here.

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

For existing, independently managed tables, `roster.audit().await?` counts missing owners and owners over capacity across all tenants. `roster.adopt().await?` checks both old writer contracts, replaces them and repeats the audit in one transaction. A refusal rolls back both changes. Use `ensure_with` or `adopt_with` to preserve local rules on each model. Old applications cannot keep writing through the earlier managed bindings. Direct SQL outside KoR needs its own coordination.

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

A managed read places the tenant filter before the caller's window. One data statement retrieves both an editable value and its revision. Scalar projections request only the required columns. Catalog inspection is additional work. Keep the schema stable during reads. The catalog check and data query use separate statements. The current family accepts text, binary values, UUIDs, booleans and integers in the supported signed range. Unsupported shapes fail without an in-memory fallback.

See [the shared checks](../../poc/0/relational/README.md#run-the-checks) and [remaining PoC work](../../docs/plans/prototype.md#p1b--swap-sqlite-and-postgresql).

## Keep a binary field

With the `blob` feature, a [`Blob`](../../pillars/kor-data/src/blob.rs) stays in the database. The `storage` feature adds one choice at the host.

```rust,ignore
let documents = db.table::<Document>()?;
let documents = documents.external(|d| d.content, library)?;
```

Skip the second line for inline content. Both [hosts](../../poc/0/placement/README.md) use the same document and `save`. The model row carries the content version. A companion table keys each immutable version by tenant, field and version. It holds the byte count, placement and either native binary data or a reference to the library version. Inline bytes commit with the row. External publication finishes before the record transaction starts. A duplicate version requires matching bytes. The record still has to win its own revision or create check.

A complete read binds a reader for the observed version. A title projection has no reader. An observed reference can be shared in the same binding, field and tenant. To copy bytes across bindings, explicitly open the source and supply a fresh value. Querying, sorting or indexing the private version is unsupported. The [handoff](src/handoff/mod.rs) also refuses these tables until it can move their content.
