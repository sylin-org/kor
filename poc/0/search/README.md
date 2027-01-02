# Rank a selection by meaning

[ADR-024](../../../docs/architecture/semantic-search.md) · [Results and limits](../../../docs/study/semantic-search/README.md) · [Runnable app](app/src/main.rs)

```rust
use search::Similar;

let hits = Todo::query(|t| !t.done)
    .similar_to("Air travel")
    .take(1)
    .await?;
```

`p6-search` is an independent prototype crate. The [app](app/Cargo.toml) imports it as `search`. The original [Todo](../domain/src/lib.rs) has no search fields or hooks. The app selects the only text it allows this model to receive.

```rust
let app = search::install::<Todo>(app)
    .with(search::text::<Todo>(|t| t.title))
    .with(search::using::<384>(model).memoize(16));
```

Install once per searchable model. The host assembles the declarations during `build()` and reports conflicting declarations with their locations. An engine can serve several models. Choose a separate scoped engine when the audience or reuse boundary changes.

Only opt in for selections that may be fully materialized and processed by the chosen model. Apply the caller's permit to the source. The [ranking check](tests/selection.rs) requires permission to sort on every field in the text expression before inference. A presentation mask can leave a typed value readable while forbidding ordering by it. Data checks the original restrictions and the caller's predicate on both reads.

```rust
use linqr::Under;

let hits = Todo::records().under(&permit)
    .query(|t| !t.done)
    .similar_to("Air travel")
    .take(1)
    .await?;
```

A static row rule cannot observe a login change. A guard can also check the current session when the permit is used. See the [delivery races](tests/delivery.rs). Search reads just the ordered key components and chosen text before inference. The caller needs permission to project and rank those fields. Delivering a winner also needs permission to filter on its key and read the whole record. The [composite-key test](tests/selection.rs) gives the losing record an undecodable body. Only the winner needs a readable body.

## Try the three configurations

Run from the repository root. The first command creates a disposable SQLite database and prints all three open tasks. No model is needed.

```sh
cargo run --locked --manifest-path poc/0/Cargo.toml -p p6-search-app
```

The second uses a trusted local Ollama service with `all-minilm:latest` already installed. Set `KOR_TEST_OLLAMA_PORT` to change the loopback port. The question exactly matches a completed task. Only open tasks may compete.

```sh
cargo run --locked --manifest-path poc/0/Cargo.toml -p p6-search-app --features semantic
```

For the third, set `KOR_TEST_EMBEDDING_PROFILE` to an immutable identifier for the installed weights and preparation recipe. The helper starts a disposable PostgreSQL service with pgvector. Records stay in SQLite. This option permits creation of vector storage and persistence of inputs as vectors and content identifiers.

```sh
python -B scripts/check_postgres.py --vector cargo run --locked --manifest-path poc/0/Cargo.toml -p p6-search-app --features indexed
```

## What the call costs

* Search implements `Similar` for whole managed LinqR queries with ordered record keys. It compares all eligible inputs by Euclidean distance and breaks ties by ascending key. The limit controls output. It provides no inference or memory budget. No approximate retrieval, paging or automatic fallback is implied.
* Zero limit does no work. An empty selection does no inference. After ranking, `get(winners).mapped().within(selection)` delivers current rows in score order. Winner keys apply after the original window. A missing, newly ineligible or edited input leaves a gap. There is no refill. An edited loser or closer arrival does not by itself invalidate a winner.
* Search holds no transaction across model calls. It checks the route and model on resumption. If ranking fails, it rechecks every eligible input before disclosing a potentially content-dependent error. An unconfirmed failure can produce `Error::Changed`.
* `memoize` keeps successful exact inputs and vectors within that engine, bounded by entry count. Use one engine per authorized reuse boundary. Concurrent misses may overlap. Revocation cannot recall text already submitted or erase retained points.
* An optional [index](src/index.rs) can reuse points after restart. It assumes a trusted, dedicated namespace, a stable store assignment and truthful profile versions. New points stay in memory until every miss has a valid embedding. A subsequent index write failure may leave some points stored. A malformed index fails the request.
* The vector layout and content identifiers changed with the removal of the legacy tenant coordinate. Use a fresh space or explicitly rebuild authorized points. The example index has no automatic purge. Omit it for data that must not persist.

## Verify without a model

```sh
cargo test --locked --manifest-path poc/0/Cargo.toml -p p6-search
python -B scripts/check_postgres.py --vector cargo test --locked --manifest-path poc/0/Cargo.toml -p p6-search --features vector
```

Tests use controlled embedding providers and real databases. The [maintenance experiment](tests/maintenance.rs) opts into relational work explicitly. The ordinary contributor starts no worker.
