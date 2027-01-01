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
let app = app
    .context(search::text(|t: &Todo| &t.title))
    .context(search::using::<384>(model).memoize(16));
```

Only opt in for selections that may be fully materialized and processed by the chosen model. The caller's predicate and any sealed visibility rule still apply. To require a session fact as well, declare a restriction once with the text. Each `under` adds a restriction.

```rust
let titles = search::text(|t: &Task| &t.title)
    .under(|a: &Audience| {
        let start = a.0;
        Task::rule(|t| t.id >= start)
    });
```

Use a fresh immutable scoped fact on a change of authority. A missing required fact prevents the read. Changing its identity during execution invalidates the result. A static rule alone cannot observe a login change. See the [delivery races](tests/delivery.rs).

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
* Zero limit does no work. An empty selection does no inference. Otherwise two reads must agree on membership and searchable input. The second supplies the returned records. A change can produce `Error::Changed`. Decide whether to repeat the question under current authority. The reads hold no transaction across model calls.
* `memoize` keeps successful exact inputs and vectors within that engine, bounded by entry count. Use one engine per authorized reuse boundary. Concurrent misses may overlap. Revocation cannot recall text already submitted or erase retained points.
* An optional [index](src/index.rs) can reuse points after restart. It assumes a trusted, dedicated namespace, a stable store assignment and truthful profile versions. The example index has no automatic purge. Omit it for data that must not persist. A missing point needs inference. A malformed index fails the request.

## Verify without a model

```sh
cargo test --locked --manifest-path poc/0/Cargo.toml -p p6-search
python -B scripts/check_postgres.py --vector cargo test --locked --manifest-path poc/0/Cargo.toml -p p6-search --features vector
```

Tests use controlled embedding providers and real databases. The [maintenance experiment](tests/maintenance.rs) opts into relational work explicitly. The ordinary contributor starts no worker.
