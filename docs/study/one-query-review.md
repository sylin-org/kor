# Independent review: One query and R0.1 to R3

[Proposal](one-query.md) · [Realignment waves](../plans/realignment.md) · [Configuration](../architecture/configuration.md) · [Capability graph](../architecture/capability-graph.md) · [Founding laws](../../VISION.md#founding-laws)

This review evaluates the `R0.1` through `R3` working tree on top of `677f2f8` and settles the open design questions in [One query, with or without a predicate](one-query.md). Following the two-pass discipline, Pass 1 records our developer-experience judgment and Pass 2 verifies each mechanism against `KoR` and `LinqR` using isolated compiler and runtime probes.

## Summary of architectural settlement

| Area | Verdict | Settled direction |
| --- | --- | --- |
| `Todo::all()` and `Todo::query(…)` | Unify | Return `linqr::Query<Records<T>>` from both, add conditional `IntoFuture`, `source()`, and source-owned `Refine<C>` upstream in `linqr`, move `Choices` into `Records<T>`, and delete `ReadMany<T>`. |
| Streaming and pagination | Three clear verbs | `.stream()` for an item-by-item cursor, `.chunks(n)` for an in-process block cursor, and `.page(size)` (with `.after(cursor)`, `.number(page)`, and `.with_total()`) for resumable pages with automatic `T::KEY_FIELDS` tie-breaking and `size + 1` peeking. |
| `Todo::get(id)` and `Todo::get(ids)` | Unify under `get` | Dispatch via cardinality-marked `KeyRequest<T::Key, Cardinality>`: `Todo::get(id).await?` returns `Option<T>`, and `Todo::get(ids).await?` returns `Vec<T>` (found models in first-seen request order). Retire separate `find` and `find_many` entry points. |
| `.require()` and `.mapped()` on `get` | Modifiers on `get` | `Todo::get(id).require().await?` returns `T` (or `Error::NotFound`); `Todo::get(ids).require().await?` requires every requested key. `Todo::get(ids).mapped().await?` returns `Lookup<T::Key, T>`, a keyed map that is also a `LinqSource` over `Entry<T::Key, T> { key, value: Option<T> }`. |
| Error taxonomy | Landed | `kor_data::Error::NotFound` (missing record key) is now distinct from `Error::Unavailable` (unreachable store). |
| Cross-pillar future chaining (`Brief::get(1).generate_poster(…).render()…`) | Reject | Keep sequential cross-pillar effects in standard `async`/`await` blocks with `?`. Reserve fluent chains for pure builders that assemble or refine one operation before execution. |
| `kor-data-relational` `watch` discovery friction | Fix at adapter boundary | Forward `watch`, `blob`, and `storage` features on `kor-data-sqlite`, `kor-data-postgres`, and `kor-data-mongodb`, and handle non-module family crates cleanly in `kor-macros` discovery. |
| Mandatory `using = [manage::<Todo>()]` | Decouple | Replace macro-time `Offer<T>` (`Entity x Adapter`) pairing with a schema-descriptor binding seam in `DatabaseProvider` so contributor crates can manage private models and conventional applications can omit boilerplate registration. |

## Pass 1: Developer-experience model

### 1. Removing a filter leaves the rest of the query unchanged

In a checklist screen where `let tasks = Todo::query(|t| !t.done);` becomes `let tasks = Todo::all();`, both expressions build the same `linqr::Query<Records<Todo>>`. Neither starts I/O, neither promises an ordering until `.order_by(…)` is called, and both honor mandatory scope filters, column permits, and retention rules before stage zero.

### 2. Three consumption shapes for large results: `.stream()`, `.chunks(n)`, and `.page(size)`

Developers run into friction when frameworks blur live cursors and stateless pages, or force callers to implement `limit + 1` peeking and tie-breaker sorting by hand. Separating the three intents makes each call self-explanatory:

1. **Item hose (`.stream()`).** Opens one cursor on first pull and yields items one at a time (`while let Some(todo) = stream.next().await?`). Prefer `.stream()` over `.rows()` so relational storage terminology does not leak into document models or scalar projections. Giving the returned stream struct an inherent `pub async fn next(&mut self) -> Result<Option<Out>, Error>` alongside `futures_core::Stream` removes the need to import `StreamExt` for ordinary loops.
2. **Block hose (`.chunks(100)`).** Opens one cursor inside a running task and yields `Vec<Out>` batches of up to `100` items (`while let Some(batch) = chunks.next().await?`) for bulk jobs, batch writers, or embedding calls, with no `OFFSET` rescan.
3. **Resumable page (`.page(20)`).** Takes a single integer (the page size `20`), avoiding the `(2, 20)` argument-order and `0`-based versus `1`-based hazards. Because every KoR `#[entity]` has `T::KEY_FIELDS`, `.page(20)` appends `T::KEY_FIELDS` as a deterministic tie-breaker when needed, fetches `20 + 1` items to detect whether another page follows without running an unrequested `COUNT(*)`, and returns `Page<Out> { items, next: Option<Cursor> }`.
   - Stateless next-page continuation: `.page(20).after(cursor).await?` accepts `Option<Cursor>` (serving page 1 when `None` and seeking in `O(1)` index order when `Some`).
   - Optional numbered jumps and totals for administrative tables: `.page(20).number(3)` (explicitly one-based) and `.with_total()`.

### 3. One key-lookup verb: `Todo::get(…)` with `.require()` and `.mapped()`

In Active Record and across the Rust standard library (`slice::get`, `BTreeMap::get`, `HashMap::get`), `get` returns `None` when an ID is absent rather than failing. Meanwhile, top-level `Todo::require(id)` reads awkwardly across ecosystems where `require` means module import or a `void` precondition assertion, and maintaining three separate entry points (`find`, `require`, `find_many`) adds avoidable vocabulary.

Consolidating key lookup onto `Todo::get(…)` gives one predictable progression:

```rust
// Single key: returns Option<Todo>
let todo = Todo::get(42).await?;

// Batch of keys: returns Vec<Todo> (found models, deduplicated in first-seen request order)
let todos = Todo::get([7, 2, 7, 4]).await?;

// Require presence: returns Todo or Vec<Todo>, failing with Error::NotFound if any key is missing
let todo = Todo::get(42).require().await?;
let todos = Todo::get([7, 2, 4]).require().await?;

// Keyed lookup map: pairs every requested key with Option<Todo>, queryable via LinqR
let found = Todo::get([7, 2, 7, 4]).mapped().await?;
let missing_ids = found
    .query(|e| e.value.is_none())
    .select(|e| e.key)
    .all()?;
```

Both `GetOne<T>` (`Todo::get(42)`) and `GetMany<T>` (`Todo::get(ids)`) remain lazy operation builders before `.await`, supporting `.with(store)`, `.with(partition)`, `.within(selection)`, and `.explain()`. An empty key list touches no store and returns an empty `Vec` or empty `Lookup`.

### 4. Keep cross-pillar effect sequences in standard `async` / `.await?`

Query chaining works because stages build one inspectable plan before I/O. Chaining effectful futures across independent pillars (`Brief::get(1).generate_poster(&artist).render().save_print(TITLE).await?`, as explored in [steps.rs](../../poc/0/exhibit/tests/printing/steps.rs)) forces every contributor to duplicate methods onto `Future<Output = Result<T, E>>` extension traits, collapses typed errors (including `Refused<T>` recovery proposals) into `Box<dyn std::error::Error>`, and captures borrowed arguments across combinator futures. Standard four-line `async`/`.await?` code preserves typed errors, borrows, and debugger stepping with zero extra traits.

## Pass 2: Review of R0.1 to R3 and compiler verification

### Audit of R0.1 through R3

We audited the uncommitted `R0.1` through `R3` changes across `core/kor`, `pillars/kor-data`, `families/kor-data-relational`, `families/kor-data-document`, `poc/0/search`, `poc/0/registry`, and `poc/0/rehearsal` against the three boundary checks from `R0`:

1. **Control-plane isolation (`R3`).** [Registry](../../poc/0/registry/src/lib.rs#L64-L85) owns a dedicated `kor::App` root bound to its private `REGISTRY` store. Customer session settings travel only on the `Scoped` future created by `Session::run(&app, work)` ([lib.rs](../../poc/0/registry/src/lib.rs#L225-L227)) over an unmodified [checklist](../../poc/0/checklist/src/lib.rs), so customer-supplied `DATABASE` or partition facts never reach registry lookups.
2. **Restricted and windowed selection reuse (`R2`).** [WithinSelection::reopen](../../pillars/kor-data/src/record/lookup.rs#L265-L343) appends key disjunctions after `plan`, preserving `skip`/`take` windows and mandatory row scopes across chunked `read_many` calls, and rechecks `ColumnUsage::Filter` on `T::KEY_FIELDS` alongside whole-row column permissions. [Ranked::take](../../poc/0/search/src/lib.rs#L225-L236) checks `ColumnUsage::Sort` on projected text fields before sending text to an embedding model and projects only `(key, text)` (`Candidate<T::Key>`).
3. **Zero residual machinery when contributors are absent (`R0.1` and `R1`).** [managed::lower](../../pillars/kor-data/src/provider/managed.rs#L71-L125) lowers plans directly over `T`, removing `Pair<Membership, T>` and MongoDB `right.*` nesting. Standalone SQL tables omit `__kor_revision` and `0xfc` delete high-water marks unless a durable `Reaction` is installed. [ScopeInput](../../core/kor/src/scope/input.rs#L31-L91) caches pure projections per supplying frame without holding locks or ambient scope across contributor closures, and [DATABASE](../../pillars/kor-data/src/route.rs#L38-L41) records `SettingSource::Contributor` directly for `explain()` without a parallel setting registry.

Two small cleanups surfaced during the audit and have now been applied in the working tree:

- **Checked company IDs in `poc/0/registry`.** [Registry](../../poc/0/registry/src/lib.rs) now validates non-negative company identifiers with checked conversion across onboarding, resource allocation, and session resolution.
- **`Error::NotFound` versus `Error::Unavailable` in `kor-data`.** [record.rs](../../pillars/kor-data/src/record.rs) now distinguishes missing records (`Error::NotFound`) from unreachable stores (`Error::Unavailable`), including first-use provisioning failures.

### Compiler proof 1: Unifying `Todo::all()` and `Todo::query(…)` without `ReadMany<T>`

Today [batch.rs](../../pillars/kor-data/src/batch.rs#L14-L64) wraps `Query<Records<T>>` in `ReadMany<T>` solely to hold `choices: Choices` and `IntoFuture`. Calling `.with(EAST)` on `Todo::query(|t| !t.done)` returns `ReadMany<Todo>` and strips `.order_by(…)`, `.take(…)`, `.select(…)`, `.count()`, `.stream()`, `.watch()`, and `.similar_to(…)`.

In an isolated runtime probe over `linqr`, we verified a two-part unification:

1. **Upstream in `linqr` (`core/linqr/src/query/source.rs`).** Add `Query::source(&self) -> &S`, a source-owned `Refine<C>` trait (`pub trait Refine<C>: LinqSource { fn refine(self, choice: C) -> Self; }`, forwarded through `Restricted<'g, S>` and `OwnedRestricted<'g, S>` so routing choices can be refined without replacing a sealed source handle), and conditional `IntoFuture` whenever `self.all()` produces an `IntoFuture`:

   ```rust
   impl<S, Out, Mode, I, D> std::future::IntoFuture for Query<S, Out, Mode, I, D>
   where
       S: LinqSource,
       I: QueryInput<S>,
       D: Answer<S, Question<S::Entity, AllOp<Out, Mode>>>,
       AnswerOf<S, Question<S::Entity, AllOp<Out, Mode>>, D>: std::future::IntoFuture,
   {
       type Output = <AnswerOf<
           S,
           Question<S::Entity, AllOp<Out, Mode>>,
           D,
       > as std::future::IntoFuture>::Output;
       type IntoFuture = <AnswerOf<
           S,
           Question<S::Entity, AllOp<Out, Mode>>,
           D,
       > as std::future::IntoFuture>::IntoFuture;

       fn into_future(self) -> Self::IntoFuture {
           self.all().into_future()
       }
   }
   ```

   Synchronous slices (`&[T]`) return `Result<Vec<&T>, EvalError>` (not `IntoFuture`), so synchronous `.all()?` compiles with zero inference ambiguity while async `Query<Records<T>>` and `Query<Restricted<'g, Records<T>>>` become directly awaitable across whole rows, projections, and `.measure()`.

2. **In `kor-data` (`Records<T>` owns `Choices`, `ReadMany<T>` disappears).** Move `choices: Choices` onto [Records](../../pillars/kor-data/src/query.rs#L23-L26) (`NarrowScope::narrow` preserves `choices` via `..self`), implement `Refine<Choice>` for `Records<T>`, define `Record::all()` as `Query::from_input(Self::records(), Plan::new())`, implement `.with(choice)` via `Query::refine`, and delete `ReadMany<T>`.

### Compiler proof 2: Coherence-free `Todo::get(id)` and `Todo::get(ids)` via `KeyRequest<K, Cardinality>`

Dispatching polymorphism on an unparameterized open trait (`impl GetArg<T> for K` alongside `impl GetArg<T> for I: IntoIterator`) fails with `E0119`. Separating the two blanket implementations with a cardinality marker parameter (`KeyRequest<K, One>` for `A: KeyArg<K>` and `KeyRequest<K, Many>` for `I: IntoIterator<Item: KeyArg<K>>`, with associated `type Output<Single, Batch>`) passed `rustc` under `#![forbid(unsafe_code)]` with zero proc-macro changes and full unannotated integer-literal inference across all cases:

- `Todo::get(42)` and `Todo::get(&42)` -> `GetOne<Todo>` (`Option<Todo>`)
- `Doc::get("welcome")` -> `GetOne<Doc>` (`&str` for `String` key)
- `LineItem::get((10, "sku-1"))` -> `GetOne<LineItem>` (composite tuple key)
- `Todo::get([7, 2, 4])`, `Todo::get(&[7, 2, 4])`, `Todo::get(ids.as_slice())`, `Todo::get(&ids)`, `Todo::get(ids)`, `BTreeSet`, `HashSet`, and `1..=5` -> `GetMany<Todo>` (`Vec<Todo>`)
- `BlobKey::get(bytes)` -> `GetOne<BlobKey>` when `Key = Vec<u8>`, whereas `ByteKey::get(bytes)` -> `GetMany<ByteKey>` when `Key = u8`, and `BlobKey::get([b1, b2])` -> `GetMany<BlobKey>`
- `#[linqr(transparent)]` newtypes and `#[derive(Queryable)]` unit enums work automatically through their existing `ColumnType` / `KeyArg` implementations.

### Compiler proof 3: `Entry<K, T>` and `Lookup<K, T>` as a native `LinqSource`

We also verified a generic `Entry<K, T> { pub key: K, pub value: Option<T> }` row type in `linqr` backed by `flat::schema::<Self>()` and `T::OptProxy` (`OptionalField`), wrapped in an ordered `Lookup<K, T>` (`entries: Vec<Entry<K, T>>` + key index, deduplicating repeated keys in first-seen request order without requiring `T: Clone`):

- Direct map access: `found.get(&7)` returns `Option<&Todo>`, and `found.into_entries()` moves owned entries out without cloning `T`.
- Full LinqR queryability (including composite keys `(i64, String)`):
  - `found.query(|e| e.value.is_none()).select(|e| e.key).all()?` returns all requested keys without models (`vec![2]`).
  - `found.query(|e| e.value.is_some_and(|t| !t.done)).select(|e| e.key).all()?` filters directly across both the requested key and the optional model's fields.
  - Implementing `fn key` and `fn value` on `EntryFields` gives full parity with `q!(|e| e.value.is_none())`.

### Root-cause fixes for bootstrap and discovery

1. **Feature forwarding and non-module crates in `kor::app!()`.** Forward `watch`, `blob`, and `storage` features on [kor-data-sqlite](../../adapters/kor-data-sqlite/Cargo.toml), [kor-data-postgres](../../adapters/kor-data-postgres/Cargo.toml), and [kor-data-mongodb](../../adapters/kor-data-mongodb/Cargo.toml) to their family crates, and update [discovery.rs](../../core/kor-macros/src/discovery.rs#L78-L90) (or export an empty `pub fn module() -> kor::Module` on family crates) so depending on a family crate directly never breaks `kor::app!()`.
2. **Replacing `Offer<T>` macro coupling with descriptor-based conventional binding.** Auditing `T::` across `kor-data-relational` and `kor-data-document` shows that conventional bindings depend only on static schema facts (`T::schema()`, `T::KEY_FIELDS`, `T::LEAVES`, `T::declared_paths()`, and `T::model_policy()`), plus `T::Key::try_from_row` in `Outbox::pending` and `Blob` field accessors when explicit blob placement is configured. Lowering `DatabaseProvider`'s conventional path to a type-erased model descriptor removes `Offer<T>`: contributor modules can manage private entities independently of host adapters, and conventional apps can omit `using = [manage::<Todo>()]` when no unconsumed model-specific contributions exist.
