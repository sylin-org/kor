# How much of semantic search can an independent author supply?

**Historical baseline.** This records the full recheck in `677f2f8`. The [law eleven review](delivery.md) revisits who needs that guarantee and tests a narrower delivery path.

[ADR-024](../../architecture/semantic-search.md) · [Mandates](../../plans/semantic-search.md) · [Contributor and commands](../../../poc/0/search/README.md) · [Application](../../../poc/0/search/app/src/main.rs)

**Result against the working changes after `b8ad853`.** A separate crate adds `.similar_to("Air travel").take(1).await?` to an existing whole-record query. The same SQLite application ran with no search, local inference alone, and local inference plus a PostgreSQL vector service. The latter two chose “Reserve a flight to Lisbon”. A completed task exactly matched the prompt and was ineligible.

## S1 · First reading and actual cost

A fresh agent predicted a read-only ranking of open, visible records with solution-approved text and model. No human usability study ran. The first implementation captured LinqR's question but retained the original records across inference. A pending SQLite search returned a revoked record. A guarded lookup hid that record, but looking up only the winners would miss a newly eligible closer record. The implementation repeats the whole question.

One qualification to “read-only” matters. Installing the optional vector implementation authorizes creating and filling an index on demand. Query-only execution retains nothing across calls unless the host selects reuse. Both configurations materialize all eligible rows and retain keys and selected text during comparison. The final read supplies fresh records. These are experiments for modest selections. A limit of one can still require inference on every candidate.

Early attempts to use discovery from the contributor tests treated direct `kor-ai` and vector dependencies as modules. They lack `module()`. The tests use explicit public composition. The [standalone host](../../../poc/0/search/app/Cargo.toml) uses ordinary Cargo aliases for libraries and `kor::app!` for Data and SQLite. No discovery override, Core change, driver registration in the model or search-specific Data hook was needed.

## S2 · What can safely be delivered?

* [Data](../../../pillars/kor-data/src/rows.rs) exposes its existing cursor binding check to other readers. [Records](../../../pillars/kor-data/src/query.rs) can be cloned under `store` without enabling watches. The contributor can repeat the sealed question with `source.clone().ask(&question)`. Comparing names alone would miss two physical stores with identical contents. The check compares the live source and full partition, checks retention and refuses to split a transaction.
* [Search](../../../poc/0/search/src/lib.rs) checks this binding, the declared immutable audience facts, text, engine and optional ranking on resumption and delivery. It sorts each read by key, compares membership and exact approved text, then orders by distance and key. A changed selection fails without retry. No result includes a retained record from the first read. Recreating an eligible key with identical text can reuse the distance and returns the new row.
* [Races](../../../poc/0/search/tests/delivery.rs) cover two stores with identical rows, two audiences on one store, a replaced model, revocation, branch change, text edit, insertion, deletion and recreation. A provider refusal survived only while the selection remained eligible. In a disposable copy, propagating the error before the second read broke the revocation assertion. Restoring confirmation passed.
* The second read defines the observation point. This establishes neither continuous permission nor snapshot isolation across two reads. The model must be authorized to process the first read. Revoking delivery cannot recall earlier processing. The host must replace immutable audience facts when permissions change. Static seals alone cannot detect an unrelated identity change. Arbitrary guard wrappers, projections and operation-local query wrappers are outside this extension. The tested store and partition selections use Scope.

## S3 and S4 · Separate computation from membership

| Experiment | Observed embedding calls |
| --- | --- |
| [SQLite](../../../poc/0/search/tests/selection.rs), three eligible titles | Four including the prompt, then zero warm, then one after an edit. Zero for saves, an empty selection or a zero limit. |
| Same dimension, replacement engine without memoization | Four on each run. Returning to the original scope cost zero. |
| [pgvector](../../../poc/0/search/tests/index.rs), three rows with two distinct inputs | Excluding the prompt, three direct calls, two indexed cold, zero warm, one after editing while detached, one after deleting a point. |
| Changed profile on the edited corpus | Three new inputs. Restoring the original compatible profile cost zero. |
| Real local `all-minilm:latest`, 384 coordinates | Four requests per cold run, direct and indexed. The isolated model digest began `1b226e2802db`. One paraphrase establishes integration only. |

The [in-memory engine](../../../poc/0/search/src/engine.rs) uses optional FIFO retention by count. Lookup is linear. The owner chooses the audience, immutable weights and exact preparation. Concurrent cold misses may repeat work. Cancelled and failed calls leave no pending slot. The cache retains raw inputs, including prompts. Count limits supply no byte guarantee.

The [vector implementation](../../../poc/0/search/src/index.rs) uses the family's public `Index` for **content** identities. The existing entity `Space` remains unchanged. The host assigns an index to an approved store. Data supplies the effective resource name and layout. The adapter maps a logical comparison name to its native table. Tests inspected east and west tables directly, exercised two physical record databases sharing an index service, and rejected a wrong store, undisclosed account discriminator, missing profile and incompatible schema.

A versioned input digest includes provider, store, owner, tenant presence, dimension, resolved name, profile and text. The provider also receives the numeric tenant. The truncated 128-bit identifiers are neither secrets nor access grants. Use a trusted index, stable assignments and a reserved namespace per reuse audience. The host still supplies the vector connection. Automatic selection of that connection across providers, removal of orphaned points and a general resource lifecycle remain open.

A nonempty indexed search calls ensure and nearest over all distinct eligible inputs. Misses add one put each and a second nearest. The current pgvector adapter opens a session per operation. This saves model calls but can magnify database work. Measure native grouping before extending the family. Close floating-point ties can differ across engines. Tests establish parity on controlled coordinates and the one live question.

## S5 and S6 · Maintenance and subtraction

[Explicit warming](../../../poc/0/search/tests/maintenance.rs) survived a SQLite writer process exiting. The delayed reader reopened permitted current text, retried a model failure and warmed a cache. Leaving the rule or deleting the source retired the request. Success left it pending. The outbox has no general claim and acknowledgement protocol. A dedicated binding worked. A discriminator layout refused this outbox. Attaching a reaction to an existing plain table failed schema verification. Removing a required writer contribution preserved reads and refused writes. These are boundaries of the experiment. No automatic migration or reliable external synchronization is claimed.

The ordinary contributor avoids that writer contract. Removing search allowed an authorized filtered copy of three of five records to a named store. Native SQLite schema stayed unchanged. Reversing installation order and restoring search rebuilt from permitted source data. The indexed experiment reused compatible retained points after a host restart. The copy transfers source records only. An independent export of derived vectors would need an authorized compatible destination and retention policy.

[Media previews](../../../poc/0/previews/README.md) validate an attachment and permission when publishing a new association. Search can discard the association and derive membership on every question. Both reuse the idea of checking the source again. A common publication protocol would impose work on the search case without a matching requirement.

## Reproduce the review

Use the [run instructions](../../../poc/0/search/README.md) for the three hosts and provider tests. From the repository root, compare ordinary dependencies with and without each feature. Test dependencies include native drivers.

```sh
cargo tree --locked --manifest-path poc/0/Cargo.toml -p p6-search-app -e normal
cargo tree --locked --manifest-path poc/0/Cargo.toml -p p6-search-app -e normal --features semantic
cargo tree --locked --manifest-path poc/0/Cargo.toml -p p6-search -e normal --features vector
cargo test --locked -p kor-data --all-features
python -B scripts/check_mongodb.py cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-streaming
python -B scripts/check_subtraction.py
```

The plain application excluded search and AI. The semantic application added the contributor and Ollama without vector dependencies. The vector feature on the contributor added the family and a digest library without a PostgreSQL driver. Existing MongoDB and SQLite streaming checks passed with the shared Data binding check.

The search suite passed 11 tests with default features on Rust 1.89.0 and 13 with the vector feature on stable. The application and contributor also passed an all-feature, all-target check on 1.89.0. The Data suite passed 28 tests including doctests, with 15 ignored. The four streaming tests passed against disposable MongoDB and SQLite. Verification was limited to the changed paths and the configurations above.
