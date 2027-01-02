# Independent Rust specialist review of KoR (`677f2f8`)

*Two-pass independent review of the `677f2f8` snapshot, the Founding Law 11 revision, and [winner-delivery.patch](winner-delivery.patch). Pass 1 was recorded from [prompt.md](prompt.md) and `01-intent.md` before opening `02-review.md`, the patch, or the `677f2f8` source tree.*

## Pass 1: Independent architectural judgment

### 1. First-pass Rust and behavioral predictions for the three scenarios

#### Scenario 1: Saving a task, login-time database allocation, and partition-to-store copy

Application author (domain and everyday save):

```rust
use kor::prelude::*;

#[entity]
pub struct Task {
    pub title: String,
    pub branch: String,
    pub owner: UserId,
    pub done: bool,
}

// The domain author states neither physical database nor tenant infrastructure.
let task = new!(Task {
    title: "Prepare quarterly close".into(),
    branch: "east".into(),
    owner: current_user,
    done: false,
})
.save()
.await?;
```

Operator or login session contributor (database allocation):

```rust
// At session entry, bind the account's allocated database choice into the execution scope.
app.scope(run_session(request))
    .with(allocation.store_for(&account))
    .await?
```

Operations or migration author (copying completed tasks from a partition to a named store):

```rust
// Cross-store copy is explicitly non-atomic; stream in bounded pages
// and upsert idempotently by stable Task identity.
let mut stream = Task::records()
    .partition("2026-q4")
    .under(&permit)
    .query(|t| t.done)
    .pages(256);

while let Some(page) = stream.next().await? {
    Store::named("archive_warehouse")
        .scope(Task::upsert_many(page))
        .await??;
}
```

- Who chooses what:
  - The application author chooses the business fields (`branch`, `owner`, `done`), rules, and when to save.
  - The operator or allocation contributor chooses which physical database serves a session at login by placing a typed route or resource fact in `Scope`, without changing `Task`.
  - The copy author explicitly names both the source partition and destination store.
- What happens on partial failure:
  - If two writes share a single transaction owner and the caller asked for a transaction, an error rolls back all writes in that transaction.
  - Across two distinct stores (source partition to `"archive_warehouse"`), there is no synthetic distributed transaction ([Law 2 and Law 10](../../../VISION.md#founding-laws)). Pages committed to `"archive_warehouse"` before an I/O or constraint failure remain committed. The error must report the failure honestly, distinguish a known refusal from an uncertain commit, and either report progress or let the caller resume via idempotent identity-preserving writes.

#### Scenario 2: Up to ten open tasks relevant to `"Air travel"` under concurrent mutation

Application author:

```rust
use kor_search::SearchExt;

let tasks: Vec<Tracked<Task>> = Task::records()
    .under(&caller_permit)
    .query(|t| !t.done)
    .similar_to("Air travel")
    .take(10)
    .all()
    .await?;
```

Search contributor author:

```rust
pub trait SearchExt<T: Entity> {
    fn similar_to(self, query: impl Into<String>) -> RankedSelection<T>;
}
```

- What the request promises:
  - Return at most 10 tasks (`<= 10`), ordered by descending semantic similarity to `"Air travel"`, where every returned task currently satisfies the caller's `Permit`, active scope, and query predicate (`!t.done`), and comes from Data's authoritative read snapshot.
- Which facts need refreshing, and why:
  1. Model inference (`embed("Air travel")`) must run outside any database lock or transaction.
  2. Vector ranking produces candidate `(Key, Score, IndexedFingerprint)` pairs.
  3. Data must re-fetch those candidate keys through the caller's original scoped, permitted query (`!t.done` plus `caller_permit`) in one Data read, and Search must drop any candidate whose current content no longer matches the embedding's source input.
  4. If a candidate became private or `done = true` while the model was busy, Data filters it out silently (`9` results returned). If a closer record arrived concurrently after candidate ranking, omitting it is ordinary point-in-time read behavior.
- Who sees a failure:
  - The caller sees an error if their grant was revoked, if the embedding or vector provider is unavailable (never silently returning unranked SQL rows when `.similar_to(...)` was requested), or if `Task` has no search binding. Concurrent edits to individual records never surface as spurious errors to a reader.

#### Scenario 3: Resized proof from memory, file, or another contributor; zero-storage baseline

Print shop author (no storage, no host):

```rust
use kor_media::{Image, thumbnail};

let proof: Image = thumbnail(&source_image, 640)?;
```

- What a zero-storage solution must learn: Only `Image` and `thumbnail` (pure synchronous Rust over borrowed pixels). It must not import `kor-data`, `kor-storage`, `App`, `Scope`, or an async executor.
- Independent retention or publication reaction later: When a host composes `Media` with `Storage` or `Data`, an independent contributor can subscribe to scoped outcome notifications without mutating `kor_media::thumbnail` or adding storage traits to `Image`.

### 2. Minimal dependency graph, rejected design, accepted trade-off, and falsifier

- Minimal dependency graph:
  - `kor` depends on `linqr` (`default-features = false`) only, with `unsafe_code = "forbid"` and `wasm32-unknown-unknown` portability.
  - Pillars (`kor-media`, `kor-data`, `kor-storage`, `kor-ai`) stay independent of one another; `kor-media` requires not even `kor` for pixel work.
  - Families (`kor-data-relational`, `kor-data-document`, `kor-data-vector`) depend on one pillar plus pure compilation (`linqr-store` without drivers).
  - Adapters depend on one family plus one native driver.
  - Contributors (`allocation`, `archive`, `search`, `poster`, `marketing`) compose through public pillar and `kor` extension points (`assemble`, `Scope`, public traits).
- Rejected design: Letting `Search` hydrate and return `Task` rows from its own index, or teaching `kor-data` about embeddings and vector similarity. Dual hydration splits row/column authority away from Data; teaching `kor-data` about embeddings violates Law 5 and Law 11.
- Deliberately accepted trade-off: Returning fewer than `K` rows when a top-`K` hit loses eligibility or changes its text between ranking and Data delivery, instead of holding a transaction across model inference or running unbounded refill loops.
- Specific evidence that would change our mind: Top-`K` starvation under shared indexes. If multiple tenants, branches, or selective predicates share one vector index and Search ranks globally before Data filters, Data delivery of the top 10 global winners can return 0 rows even when hundreds of valid open tasks exist. Pre-filtering or partition-scoped indexing is required whenever candidate generation is approximate or shared.

### 3. First-pass critique of the eleven founding laws

[Law 11](../../../VISION.md#low-cognitive-load-in-practice) ("Minimize the distance between intent and effect") is a useful corrective to Law 2 and Law 9. Law 9 encourages ambient extension where `todo.save().await?` stays unchanged while `Tenancy`, `Allocation`, `Partitioning`, `Archive`, and outcome observers attach through `Scope` and module assembly. Law 11 points out the corresponding danger: if hidden contributors alter transaction boundaries, latency, or failure semantics in ways the caller cannot predict, cognitive load climbs rapidly. Law 11 earns its place when used to remove unrequested guarantees, extra types, and duplicate configuration knobs.

## Pass 2: Source audit, empirical counterexamples, and architectural judgment

### 1. Verification scope and verdict

#### What we verified, inferred, and propose

- Verified by execution (in disposable directories under `target/`, cleaned up on exit, leaving tracked and untracked workspace files unchanged; toolchain `rustc 1.100.1 (20ddd0171 2026-11-25)` and `cargo 1.100.1` on Windows x86_64 with Docker Desktop):
  - Baseline `cargo test --locked -p kor-data --all-features`, `cargo test --locked --manifest-path poc/0/Cargo.toml -p p6-search`, and `cargo run --locked --manifest-path poc/0/Cargo.toml -p p6-search-app`.
  - Isolated copy with `git apply ../experiment/winner-delivery.patch`: `kor-data --all-features`, SQLite `p6-search`, and disposable PostgreSQL plus `pgvector` (`python -B scripts/check_postgres.py --vector cargo test --locked --manifest-path poc/0/Cargo.toml -p p6-search --features vector`).
  - Five new executable counterexample tests (`ce1` through `ce5`) against the patched snapshot, plus a compiled and tested prototype of our proposed `WithinSelection` and `Save: IntoFuture` fixes on both SQLite (up to `33,000` keys) and live PostgreSQL with `pgvector`.
  - `python -B scripts/check_docs.py` across the repository documentation graph (`0` issues).
- Omitted from execution: Live Ollama model inference (`--features semantic`), MongoDB replica-set tests, and `cargo +1.89.0` MSRV builds.
- Inferred from source inspection: Memory and CPU scaling of `poc/0/search` for large eligible populations (`O(N)` full-row materialization and SHA-256 hashing in [poc/0/search/src/lib.rs](../../../poc/0/search/src/lib.rs#L154-L173) and [poc/0/search/src/index.rs](../../../poc/0/search/src/index.rs#L62-L108)).
- Proposed: Five ranked refinements below, all expressible in safe stable Rust without adding crates or unsafe code.

#### Verdict: Can this direction scale in idiomatic stable Rust as unrelated contributors accumulate?

Yes, with two targeted course corrections before the experimental APIs harden into public pillar contracts.

The core bets in `677f2f8` hold up remarkably well under Rust's ownership and coherence rules. `kor` stays portable and `#![forbid(unsafe_code)]`; `linqr = "=0.4.2"` carries inspectable plans, policies, and column/row guards; `assemble` plus `context_from` ([core/kor/src/compose/assembly.rs](../../../core/kor/src/compose/assembly.rs#L1-L95)) bridges static build-time validation into receiver-only `Scope` reads; and third-party crates can extend queries and records with ordinary traits without privileged hooks.

The two places where unrelated contributors will collide if left uncorrected are:
1. Bypassing `Module::with` and `assemble` in favor of raw `AppBuilder::context` ([poc/0/search/app/src/main.rs](../../../poc/0/search/app/src/main.rs#L29-L36)), which makes contributors invisible to `app.explain()`, impossible to package for `kor::app!()` discovery, and prone to silent last-writer-wins shadowing.
2. Splitting bound LinqR selections into raw `(Records<T>, &Plan<T>)` parts at cross-pillar boundaries (`FindMany::within` in [winner-delivery.patch](winner-delivery.patch)), which breaks transaction enlistment, drops `Permit` (`Restricted`) compatibility, and bypasses relational snapshot batching.

### 2. Before and after: What changed our mind in Pass 2

1. Retiring `Tracked<T>` paid off far more than we predicted in Pass 1. In Pass 1 (Scenario 2), we still expected `Vec<Tracked<Task>>`. At `677f2f8`, [ownership.md](../../architecture/ownership.md) and [record.rs](../../../pillars/kor-data/src/record.rs#L76-L152) return plain `T` everywhere, and `.save(&self)` performs an idempotent create-or-replace by key (`Intent::Replace`). That single deletion removed wrapper ceremony across collections, views, serialization, and streaming pipelines.
2. Where the current design beats our Pass 1 Rust: Look back at our Pass 1 answer for Scenario 1's cross-store copy. We wrote an 8-line imperative `while let Some(page) = stream.next().await?` loop with manual page sizing and nested `Store::scope` error unwrapping. Compare that with the actual `677f2f8` call in [poc/0/streaming/tests/streaming.rs](../../../poc/0/streaming/tests/streaming.rs#L94-L103):

   ```rust
   let copied = Task::query(|t| t.done)
       .with(partition("2026-q4"))
       .save()
       .with(store("archive_warehouse"))
       .await?;
   ```

   Because entities are plain `T` and [WriteQuery](../../../pillars/kor-data/src/batch.rs#L100-L230) streams a pull-based `ReadRows` cursor straight into provider `Write::group` batches ([families/kor-data-relational/src/write/group.rs](../../../families/kor-data-relational/src/write/group.rs#L8-L52), bounded to 32 rows and `32_766 / columns` bind parameters on SQLite), the reader and writer never materialize the table in memory and still report exact `WriteFailure { completed, reason }` progress on mid-stream failure. That is strictly cleaner, safer, and lower cognitive load than our Pass 1 loop.
3. Most valuable idea to keep: Plain value entities (`T`) combined with lazy, operation-local scope refinements (`.with(store)` and `.with(partition(...))`) and static-to-scope assembly (`assemble` plus `context_from::<T>()`). An application author writes local domain types and verbs; operational routing composes around the future without infecting `T`'s fields or trait bounds.
4. Our Pass 1 top-`K` starvation falsifier did not fire on `p6-search`, for an instructive reason: `p6-search` does not perform top-`K` candidate generation in `pgvector`. Instead, [poc/0/search/src/lib.rs](../../../poc/0/search/src/lib.rs#L154-L173) loads every eligible row from Data first, hashes its text with SHA-256, and asks [poc/0/search/src/index.rs](../../../poc/0/search/src/index.rs#L74-L78) for distances to `allowed.len()` (100% of eligible digests). That avoids tenant starvation completely, at the cost of `O(N)` row reads and `O(N)` vector distance fetches on every search (see Finding 4).

### 3. Ranked findings by user impact

#### Finding 1 (Framework boundary, highest impact): `FindMany::within` gets the ownership split right, but `(Records<T>, &Plan<T>)` breaks inside transactions, drops `Permit`, allows source/plan mixing, and bypasses key batching

- Affected authors and expected effect:
  - Application and contributor authors expect `T::find_many(keys).within(...)` to work anywhere `T::find_many(keys)` and `T::query(...)` work: inside `kor_data::transaction(...)`, under a `linqr::guard::Permit`, and with large key sets on SQLite.
- Source evidence:
  - [winner-delivery.patch](winner-delivery.patch) adds `FindMany::within(self, source: Records<T>, plan: &linqr::Plan<T>)`, calling `let check = source.binding_check()?;` before `source.ask(&plan.query(filter.test()).all()).await?`.
  - [pillars/kor-data/src/rows.rs](../../../pillars/kor-data/src/rows.rs#L11-L32) defines `Records::binding_check` in terms of `rows::selected::<T>()`, which unconditionally fails whenever a transaction is active:

    ```rust
    if crate::provider::in_transaction() {
        return Err(Error::SplitTransaction);
    }
    ```

    That guard exists because `ReadRows::rows()` opens an un-enlisted SQLite/PostgreSQL streaming cursor ([families/kor-data-relational/src/execute.rs](../../../families/kor-data-relational/src/execute.rs#L73-L81)). Ordinary reads (`source.ask(...)`) and `T::find_many(...)` enlist cleanly in the transaction worker.
  - Because `within` leaves `source.keys` empty and calls `source.ask(...)`, [pillars/kor-data/src/record.rs](../../../pillars/kor-data/src/record.rs#L258-L262) dispatches to `Read::read` instead of `Read::read_many` ([families/kor-data-relational/src/execute.rs](../../../families/kor-data-relational/src/execute.rs#L115-L150)), bypassing `keys_per_query` snapshot chunking.
  - Because `within` takes `Records<T>` specifically, `Todo::records().under(&permit).query(|t| !t.done)` (`Query<Restricted<'g, Records<Todo>>>`) cannot use `within` or `Similar::similar_to` ([poc/0/search/src/lib.rs](../../../poc/0/search/src/lib.rs#L121-L127)).
- Verified counterexamples (all three reproduced and passed as tests in our isolated patched copy):
  1. `ce1` (Spurious `SplitTransaction` and empty-input inconsistency): Inside a single-store `kor_data::transaction(async { ... })` on SQLite, `Todo::find_many([id(2), id(1)]).await` returns `Ok(...)`, `Todo::find_many(Vec::<TodoId>::new()).within(source.clone(), &plan).await` returns `Ok([])` (skipping `binding_check()` entirely), and `Todo::find_many([id(2), id(1)]).within(source, &plan).await` fails with `Err(kor_data::Error::SplitTransaction)`.
  2. `ce2` (Silent `source`/`plan` mixing): Because callers must call `let (source, plan) = query.into_parts()`, passing an unsealed `Todo::records()` alongside a `plan` extracted from `Todo::records().seal(&hide_secret).query(|t| !t.done)` compiles cleanly and returns the sealed `"secret"` record.
  3. `ce3` (SQLite `32,766` bind-parameter failure): With `33,000` keys on SQLite, `Todo::find_many(keys.clone()).await` succeeds by chunking inside one `Operation::Snapshot`, while `Todo::find_many(keys).within(source, &plan).await` fails at runtime with `DataError::Provider(_)` (`too many SQL variables`).
- Comparing the smallest viable alternatives (and why "no new Data API" fails):
  - *Alternative A (Zero new Data API; Search runs `query.query(any_key.test()).all()`):* Fails for two concrete reasons. First, `FindMany` privately owns `KeyArg` scalar encoding (`lookup::Encoded`), composite-key validation, duplicate cloning (`T::duplicate()`), and `None` gap alignment (`FindMany::arrange` in [pillars/kor-data/src/record/lookup.rs](../../../pillars/kor-data/src/record/lookup.rs#L17-L78)); re-implementing that in `search` duplicates Data logic. Second, `query.query(...).all()` still bypasses `Read::read_many` parameter chunking (`ce3`).
  - *Alternative B (`winner-delivery.patch` as written: `within(source: Records<T>, plan: &Plan<T>)`):* 18 lines, right conceptual boundary, but suffers from `ce1`, `ce2`, `ce3`, and `Permit` exclusion.
  - *Alternative C (Recommended, compiler- and pgvector-verified in our isolated copy):* Keep `Query<S>` intact as the single bound selection via a sealed `WithinSelection<'a, T>` trait, check route stability without rejecting `in_transaction()`, and add a 4-line `Selection::filter_keys` hook so `read_many` chunks `> keys_per_query` keys while preserving the caller's base plan and `.take(...)` / `.skip(...)` window.
- Concrete application call and contributor bounds (verified on `rustc 1.100.1`):

  ```rust
  // Application or contributor call: no `.into_parts()`, works inside `transaction(...)`,
  // works on both `Query<Records<T>>` and `Query<Restricted<'g, Records<T>>>` (`Permit`).
  let guarded = Todo::find_many([id(1), id(3)])
      .within(Todo::records().under(&permit).query(|t| !t.done).take(10))
      .await?;
  ```

  ```rust
  // In `pillars/kor-data/src/record/lookup.rs`:
  impl<T: Record> FindMany<T> {
      #[cfg(feature = "store")]
      pub async fn within<'a, S: WithinSelection<'a, T>>(
          self,
          selection: S,
      ) -> Result<Answer<T>, S::Error> {
          let keys = self.filters().map_err(S::from_data_error)?;
          let rows = selection.reopen(keys).await?;
          self.arrange(rows).map_err(S::from_data_error)
      }
  }

  pub trait WithinSelection<'a, T: Record>: private::Sealed {
      type Error;
      fn from_data_error(error: Error) -> Self::Error;
      fn reopen(self, keys: Box<[Rule<T>]>) -> BoxFuture<'a, Result<Vec<T>, Self::Error>>;
  }
  ```

  Note on lifetimes: `impl<'a, T: Record> WithinSelection<'a, T> for Query<Records<T>>` must be parametric over `'a` (rather than pinned to `'static`) so higher-ranked `Send` bounds check cleanly when `.within(...)` is awaited inside `kor_data::transaction(async { ... })`. For `Query<Restricted<'g, Records<T>>>`, `'a` binds naturally to the permit lifetime `'g`, returning `Result<Answer<T>, GuardedError<Error>>` and validating `self.take(0).all().await?` even when `keys` is empty so a forbidden column in the selection never slips past `Permit`.
  *(Upstream LinqR note: because `linqr::Query<S>` does not currently implement `Clone` when `S: Clone`, a contributor like `search` that executes the same selection twice still calls `into_parts()` internally unless `WithinSelection` also covers `(Records<T>, &Plan<T>)` or `linqr::Query<S: Clone>` derives `Clone`. Implementing `Clone` for `linqr::Query<S: Clone, Out, Mode>` in LinqR eliminates `into_parts()` for two-phase contributors as well.)*
- Falsifiable acceptance test: Run `Todo::find_many([id(3), id(2)]).within(Todo::query(|t| !t.done)).await` inside `kor_data::transaction(...)`, run `Todo::find_many([id(1), id(3)]).within(Todo::records().under(&permit).query(|t| !t.done)).await`, and run `Todo::find_many(1..=33_000).within(Todo::records().seal(&rule).order_by(|t| t.id).take(1)).await` on SQLite. All three must succeed while preserving seals, permits, and the 1-row window.

#### Finding 2 (Meta-framework composition, high impact): Raw `AppBuilder::context` creates a shadow composition system alongside `Module::with` and `assemble`, and explicit `App::builder()` lacks adapter parity with `kor::app!(using = [...])`

- Affected authors and expected effect:
  - Framework contributors and operators expect `app.explain()` and `app.capabilities()` to report every active contributor, expect duplicate conflicting bindings for the same model to fail `app.build()`, and expect `App::builder()` and `kor::app!()` to share one composition path ([CONTRIBUTING.md](../../../CONTRIBUTING.md#L48-L50)).
- Source evidence:
  - [poc/0/search/app/src/main.rs](../../../poc/0/search/app/src/main.rs#L29-L36) configures search exclusively via `.context(search::text(...)).context(engine).context(search::index::indexed(...))`.
  - [core/kor/src/scope.rs](../../../core/kor/src/scope.rs#L261-L276) and [#L365-L380](../../../core/kor/src/scope.rs#L365-L380) store `.context(...)` values straight into `Module::facts: Vec<Fact>`, bypassing `Catalog` ([core/kor/src/compose/assembly.rs](../../../core/kor/src/compose/assembly.rs#L1-L65)). When two facts share a Rust type, `facts.iter().rev().find_map(...)` silently returns whichever was pushed last.
  - Meanwhile, for direct database adapters, [core/kor-macros/src/discovery.rs](../../../core/kor-macros/src/discovery.rs#L78-L86) and [#L133-L160](../../../core/kor-macros/src/discovery.rs#L133-L160) discover Cargo dependencies matching `kor-*` / `*-kor-*` and emit `setup.accept(&contributor)` before `Module::from(contributor)`. An explicit embedder using `App::builder()` ([poc/0/databases/tests/providers.rs](../../../poc/0/databases/tests/providers.rs#L38-L52)) must manually instantiate each adapter, call `model.accept(&adapter)` for every `(Model, Adapter)` pair (`M * A` calls), wrap each adapter in `Module::from(...)`, and call `model.install(builder)`. Also, a third-party adapter crate whose Cargo name omits `kor` (such as `acme-turso`) is silently ignored by `kor::app!()`.
- Verified counterexample (`ce4`, reproduced in our isolated copy):
  - Calling `.context(search::text(|t: &Todo| &t.title)).context(search::text(|_: &Todo| "shadowed_constant"))` returns `Ok(app)` from `.build()?`, produces zero `search::*` entries in `app.capabilities()`, and silently ranks every `Todo` by `"shadowed_constant"` at runtime.
- Why a naive unification fails, and the smallest viable Rust fix:
  - *Why `assemble` alone cannot bind `Model<T>` to `Adapter<D>` dynamically:* Rust has no runtime generic monomorphization. Instantiating `bind::<T, D>` ([pillars/kor-data/src/databases.rs](../../../pillars/kor-data/src/databases.rs#L565-L580)) requires concrete `T: Entity` and concrete `D: DatabaseProvider` to meet in the same generic call before type erasure. That is a genuine language constraint, and `Offer<T>` handles it without linker tricks or `unsafe`.
  - *Fix 1 (For contributors like `search`, `Retention`, `Rules`):* Reserve `AppBuilder::context` for ambient runtime tokens (clocks, test overrides) and route contributor declarations through `Module::with` + `assemble` + `context_from::<BoundText<T>>()`, exactly as [pillars/kor-data/src/retention.rs](../../../pillars/kor-data/src/retention.rs#L39-L51) already does! That gives `search` duplicate-registration refusal at `build()`, full visibility in `app.capabilities().query(|c| c.context)`, and `Module` packaging.
  - *Fix 2 (For explicit `App::builder()` hosts with multiple models and adapters):* Add a small `Adapters` tuple/builder in `kor_data` (`let adapters = kor_data::adapters((kor_data_sqlite::module(), kor_data_postgres::module()));`) that implements `Offer<T>` for tuples of `Adapter<D>` and converts into `Module`, or `app.manage_with::<(Todo, Reminder), _>((sqlite, postgres))`, collapsing `M * A` imperative `.accept(...)` lines into one typed expression without macros.
- Falsifiable acceptance test: Registering two `search::text::<Todo>(...)` contributions in one host must fail `app.build()` with a conflict error naming both call-site `Location`s, and `app.capabilities()` must list the assembled search binding when one is installed.

#### Finding 3 (Domain write semantics after `Tracked<T>`, high impact): Conditional writes have no non-transactional primitive, while `.delete()` and `.save()` disagree on stale in-memory copies

- Affected authors and expected effect:
  - An application author or background worker loads `let mut item = Item::require(id).await?;`, computes a new field outside any database lock (for example, an HTTP call, AI summary, or image resize), and wants to save only if a watched field or version token still holds, without locking the database during computation.
- Source evidence:
  - Retiring `Tracked<T>` simplified [pillars/kor-data/src/record.rs](../../../pillars/kor-data/src/record.rs#L133-L143): `.save(&self)` is now an unconditional key replacement (`ON CONFLICT DO UPDATE` in [families/kor-data-relational/src/write.rs](../../../families/kor-data-relational/src/write.rs#L275-L320)).
  - Note what we verified in [families/kor-data-relational/src/write.rs](../../../families/kor-data-relational/src/write.rs#L206-L274): the hidden `__kor_revision` SQL column is *not* dead weight left behind by `Tracked<T>`; [poc/0/search/tests/maintenance.rs](../../../poc/0/search/tests/maintenance.rs#L114-L117) and [pillars/kor-data/src/reaction.rs](../../../pillars/kor-data/src/reaction.rs#L52-L57) rely on `__kor_revision` and high-water retirement seeds (`contract::locked`, `contract::retire`) so transactional outbox jobs order monotonically across delete-and-recreate of the same key.
  - However, look at the asymmetry between `.save()` and `.delete()` in [families/kor-data-relational/src/write.rs](../../../families/kor-data-relational/src/write.rs#L321-L351): `Delete`, `Archive`, and `Restore` compare *every* column of the passed `T` against storage (`IS NOT DISTINCT FROM`) and fail with `Error::UnsavedChanges` if any column changed concurrently, whereas `.save()` overwrites every column unconditionally!
  - Because `.save()` has no conditional guard, [poc/0/previews/src/lib.rs](../../../poc/0/previews/src/lib.rs#L47-L58) must open an explicit `SERIALIZABLE` / `BEGIN IMMEDIATE` `kor_data::transaction(async { ... })` (which spawns or uses a dedicated `kor-sql` thread in [families/kor-data-relational/src/transaction.rs](../../../families/kor-data-relational/src/transaction.rs#L113-L128)), re-read the row, check `file.content.version() != self.source.version()`, and save.
- Counterexample:
  - Worker A loads `Attachment { id: 1, caption: "Draft", preview: None, content: v1 }`, renders a thumbnail outside the lock, then enters `previews`'s transaction: inside the transaction it re-reads `Attachment`, copies `file.preview = Some(rendered)`, and calls `file.save()`. That works only because `previews` remembered to re-read `file` inside `transaction(...)`. Any ordinary author who writes:

    ```rust
    let mut ticket = Ticket::require(id).await?;
    ticket.summary = summarize(&ticket.body).await?;
    ticket.save().await?;
    ```

    silently clobbers a concurrent `ticket.assignee` or `ticket.stage` update made while `summarize` ran, yet if they called `ticket.delete().await?` on the same stale struct, Data would protect the concurrent edit with `Error::UnsavedChanges`!
- Smallest viable alternative (Law 6 and Law 11):
  - Do *not* reintroduce `Tracked<T>`. Plain `T` is too valuable to lose.
  - Instead, let `Save<T>` accept an optional LinqR `Rule<T>` precondition on the stored row (`Save::when`):

    ```rust
    // Application author: one round-trip conditional write, no interactive transaction thread,
    // and the author chooses whether to guard a domain revision, timestamp, stage, or content version.
    ticket
        .save()
        .when(Ticket::rule(|t| t.stage == Stage::Open && t.updated_at == observed_at))
        .await?;
    ```

  - Both SQL (`WHERE ...` on `UPDATE`, refusing `INSERT` when a prior-row condition is required, returning `Error::Conflict` on 0 affected rows) and MongoDB (`replaceOne` filter) already compile `Rule<T>` predicates natively through `linqr-store`! That turns semantic concurrency into one composable method on `Save<T>` using LinqR's existing `Rule<T>` vocabulary, with zero entity metadata fields imposed on apps that just want `.save()`.
- Falsifiable acceptance test: Two concurrent tasks load `Ticket` (`stage == Open`); Task 1 transitions `stage = Closed` and saves; Task 2 sets `summary` and calls `ticket.save().when(Ticket::rule(|t| t.stage == Stage::Open)).await` and receives `Err(Refused { proposal, reason: Error::Conflict })` while `stage == Closed` remains intact in SQLite, PostgreSQL, and MongoDB.

#### Finding 4 (Search contributor vs ADR-024, medium-high impact): Distinguish three `p6-search` prototype shortcuts from the permanent `ADR-024` architecture

- Affected authors and expected effect:
  - Teams adopting `ADR-024` on tables with `10_000+` rows or `Blob` columns, or using `Permit` row/column guards, need predictable memory/I/O cost and one unified security model.
- Source evidence and verified behavior (example limitations vs framework design):
  1. *Duplicate grant mechanism (example flaw):* [poc/0/search/src/lib.rs](../../../poc/0/search/src/lib.rs#L31-L42) invents `Text::under(|a: &Audience| Task::rule(...))` because `Similar<T>` is implemented only for `Query<Records<T>>` ([#L124](../../../poc/0/search/src/lib.rs#L124)). That forces applications to maintain parallel security rules for Data (`Permit`) and Search (`Text::under`), and `Text::under` cannot enforce `Permit`'s column-level filter/read guards. Once `WithinSelection` (Finding 1) supports `Query<Restricted<'g, Records<T>>>`, `Similar<T>` can be generic over `S` (`Records<T>` and `Restricted<'g, Records<T>>`) so callers write `Todo::records().under(&permit).query(|t| !t.done).similar_to("Air travel").take(10).await?`.
  2. *Full-row first read and content-hash lookup vs top-K retrieval (documented prototype boundary, easy to misread):* [poc/0/search/src/lib.rs](../../../poc/0/search/src/lib.rs#L154-L173) decodes every eligible `T` (all columns) into a `Vec<T>`, clones every string, and [poc/0/search/src/index.rs](../../../poc/0/search/src/index.rs#L74-L78) passes all `N` SHA-256 UUIDs (`take = allowed.len()`) to `pgvector`, sorting all `N` floats in Rust. That makes `index.rs` a persistent embedding-distance cache, not sublinear ANN retrieval. Even before building record-key ANN pushdown, switching `search::text` from an opaque `fn(&T) -> &str` to a typed LinqR field selector (`search::field(|t| t.title)`) lets the first read execute `select(|t| (t.id, t.title))` (`8 KiB` vs `4 MiB` in [delivery.md](../semantic-search/delivery.md)), avoiding full-struct decoding and `Blob` handle binding on non-winning rows.
  3. *Failure-path vector persistence leak (`ce5`, verified in our isolated copy):* In [winner-delivery.patch](winner-delivery.patch), when `Ranking::compare` returns `Err(error)`, `Ranked::take` still re-reads the entire table (`let fresh = read().await?`) to mask errors on concurrently revoked inputs behind `Error::Changed`. Yet in [poc/0/search/src/index.rs](../../../poc/0/search/src/index.rs#L92-L103), `inputs` is iterated in `BTreeMap<Uuid, &String>` (SHA-256) order, calling `index.put(&space, tenant, id, vector).await` immediately on each cache miss. Our test `ce5` proved that when entry 0 embeds and entry 1 pauses while entry 0's record is deleted and entry 1 then refuses, `Ranked::take` returns `Err(Error::Changed)` while entry 0's vector remains durably persisted in the vector index. Buffering new `(id, vector)` writes in `index.rs` until all missing inputs embed (or checking whether `kor_ai::Error` can ever echo input text, since `kor_ai::Error` is currently a fieldless enum!) eliminates both the leak and potentially the entire second full-table read on failure.
- Falsifiable acceptance test: Run `ce5` (`SpyIndex` with two unindexed records where the second `embed` fails after the first record is deleted); `SpyIndex` must contain `0` newly persisted points when `take` aborts with `Error::Changed`, or `index.rs` must document explicitly that cache population occurs per-input as soon as read 1 authorized it (and drop the failure-path full-table re-read).

#### Finding 5 (Idiomatic Rust subtraction, medium impact): Delete `Save<T>`'s panicking `Future` state machine via `IntoFuture`, and replace `prefix(u16, ...)` magic priorities

- Affected authors and expected effect:
  - Contributor and application authors get compile-time prevention of post-poll `.with(...)` misuse instead of a runtime panic, and third-party naming contributors do not have to coordinate arbitrary `u16` magic constants that permanently determine SQL table names.
- Source evidence:
  - *`Save<T>` panicking `Future`:* [pillars/kor-data/src/operation.rs](../../../pillars/kor-data/src/operation.rs) stores `pending: Option<(T, Intent, Choices)>` and `running: Option<BoxFuture<...>>`, implementing `Future` directly and panicking in `Save::with` (`self.pending.expect("choose a destination before polling")`). By contrast, `FindMany` ([lookup.rs](../../../pillars/kor-data/src/record/lookup.rs#L99)), `WriteMany` ([batch.rs](../../../pillars/kor-data/src/batch.rs#L338)), and `Transaction` ([transaction.rs](../../../pillars/kor-data/src/transaction.rs#L172)) all implement `IntoFuture`, which consumes `self` on `.await` and makes post-poll configuration unrepresentable!
  - *Why `Save<T>: IntoFuture` failed when tried naively, and the 1-line root cause we verified:* `App::scope` ([core/kor/src/scope.rs](../../../core/kor/src/scope.rs#L431)) and `Store::scope` ([pillars/kor-data/src/route.rs](../../../pillars/kor-data/src/route.rs#L30)) already accept `F: IntoFuture`, **except** `PartitionScope::scope` ([pillars/kor-data/src/container.rs](../../../pillars/kor-data/src/container.rs#L54)), which accidentally bounded `F: Future`! Changing `PartitionScope::scope` to `F: IntoFuture` allowed us to convert `Save<T>` to `IntoFuture` in our isolated copy, deleting both `Option`s, `impl Unpin`, and both `.expect(...)` panics while passing all `kor-data` and `p6-search` suites.
  - *Magic `u16` resource-name priorities:* [ADR-019](../../architecture/contribution.md) explicitly declined *"a generic priority or particle system"*, yet [pillars/kor-data/src/resource.rs](../../../pillars/kor-data/src/resource.rs#L44-L84) exposes `pub fn prefix<T>(priority: u16, ...)` and `pub fn suffix<T>(priority: u16, ...)`, leading examples to scatter arbitrary numbers (`prefix(999, Allocation::prefix)` in [poc/0/allocation/src/lib.rs](../../../poc/0/allocation/src/lib.rs#L28) and `prefix(10, ...)` in [poc/0/search/tests/index.rs](../../../poc/0/search/tests/index.rs#L95)). Because `ResolvedName::render` bakes the resulting order directly into physical SQL table and pgvector index names (`east_story`, `__kor_vector_semantic_1_east_story`), two independent ecosystem crates picking `100` and `50` create an implicit, brittle physical schema contract. Semantic slots (for example, `Owner` / `Tenant` ahead of `Scope` / `Edition`, or explicit host tuple ordering when >1 custom prefix is installed) express intent directly without magic integers.
- Falsifiable acceptance test: Change `PartitionScope::scope` to `F: IntoFuture` and `Save<T>` to `IntoFuture`; verify `partition("archive").scope(todo.save())` compiles and passes, and verify a `compile_fail` doctest showing that `Save::with` cannot even be called once `IntoFuture::into_future` has consumed `Save<T>`.

### 4. Rust language and systems judgment across the boundaries encountered

- Coherence and foreign-wrapper dispatch: Because `Restricted<'g, Records<T>>` is a foreign struct (defined in `linqr`) wrapping a local struct (`Records<T>`), `Records`'s `LinqSource::Family = Managed` ([pillars/kor-data/src/query.rs](../../../pillars/kor-data/src/query.rs#L53-L134)) cleanly satisfies Rust's orphan rules for `impl Answer<Restricted<'g, Records<T>>, Question<T, K>, Managed> for ()`. Using a local family marker type to unlock trait implementations over foreign security wrappers is idiomatic, zero-cost Rust.
- GATs vs object-safe provider erasure: `DatabaseProvider` uses a GAT (`type Binding<T: Entity>: Read<T> + Write<T>` in [pillars/kor-data/src/databases.rs](../../../pillars/kor-data/src/databases.rs#L71-L96)) and RPITIT (`async fn provision<T>`), keeping provider implementations clean and unboxed, while `Model<T>` erases each bound `(T, D)` pair once into `Arc<Source<T>>` (`Arc<dyn Read<T>>` and `Arc<dyn Write<T>>`). That places the `dyn` boundary at the exact point where `T` is known and `D` varies, avoiding per-row dynamic dispatch inside query compilation.
- Higher-ranked lifetimes and Rust 2024 `use<...>` capture: `Engine` ([poc/0/search/src/engine.rs](../../../poc/0/search/src/engine.rs#L14)) and `Ranking` ([poc/0/search/src/lib.rs](../../../poc/0/search/src/lib.rs#L73)) use `Box<dyn for<'a> Fn(&'a str) -> Pin<Box<dyn Future<...> + Send + 'a>> + Send + Sync>`, which cleanly decouples model dimensionality (`const N: usize` checked at `using::<N>(model)`) from callers (`Scope::get::<Engine>()` needs no const generic `N`!). Watch out for Rust 2024's precise capture syntax (`+ use<T>`) on helper functions returning closures (as we hit in `route_check`): borrowing an argument inside the function body before returning an owned `move ||` closure still requires copying Copy fields (`let rows = source.rows;`) before the closure so `rustc` does not see `&source` captured (`E0700`).
- Thread-local `Scope` and cancellation across polls: `Scoped::poll` ([core/kor/src/scope.rs](../../../core/kor/src/scope.rs#L495-L542)) enters `CURRENT` via a panic-safe `Restore` drop guard for the exact duration of each synchronous `.poll(cx)` call and carries `Arc<Frame>` inside the future, so work-stealing multi-threaded executors (`tokio`) can migrate tasks across OS threads between `.await` points safely. Even better is [families/kor-data-relational/src/transaction.rs](../../../families/kor-data-relational/src/transaction.rs#L86-L163): if an async caller spawns or `select!`s two futures inside one `kor_data::transaction(...)` and drops one mid-flight, `Pending::drop` sets `state.closed = true` (`state.closed |= !self.received`), preventing a partially applied transaction from ever committing! One scaling detail to watch: `Owner::start` spawns a fresh OS thread (`std::thread::Builder::new().name("kor-sql")`) per transaction; under thousands of concurrent short Postgres transactions, a bounded dedicated session worker pool will eventually be cheaper than per-transaction OS thread creation, though avoiding shared blocking-pool deadlock is the right correctness choice for Prelude.
- Allocation and I/O costs: In `core/kor/src/scope.rs` ([#L261-L275](../../../core/kor/src/scope.rs#L261-L275)), `Scope::get::<T>()` linearly scans `frame.facts: Vec<Fact>` from the back. Measured impact today is negligible (`< 15` facts per frame), so keeping `Vec<Fact>` with `Arc::make_mut` copy-on-narrow is cheaper than a `HashMap<TypeId, Fact>` clone on every `.with(...)`. By contrast, the material I/O cost we observed is `p6-search`'s full-table `Vec<T>` read on cold and warm searches alike (Finding 4).

### 5. Unfamiliar contributor stress test: An idempotent external-effect settlement contributor (`kor-settlement`)

To test what independent authors can build after the supplied examples disappear, consider a third-party payment or webhook settlement crate (`kor-settlement`) that charges an external gateway (such as Stripe) once when an `Order` enters `OrderStage::Approved`, and records the gateway receipt back onto `Order`.

What composes cleanly today with zero changes to `kor`:
- The application declares a plain `#[entity] pub struct Order { pub id: Id<Self>, pub cents: i64, pub stage: OrderStage, pub receipt: Option<String> }` with no payment imports.
- `kor-settlement` defines a typed `Gateway` role, reads an operator-supplied `IdempotencySalt` setting via `Setting<String>`, observes committed writes via `kor_data::Outcomes`, and runs the HTTP charge completely outside any database transaction.

Two concrete framework gaps this unfamiliar contributor exposes:
1. Durable `Reaction<T>` cannot yet be contributed through `manage::<T>()` or `Module::with`: Look at [poc/0/search/tests/maintenance.rs](../../../poc/0/search/tests/maintenance.rs#L65): `db.table::<Todo>()?.with(while_matching("warm", Todo::pending()))?` is a method on `kor_data_relational::Table<T>`, *not* an `assemble`-collected contribution on `kor_data`! If the host uses `Database::new("postgres", ...)` ([ADR-020](../../architecture/operations.md)) instead of constructing low-level `Table<Todo>` handles by hand, an independent contributor crate has no public way to contribute `on_enter("settle", Order::approved())` to `Order`! Promoting `Reaction<T>` to an `assemble`-collected Data contribution (just like `Retention<T>` and `Policy<T>`) closes that seam immediately.
2. Conditional state transition on completion: After the Stripe call returns `receipt_id`, two workers (a live `Outcomes` listener and a restart recovery sweep) may race to write `order.stage = Settled`. With Finding 3's `order.save().when(Order::rule(|o| o.stage == OrderStage::Approved)).await?`, the settlement contributor finishes in one atomic conditional `UPDATE` without opening an interactive transaction thread or adding a version column to `Order`.

### 6. What to delete first, hard-to-reverse decisions, next experiments, and maintainer questions

#### What we would delete or simplify first

1. Delete `Save<T>`'s `Option`/`Future` state machine and runtime `.expect(...)` panics ([pillars/kor-data/src/operation.rs](../../../pillars/kor-data/src/operation.rs)) by changing `PartitionScope::scope` ([container.rs](../../../pillars/kor-data/src/container.rs#L54)) to `F: IntoFuture` and implementing `IntoFuture` for `Save<T>`.
2. Delete `search::Text::under` ([poc/0/search/src/lib.rs](../../../poc/0/search/src/lib.rs#L31-L42)) once `WithinSelection` and `Similar` accept `Query<Restricted<'g, Records<T>>>` (`Permit`), removing a duplicate row-only security mechanism.
3. Delete raw `.context(...)` setup from contributor examples ([poc/0/search/app/src/main.rs](../../../poc/0/search/app/src/main.rs#L29-L36)) in favor of `Module::with` + `assemble` + `context_from` so every contributor participates in `app.explain()` and conflict checking.

#### Hard-to-reverse decisions (settle before 0.1)

1. Physical SQL/document/vector naming grammar ([pillars/kor-data/src/resource.rs](../../../pillars/kor-data/src/resource.rs#L113-L148) and [poc/0/search/src/index.rs](../../../poc/0/search/src/index.rs#L40-L60)): Once users persist data in tables named `<prefix>_<model>_<partition>__<suffix>` or vector digests seeded with SHA-256 namespace framing, changing priority order or separator rules requires physical data migration. Replace `u16` priority numbers before external crates depend on them.
2. Public signature of `FindMany::within`: Shipping `within(source: Records<T>, plan: &Plan<T>)` bakes `into_parts()` disassembly and `Records<T>`-only bounds into callers; shipping `within(selection)` (`WithinSelection`) keeps `Query<S>` intact and extends cleanly to `Restricted<'g, Records<T>>`.
3. `Save<T>` vs `.delete()` concurrency asymmetry: Decide explicitly whether `.delete()` keeping full-row `Error::UnsavedChanges` while `.save()` performs unconditional key replacement is intentional (because deletion is destructive) or whether conditional writes should be uniform and opt-in via `.when(rule)`.

#### Ordered next-experiment list

1. Adopt `FindMany::within(selection)` via `WithinSelection<'a, T>` plus `Selection::filter_keys` in `kor-data` and `kor-data-relational`, adding our `ce1` (transaction), `Permit` (`Restricted`), and `ce3` (`33,000`-key SQLite batching) tests alongside `winner-delivery.patch`.
2. Switch `PartitionScope::scope` (and `Scope::carry` if appropriate, or keep `carry` low-level and `scope` on `IntoFuture`) to `F: IntoFuture` and simplify `Save<T>` to `IntoFuture`.
3. Convert `p6-search` registration from `.context(...)` to a real `kor::Module` using `assemble` + `context_from`, generalize `Similar` over `Records<T>` and `Restricted<'g, Records<T>>`, and buffer `index.put` writes until batch inference succeeds (`ce5`).
4. Prototype `Save::when(self, condition: Rule<T>) -> Self` across `kor-data-relational` and `kor-data-document`, and test whether `poc/0/previews` can drop its interactive `transaction(...)` wrapper in favor of one conditional save.
5. Make `Reaction<T>` an `assemble`-collected Data contribution so `Database::new(...)` hosts and third-party modules can declare durable outbox obligations without raw `Table<T>` handles.

#### Four decisions for the maintainer

1. Single bound selection for `within`: Do you want `FindMany::within` to take a single bound query (`todo_ids.within(query)` supporting both `Query<Records<T>>` and `Query<Restricted<'g, Records<T>>>`), and should we add `impl<S: Clone, Out, Mode> Clone for Query<S, Out, Mode>` in `linqr` `0.4.3` so two-phase contributors like `search` never need `into_parts()` either?
2. Opt-in conditional saves without `Tracked<T>`: Should `Save<T>` gain `.when(Rule<T>)` as KoR's standard non-transactional optimistic concurrency primitive (keeping plain `T` and unconditional `.save()` as the zero-ceremony default), and should `.delete()` retain its current full-row `UnsavedChanges` check or align with `.save()`?
3. Contributor registration discipline: Should we establish a rule in `AGENTS.md` that library contributors register static declarations via `Module::with` + `assemble` + `context_from` (so `app.explain()` and duplicate detection always see them), reserving `AppBuilder::context` / `Scoped::with` for per-host runtime values and per-request overrides?
4. Resource naming slots vs `u16` priorities: Before third-party contributors ship physical schemas, should we replace `prefix(priority: u16, ...)` / `suffix(priority: u16, ...)` with named structural slots (or explicit host ordering when multiple custom prefixes coexist) so physical table names never depend on magic numbers across unrelated crates?
