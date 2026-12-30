# Targeted LinqR prompt: budgeted split-plan capability elevation and `Note` lineage

[KoR study index](README.md) · [Sixth-law review](kor-sixth-law-review.md)

> Historical brief. Read [the follow-up review](kor-meta-framework-review.md#the-linqr-handoff-needs-revision) and check the [subsequent LinqR change](https://github.com/sylin-org/LinqR/commit/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95) before using this assignment.

Hand this brief to the **LinqR** specialist or executor agent inside the `LinqR` repository (`50987378` baseline). Follow every rule and verification gate in `LinqR/AGENTS.md`. Keep `LinqR` completely consumer-agnostic (`STACK-0001`: zero `KoR` identifiers, concepts, or policy vocabulary anywhere in `LinqR`).

## Context and architectural goal

`LinqR 0.4.0` already proves two important mechanisms:

1. **Opaque metadata carriage:** [`Note { owner, key, value }`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/entity/schema.rs#L96-L105) attaches adapter or boundary metadata to `Schema` and `ColumnDef` without `linqr` core ever reading or interpreting a note key.
2. **Shared local query completion for `InputDriver` and bounded local joins:** [`linqr-parquet`, `linqr-redb`, and `linqr-qdrant`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/PROVIDERS.md?plain=1#L444-L493) pass all **48 of 48** conformance suites because they push down what their engine supports natively (row-group pruning, B-tree key prefixes, vector pre-filter/Top-K) and let `linqr-store` evaluate the remaining `LinqR` expressions and stages over streamed native candidates ([`native_input.rs`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/storage/linqr-store/tests/native_input.rs#L1-L115)). Cross-source joins expose an explicit transfer budget through `locally((&left, &right), max_rows)` ([`VISION.md`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/VISION.md?plain=1#L95-L98)).

Two gaps remain when consumers thread field metadata across projections or run portable rules across `sql` and `doc` drivers (`linqr-sqlite`, `linqr-sqlx`, `linqr-mongodb`):

1. **Dropped `Note` lineage across projections and array elements:**
   - [`ColumnDef::array_element`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/entity/schema.rs#L339) currently resets `notes: &[]`, discarding field notes on `Vec<T>` columns when element metadata is inspected.
   - [`#[derive(Projection)]`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr-macros/src/derive/projection.rs#L24) generates a fresh `Schema` for projected structs whose columns carry `notes: &[]` unless the author manually duplicates field attributes onto every projection struct, and `SelectShape` / projected `LogicalPlan` outputs do not expose a direct mapping from each projected leaf column back to its originating `(&'static Schema, FieldId)` when a field is forwarded directly (such as `p.phone` or optional nested `p.draft.summary`).
2. **All-or-nothing expression refusals on `sql` and `doc` drivers (and locally transformed columns):**
   - When a query on PostgreSQL, SQLite (`linqr-sqlite` or headless `linqr-sqlx`), or MongoDB uses one unpushable operator (`TextPattern` glob matching on SQL/Mongo, `CaseFold` or `BytesOrder` on MongoDB, `ExactDecimalDivision` or `VectorDistance` without `pgvector` on PostgreSQL, checked arithmetic/grouping on headless `linqr-sqlx` SQLite) or filters/sorts on a column whose stored bytes are transformed above the driver (such as caller-managed ciphertext), `linqr-store` currently rejects the entire request with `StorageError::Unsupported` and discards the pushable prefix.
   - Silently falling back on default `Dataset` calls would violate **Principle 4** (*"A database adapter never silently pulls rows to finish an unsupported operation on the client"*) and risk unbounded table scans. What is missing is an **explicit, budgeted split-plan execution path (`StorePrefix + LocalResidual`)** in `linqr-store` that preserves every `LinqR` invariant while letting callers opt into bounded local completion with full `ExecutionPlan` and `Monitor` visibility.

---

## Non-negotiable invariants to preserve

1. **Zero new dependencies** in `linqr` (`cargo tree -p linqr -e normal`) and `linqr-store` (`cargo tree -p linqr-store -e normal --all-features`).
2. **Frontend parity and return-type polymorphism:** Unadorned closures and `q!` remain interchangeable; `.query`, `.order_by`, and `.select` keep their `F: Fn(&T::Proxy) -> R` bounds.
3. **Value-free `PhysicalTemplate`:** Both remote prefix templates and residual plans hold zero runtime values or table names so `ArtifactCache` keying stays sound.
4. **Mandatory scopes stay sealed and store-pushed (Invariant 4):** `Scoped` and `Restricted` mandatory row predicates (`stage < 0`) must **never** be moved into a client-side residual filter or evaluated after a window. If an engine cannot execute a mandatory security predicate natively, execution must refuse before reading rows.
5. **Default unbudgeted `Dataset` execution stays strict:** Without an explicit local candidate budget, `sql` and `doc` drivers continue to refuse unpushable operators so Principle 4 holds and all existing `linqr-conformance` native pushdown tests and 34 sabotage mutants remain intact.
6. **Stored-value domain refusals remain hard refusals:** Distinguish *value-representation* limits (`StorageError::Value`, such as `NulInText` on SQLite/Postgres, `SubMillisecondTimestamps` on MongoDB BSON dates, or `NonFiniteFloatGuard`) from *unpushable query operators/stages*. Local query evaluation cannot recover precision lost when storing a value.

## Workstream 1: lossless `Note` and column lineage (`core/linqr` and `core/linqr-macros`)

1. **Preserve notes on `ColumnDef::array_element`:** Update [`ColumnDef::array_element`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/entity/schema.rs#L339) so the synthetic element `ColumnDef` retains `self.notes` instead of `&[]`.
2. **Expose projection column provenance without interpreting notes in core:**
   - Provide a clean, zero-allocation or static-slice mechanism on projected plans / `SelectShape` (and optional helper metadata for `#[derive(Projection)]` bound against a source `Queryable`) that classifies each output column's provenance relative to the input schema(s):
     - `Direct { schema: &'static Schema, field: FieldId }` when an output slot forwards a source leaf column verbatim (including optional nested paths such as `p.draft.summary`),
     - `Derived` (with referenced source `(schema, FieldId)` leaves extractable from the expression arena) when computed by an operator or literal.
   - Ensure `Guard` / `Permit` and downstream adapters can inspect inherited `Note`s across direct projections without `linqr` core reading any specific `Note` owner or key.

## Workstream 2: structured capability splitting and budgeted local residual execution (`storage/linqr-store`)

Design and implement an explicit, budgeted hybrid execution mode on `linqr-store` (`Db` / `Dataset`, aligned with `locally(..., max_rows)` vocabulary):

1. **Opt-in candidate budget and transformed-column mask:**
   - Allow a caller to bind an explicit candidate examination cap (for example, `dataset.locally(max_candidates)` or a `LocalExecution` policy carrying `max_candidates: usize` plus an optional bitset/slice of `FieldId`s whose stored values are opaque/transformed to the remote engine and therefore ineligible for remote filter, sort, or cursor pushdown).
   - Optionally accept a caller-supplied row/field reverse-transform hook (or integrate cleanly with `InputDriver` / row decoding) if needed so transformed columns decode before local residual predicates run; evaluate the smallest clean seam in `linqr-store` first.
2. **Sound plan splitting (`StorePrefix + LocalResidual`):**
   - **Mandatory scopes (`stage < 0`):** Must compile into `StorePrefix` (and reference no opaque/transformed columns unless the store cannot run them, in which case refuse immediately with `StorageError::Unsupported`).
   - **User filter conjuncts (`AND`-decomposable predicates prior to a window):** Split into `pushed_conjuncts` (supported natively by the target `sql`/`doc` dialect and touching no opaque columns) and `residual_conjuncts`. Preserve two-valued null and checked-error semantics: do not push a conjunct past an earlier guard if doing so can introduce a spurious arithmetic/domain error on rows the earlier conjunct would have filtered out!
   - **Column demand (`needed_fields`):** Compute the union of columns needed by the final output projection, `residual_conjuncts`, local sort/group/window stages, and keyset batch continuation, and fetch only those columns from the store.
   - **Ordering, windowing, grouping, and terminals:**
     - Whenever *any* residual filter runs locally, suppress store-level result `LIMIT` / `OFFSET` and count aggregation; stream matching prefix rows via pull batches (`Rows`) and apply residual filtering, ordering (if the store could not judge the total order), `skip`/`take`, `distinct`, grouping, or aggregation locally in `linqr`'s reference evaluator.
     - Enforce `max_candidates` strictly on rows crossing from the store into the local evaluator. Exceeding `max_candidates` must abort the cursor immediately and return a deterministic budget-exceeded `StorageError` rather than truncating silently.
3. **First-class `ExecutionPlan` (`explain`) and `Monitor` (`RunFacts`) visibility:**
   - When explaining a split request, emit explicit `PlanStep` entries distinguishing remote pushed work (`StepKind` / SQL or doc pipeline) from local residual evaluation (`LOCAL_RESIDUAL`, naming `max_candidates` and the specific expression/stage or opaque column that required local completion).
   - Report candidates examined versus final rows emitted accurately through `Monitor` and `RunFacts`.

## Required verification before finishing

1. **Investigation first:** Before editing public signatures, present a short design note checking whether `InputDriver` and `locally` can share mechanics with `sql` and `doc` split execution so `linqr-store` gains zero duplicate evaluators.
2. **Unit and mutant-checked conformance tests:**
   - Verify `Note` preservation on `ColumnDef::array_element` and direct vs. derived column lineage across `#[derive(Projection)]` (including optional nested structs) on both unadorned closures and `q!`.
   - Add split-plan conformance cases across `linqr-sqlite` (`TextPattern`), `linqr-sqlx` SQLite (`CaseFold`, `CheckedSum`, `GroupByAggregate`), PostgreSQL (`TextPattern`, `ExactDecimalDivision`), MongoDB (`CaseFold`, `BytesOrder`, `TextPattern`), and simulated opaque/transformed columns, proving bit-for-bit agreement with the in-memory reference evaluator.
   - Add negative/sabotage tests proving:
     1. Unbudgeted `Dataset` queries still refuse those capabilities as before.
     2. `max_candidates + 1` candidate rows deterministically fail with budget refusal.
     3. An unpushable or opaque-column mandatory `Scoped` / `Restricted` filter is refused before any store read occurs.
     4. Splitting never reorders a checked arithmetic expression ahead of a guarding filter conjunct in a way that changes observable `EvalError` behavior.
3. Run the full `LinqR/AGENTS.md` pre-finish verification suite (`cargo tree`, feature-matrix checks, `cargo test --locked --workspace`, doc tests, `clippy -D warnings`, `rustdoc -Dwarnings`, and `.github/check_*.py` scripts).
