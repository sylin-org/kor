# Can search contribute rank and let Data deliver the records?

[Law eleven](../../../VISION.md#low-cognitive-load-in-practice) · [ADR-024](../../architecture/semantic-search.md) · [Original experiment](README.md) · [Review brief](../rust-specialist/README.md)

**Yes, for record delivery.** The caller asked for up to ten results. The first implementation also required every eligible key and searchable input to survive until a second read. A changed loser could fail the entire question. The developer identified no use for that guarantee.

## What exists today

At `677f2f8`, [search](../../../poc/0/search/src/lib.rs#L142) retains the original question, repeats it after inference and rejects any membership or input change. [Data](../../../pillars/kor-data/src/record/lookup.rs) already knows how to find several keys, issue one predicate per distinct identity, and arrange the answer in requested order with gaps and independent duplicates. Its unrestricted lookup starts from a new source. The guarded variant takes a permit. Neither signature accepts an arbitrary existing selection with its own window.

A public-contract SQLite probe projected 512 eligible records into key and title, then fetched two whole winners. With a 4 KiB body per record the two result sets together returned 8 KiB of body data, compared with 4 MiB for two full reads. That counts returned body bytes only. An ordinary `fn(&T) -> &str` cannot tell LinqR which fields to project. The projection probe used a separate named view. The delivery patch below deliberately retains the existing text declaration and full first read.

The order of operations matters. With a window containing keys 2 through 6, pushing keys 2 and 3 into the source before the original skip lost key 2. Appending the predicate to the plan returned both. The general retrieval rule is to preserve the original restricted source and compose the key condition **after** the existing plan.

## Tested proposal in a disposable copy

In the review kit, [the isolated patch](../rust-specialist/winner-delivery.patch) applies to the baseline. It leaves the application and Core untouched. The proposed public addition is a single method on [FindMany](../../../pillars/kor-data/src/record/lookup.rs).

```rust
let rows = T::find_many(winners)
    .within(source.clone(), &plan)
    .await?;
```

The contributor keeps the expected input in rank order. Data reuses its existing key predicates, applies `plan.query(filter.test())`, executes against the same sealed source and restores positions. Search zips the delivered rows with the expected inputs and drops gaps or mismatches. Data has no dependency on embeddings, text or distances. The caller still writes `.similar_to(prompt).take(10).await?`.

| Change during ranking | Observed behavior in the prototype |
| --- | --- |
| A closer candidate arrives or a loser becomes closer | The original winner survives. A new search sees the change. |
| A winner leaves the selection, becomes private or is deleted | The slot disappears. A runner-up does not automatically fill it. |
| A winner's searchable input changes | Its old score is discarded. |
| The same eligible key and text reappear with different other fields | Delivery returns the current row. The comparison describes the text, independent of row lifetime. |
| Scope changes store, audience or engine | The pending operation is refused. |
| The embedding provider refuses a now-private input | The diagnostic is withheld. The failure path still checks all inputs because the provider cannot identify the responsible input. |

A second consumer exercised ordered lookup without any search installation. It asked for keys `[5, 1, 4, 2, 3, 5]` within a sealed, filtered, ordered, offset and limited selection. Data delivered `[5, none, 4, none, none, 5]`. The isolated search suite passed 14 tests with SQLite and disposable PostgreSQL with pgvector. Embeddings were deterministic test fixtures. The earlier live-model run applies to the baseline.

## What remains open

* The solution still chooses which inputs the model may receive. Search still checks its audience, model, ranking implementation and comparison input. Data alone cannot infer that a changed title invalidates a score. Passing only keys without keeping this evidence would lose that distinction.
* The prototype adds a `KeyArg` bound, uses one combined predicate and exposes source and plan separately. Test native parameter limits and composite keys before adopting it. Consider whether a single bound selection could prevent accidental mixing without another public type.
* A provider that can rank and deliver in one authorized operation needs no prescribed second trip. Independent ranking can still materialize every initial candidate. No speedup, continuous authorization, full-page guarantee or transaction spanning inference is inferred.
* The experiment stays outside the running implementation pending review. The [Rust specialist](../rust-specialist/README.md) should challenge the need for the helper itself and the remaining failure-path work.
