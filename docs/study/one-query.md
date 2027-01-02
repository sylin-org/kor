# One query, with or without a predicate

**Phase B.** KoR uses LinqR 0.4.3 from crates.io. The [independent review](one-query-review.md) records the earlier compiler probes. The [Data guide](../../pillars/kor-data/README.md#read-a-set) shows the API in use.

[Law eleven](../../VISION.md#low-cognitive-load-in-practice) asks how little a developer needs to know to benefit from a capability. Apply it to one change in a checklist. Yesterday the screen showed pending tasks. Today the operator wants a switch to include completed tasks. How much code should change?

```rust
let tasks = Todo::query(|t| !t.done);
let tasks = Todo::all();
```

These are alternative first lines. **`all()` starts a query with no caller predicate, ordering or window.** Removing the predicate should leave every subsequent operation available, with the same meaning and execution path. The current scope, chosen source, applicable grants and retention still determine which records are visible. No order is promised until the author asks for one.

## What a developer should be able to write

Each line is a separate request.

| Intent | Start with every visible task | Start with pending tasks |
|---|---|---|
| Collect | `Todo::all().await?` | `Todo::query(pending).await?` |
| Count | `Todo::all().count().await?` | `Todo::query(pending).count().await?` |
| Read a page | `Todo::all().order_by(…).page(20).number(2).await?` | `Todo::query(pending).order_by(…).page(20).number(2).await?` |
| Pull rows | `Todo::all().stream()` | `Todo::query(pending).stream()` |
| Pull batches | `Todo::all().chunks(20)?` | `Todo::query(pending).chunks(20)?` |
| Follow membership | `Todo::all().watch()` | `Todo::query(pending).watch()` |

Here `pending` stands for `|t| !t.done`. Try extending either starting point with the same code.

```rust
let titles = tasks
    .order_by(|t| t.title)
    .select(|t| t.title)
    .page(20).number(2)
    .await?;
```

`.page(20)` asks for up to twenty items and a continuation. Pass `.after(cursor)` to resume, with `None` for the first page. Use `.number(2)` to jump to the second page. Only `.with_total()` requests a count. Look ahead one item to detect a next page. A page needs a deterministic order. Complete it with the key where that preserves the answer. This adds no ordering to a plain `all()`.

`.stream()` yields one item at a time. `.chunks(20)?` yields batches of up to twenty items from one open reader. Neither requires a series of page requests.

A stream fetches on demand and release its reader when dropped. A watch follows changes to an answer. Its first listener establishes a baseline. `Todo::watch(pending)` means `Todo::query(pending).watch()`. A relational watch samples committed answers and may miss intermediate states. Required work belongs to a durable reaction.

```rust
Todo::watch(|t| !t.done)
    .when(show)
    .otherwise(remove);

Todo::query(|t| t.done)
    .save()
    .with(partition("archive"))
    .await?;
```

The second example copies whole records. A choice before `save` addresses the source and one after it addresses the destination. Preserve that distinction when refining a scoped read. A projected title alone cannot save a Todo. A selection-wide `move_to` would need an author who can say what partial progress and recovery mean. Leave it open.

## What exists today

- [Record](../../pillars/kor-data/src/record.rs) returns `Query<Records<T>>` from both starting points. The [checklist](../../poc/0/checklist/src/lib.rs) awaits a projection directly.
- [Records](../../pillars/kor-data/src/query.rs) carries source choices through cloning and narrowing. LinqR keeps permits and observation in place when a caller uses `.with(choice)`.
- [Rows](../../pillars/kor-data/src/rows.rs) opens a native cursor. LinqR owns iteration and buffering. [Pages](../../pillars/kor-data/src/query/page.rs) execute LinqR's prepared order, continuation and lookahead on the provider. [Watches](../../pillars/kor-data/src/watch.rs) subscribe to the source the query chose.
- The [first application](../../poc/0/checklist/src/lib.rs) starts with `kor::app!()?.build()?`. Phase A removed the per-model adapter pairing. The [standalone check](../../scripts/check_conventions.py) adds a direct family dependency, enables `kor-data-sqlite/watch` and adds a private model from another crate. Removing them leaves the same ordinary saves and reads.

## Get a record by key

`get` keeps absence ordinary until the caller asks for a result. `.require()` reports `Error::NotFound` for an absent record. An unavailable store still reports a read error.

```rust
let maybe = Todo::get(42).await?;
let todo = Todo::get(42).require().await?;
let todos = Todo::get([7, 2, 7, 4]).await?;
let found = Todo::get([7, 2, 7, 4]).mapped().await?;
```

With 2 absent, the vector holds 7 and 4 in that order. The map has one entry per distinct key, including a missing value for 2. Adding `.require()` to the batch fails if any key is missing. An empty list touches no store. A composite key still identifies one record.

A caller who needs all four positions keeps the original keys and reads the map in request order. [Search](../../poc/0/search/src/lib.rs) uses distinct winners. It checks the original query window before narrowing by key. Each missing winner leaves an empty entry so the next row stays paired with the correct ranked text.

```rust
let brief = Brief::get(1).require().await?;
```

An immediate `?` on an unexecuted lookup cannot discover a missing row. Use ordinary Rust awaits between independent effects. [Exhibit](../../poc/0/exhibit/tests/printing/steps.rs) remains a useful comparison for an author who wants to name one operation spanning several effects.

## What changed since the architectural review

The local checkpoint for R0.1 through R3 is `c5c90e8`. The [realignment record](../plans/realignment.md) records the preceding milestones.

- **R0.1.** Ordinary saves replace by key. Deletes use the full key in the active scope. A standalone table has no tenant or work revision field. Reactions own durable sequencing. A mask can guide presentation while the application retains the typed value. Ranking must check permission before submitting text.
- **R1.** The catalog records declared scope inputs. A contributor can supply an existing typed setting. Ordinary readers reuse a choice while its input remains unchanged. Live readers opt into reevaluation. `explain()` borrows a proposal without opening a store.
- **R2.** SQL and MongoDB apply storage restrictions before user stages over the model itself. Search takes a narrow key and text projection. It rechecks the original window and candidate at delivery. A cloned query retains the binding. It supplies neither a snapshot nor renewed authority.
- **R3.** A [control plane](../architecture/configuration.md) presents another view of a capability’s configuration. [Tenancy](../../poc/0/registry/tests/registry.rs) has its own application root. [Training](../../poc/0/rehearsal/src/lib.rs) contributes a suffix independently. Both compose over the unchanged checklist. Removing the supplier restores the host choice. A failed selected store never triggers a different choice.
- **Test review.** Keep a test when a plausible regression would otherwise escape. The [removal checks](../../scripts/check_prototype.py) passed and the intended tests detected all 66 deliberate faults. The standalone SQLite checklist persisted across restarts. A live predicate reported both entry and exit in the original onboarding trial.

## What could disappear?

The separate collection wrapper, KoR row iterator and three key entry points are gone. A contributor can extend LinqR's query once. A change of predicate leaves every later step intact. Data still owns source selection, membership checks, content readers and provider dispatch.

## Phase B after the LinqR release

- [SQLite and MongoDB](../../poc/0/streaming/tests/streaming.rs) resume projected pages through tied sort values. A numbered page can also resume. A total uses the same binding and filter in a separate read. Atomicity across both reads depends on the source.
- [SQL grants](../../poc/0/relational/tests/permit.rs) exercise restricted projections and refusal. [Whole records](../../poc/0/placement/tests/placement.rs) retain lazy content readers even when the page needs extra cursor columns.
- [Interrupted reads](../../poc/0/databases/tests/flow.rs) stop a real SQLite producer with one row buffered. A different host cannot receive that row. The traversal closes without advancing its position.
- [Lookup](../../pillars/kor-data/src/record/lookup.rs) dispatches one or many keys with LinqR's `KeyRequest`. [Bound selections](../../poc/0/relational/tests/selection.rs) preserve grants, window order and transaction enlistment across native key batches.
