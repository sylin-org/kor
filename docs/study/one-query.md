# One query, with or without a predicate

**Reviewed proposal.** The [independent review](one-query-review.md) tested the design with compiler probes. The examples below describe the proposed API. [Current behavior](#what-exists-today) still applies to this checkout.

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
| Pull batches | `Todo::all().chunks(20)` | `Todo::query(pending).chunks(20)` |
| Follow membership | `Todo::all().watch()` | `Todo::query(pending).watch()` |

Here `pending` stands for `|t| !t.done`. Try extending either starting point with the same code.

```rust
let titles = tasks
    .order_by(|t| (t.title, t.id))
    .select(|t| t.title)
    .page(20).number(2)
    .await?;
```

`.page(20)` asks for up to twenty items and a continuation. Pass `.after(cursor)` to resume, with `None` for the first page. Use `.number(2)` to jump to the second page. Only `.with_total()` requests a count. Look ahead one item to detect a next page. A page needs a deterministic order. Complete it with the key where that preserves the answer. This adds no ordering to a plain `all()`.

`.stream()` yields one item at a time. `.chunks(20)` yields batches of up to twenty items from one open reader. Neither requires a series of page requests.

A stream should fetch on demand and release its reader when dropped. A watch follows changes to an answer. Its first listener establishes a baseline. `Todo::watch(pending)` should mean `Todo::query(pending).watch()`. A relational watch samples committed answers and may miss intermediate states. Required work belongs to a durable reaction.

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

- [Record](../../pillars/kor-data/src/record.rs) starts `all()` with `Self::records().take(None)`. It then wraps the resulting LinqR query in [ReadMany](../../pillars/kor-data/src/batch.rs). Awaiting this wrapper delegates to `query.all()`. It also carries operation choices and supports inspection and copying.
- `Todo::query(|t| !t.done)` returns a LinqR query. The [checklist](../../poc/0/checklist/src/lib.rs) uses a named rule, `.on(Todo::records())`, ordering, projection and a terminal `.all().await`. A caller who removes the filter cannot simply substitute `Todo::all()` and keep that chain.
- [ReadRows](../../pillars/kor-data/src/rows.rs) exposes `.rows()` on supported queries. The [streaming consumer](../../poc/0/streaming/tests/streaming.rs) uses it directly. [WatchQuery](../../pillars/kor-data/src/watch.rs) supports whole-record queries. [The live consumer](../../poc/0/live/tests/queue.rs) exercises entry and exit. These paths have different delivery needs and should still compose the same question.
- The [first application](../../poc/0/checklist/Cargo.toml) requires explicit model management. In a separate SQLite binary, removing `using = [manage::<Todo>()]` produced `Access(Unmanaged("checklist::Todo"))`. Adding `kor-data-relational` directly with its `watch` feature led [discovery](../../core/kor-macros/src/discovery.rs) to look for a missing `module()`. A plain dependency alias `relational` let the watch run. These are onboarding observations. Knowing which crate implements a family should be unnecessary for an ordinary watch.

## Get a record by key

Today `find(id)` returns an optional value. `require(id)` reports `Error::NotFound` when the record is absent. Both propagate an unavailable store. The [registry](../../poc/0/registry/README.md) checks company IDs before allocating storage and rejects negative values even when the membership was already on disk.

The proposed `get` keeps absence ordinary until the caller asks to require a result.

```rust
let maybe = Todo::get(42).await?;
let todo = Todo::get(42).require().await?;
let todos = Todo::get([7, 2, 7, 4]).await?;
let found = Todo::get([7, 2, 7, 4]).mapped().await?;
```

With 2 absent, the vector holds 7 and 4 in that order. The map has one entry per distinct key, including a missing value for 2. Adding `.require()` to the batch fails if any key is missing. An empty list touches no store. A composite key still identifies one record.

[Current batch lookup](../../pillars/kor-data/README.md) preserves every position. A caller that needs all four positions must retain the request and read the map in request order. [Search](../../poc/0/search/src/lib.rs) pairs each winner with the text used for ranking. If the first winner disappears, zipping a shorter vector with the original texts compares the second winner to the first text. Recover each winner by key in rank order before retiring `find_many`.

```rust
let brief = Brief::get(1).require().await?;
```

An immediate `?` on an unexecuted lookup cannot discover a missing row. Use ordinary Rust awaits between independent effects. [Exhibit](../../poc/0/exhibit/tests/printing/steps.rs) remains a useful comparison for an author who wants to name one operation spanning several effects.

## What changed since the architectural review

Review the local working tree on top of `677f2f8`. The [realignment record](../plans/realignment.md) distinguishes implemented behavior from this proposal.

- **R0.1.** Ordinary saves replace by key. Deletes use the full key in the active scope. A standalone table has no tenant or work revision field. Reactions own durable sequencing. A mask can guide presentation while the application retains the typed value. Ranking must check permission before submitting text.
- **R1.** The catalog records declared scope inputs. A contributor can supply an existing typed setting. Ordinary readers reuse a choice while its input remains unchanged. Live readers opt into reevaluation. `explain()` borrows a proposal without opening a store.
- **R2.** SQL and MongoDB apply storage restrictions before user stages over the model itself. Search takes a narrow key and text projection. It rechecks the original window and candidate at delivery. The checkout consumes published LinqR 0.4.2. The later conditional `Query::clone` in LinqR ADR 0061 remains upstream.
- **R3.** A [control plane](../architecture/configuration.md) presents another view of a capability’s configuration. [Tenancy](../../poc/0/registry/tests/registry.rs) has its own application root. [Training](../../poc/0/rehearsal/src/lib.rs) contributes a suffix independently. Both compose over the unchanged checklist. Removing the supplier restores the host choice. A failed selected store never triggers a different choice.
- **Test review.** Keep a test when a plausible regression would otherwise escape. The [removal checks](../../scripts/check_prototype.py) passed and the intended tests detected all 66 deliberate faults. The standalone SQLite checklist persisted across restarts. A live predicate reported both entry and exit after the discovery workaround above.

## What could disappear?

Start with the LinqR query KoR already builds. Ask whether a single bound query can serve collection, projection, paging, streaming, observation and independent extensions. Keep one representation of the caller’s stages. Data owns scope, binding and execution. Families own the native work they support. Adding a new delivery option should not require recreating the list of query operators.

The goal is to remove `ReadMany` and carry operation choices in `Records<T>`. Keep them when narrowing or cloning the source. Test `.with(…)`, `.explain()` and whole-record writes across the same query stages. Forwarding every LinqR operator through a new wrapper would recreate the original split.

Two questions remain before implementation.

- KoR uses LinqR 0.4.2. Conditional `IntoFuture` on `Query` and the proposed key dispatch and lookup types need upstream support. LinqR ADR 0061 rules out general source replacement. First try `into_parts()` on an ordinary single-source query, change only the choices on the returned `Records<T>` and bind the plan back to that same handle. This consumes the input and does not cover queries carrying a reporting observer. Establish which cases actually need upstream support before proposing `map_source`.
- Try LinqR’s existing `Plan::prepare_seek` before adding paging machinery. It requires a unique trailing order and rejects prior `skip` or `take`. Prove continuation for projected rows with tied sort values. Never move a window or change which rows are distinct to manufacture a cursor.

Use the [R2 evidence](../plans/realignment.md#r2-review) and the [bound selection tests](../../poc/0/relational/tests/selection.rs). Removing a caller filter must preserve source restrictions before the window and winner filtering after it. Retain explicit ordering, projection, cancellation and scope checks where the operation needs them. A shared query does not grant every provider every capability.

The strongest demonstration would be an independent consumer that accepts either starting point and applies the same operations without branching. Try a second extension from outside Data. Identify a real mistake each proposed test would expose, then remove any duplicate proof.
