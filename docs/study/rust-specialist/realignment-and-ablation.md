# KoR architectural realignment and technical-debt ablation plan

> Historical proposal. [Current delivery waves](../../plans/realignment.md) supersede the fixed Core hierarchy, assumptions about future LinqR releases and wave boundaries below.

*Architectural settlement following the [two-pass Rust specialist review](review.md) of `677f2f8`, Founding Law 11, [ADR-024](../../architecture/semantic-search.md), the [tenancy control-plane model](../../architecture/tenancy.md), [LinqR ADR 0061](https://github.com/sylin-org/LinqR/blob/7245a0a05e26365fa8d66321838179f99d66a937/docs/adr/0061-reusing-bound-selections.md), and the active [realignment waves](../../plans/realignment.md).*

## 1. Why pause and clean house now

Prelude through `677f2f8` served as an exploratory proving ground. It validated portable domain types, recursive module installation, demand-driven resources, plain value entities (`T` without `Tracked<T>`), bounded-memory `Query::save()` streaming, and Law 11's ranking-versus-delivery split in semantic search.

Because those ideas were discovered across rapid iterations, the tree also carries transitional scaffolding: competing composition paths (`Module::with` / `assemble` versus raw `AppBuilder::context`), static build-time `Setting<T>` disconnected from runtime `Scope`, hardcoded `Meta { tenant: i64, archived: bool }` and `with_legacy_tenants()` in Data and Vector, magic `u16` table-prefix priorities, mutable slug prefixes in `poc/0/allocation`, `Table`-only outbox `Reaction` wiring, and the five counterexamples (`ce1` through `ce5`) reproduced in [review.md](review.md).

Before adding Web, MCP, or production Identity/Tenancy crates, KoR will ablate that accrued technical debt and align codebase, documentation, and delivery waves around five minimal connectors.

## 2. Settled target architecture: Five connectors and four operational guarantees

### Five minimal connectors

1. **Plain domain values, rules, and questions (`#[entity]`, `#[value]`, `#[view]`, `Rule<T>`, `Plan<T>`):**
   - Domain entities remain ordinary Rust structs (`T`) with zero framework version fields or wrapper types.
   - `.save(&self)` remains idempotent key replacement by default; `.insert(&self)` requires an unoccupied key.
   - Non-transactional optimistic concurrency is opt-in via `Save::when(Rule<T>)`, compiled natively through `linqr-store` across relational and document adapters without forcing interactive transactions or hidden entity tokens.
2. **Recursive installation and open assembly (`Module::with`, `Module::local`, `assemble`):**
   - Every library contributor packages static declarations in a `Module` and registers against typed contribution targets so `app.build()` detects conflicts and `app.explain()` / `app.capabilities()` sees every participant.
   - Raw `AppBuilder::context` is reserved for per-host runtime tokens (such as clocks or test doubles), never as a substitute for contributor registration.
   - Explicit `App::builder()` composition and `kor::app!()` Cargo discovery share one composition model, with ergonomic multi-model / multi-adapter `Offer<T>` bundling for explicit hosts.
3. **Assembly-backed Scope Resolution (extending `Catalog`, no second inventory):**
   - Extend the existing `Catalog` and `assemble` graph with declared scope inputs and setting overrides so `app.capabilities()` and `app.edges()` remain the single framework inventory.
   - Core carries no `Solution`, `Tier`, `Tenant`, or `Cell` enum: each contributor resolves its own domain hierarchy internally and publishes effective values and redacted provenance into `Scope` once per relevant context transition.
   - Leaf pillars (`Data`, `Cache`, `Storage`, `AI`, `Search`, `Outbox`) read flat, already-contextualized settings and dimension coordinates without importing `Tenancy`, `Sharding`, or inheritance rules, and pay zero lookup work when no contributor overrides a decision.
4. **Open Dimensions and recursive `App` control planes:**
   - Isolation axes (`tenant`, `region`, `archived`, `sandbox`) are contributed once and realized independently across `Logical`, `Container`, and `Physical` grades (`R2` tests `StorageRelation<Binding>` over `T` per LinqR ADR 0061 before requesting any upstream template changes).
   - Standalone apps with no dimension, retention, or outbox reaction contributors should allocate zero unused envelope wrappers (`Pair<Membership, T>` / MongoDB `right.*`) or unused outbox revision columns (`__kor_revision`).
   - Physical prefixes and storage handles use immutable surrogate handles (`AllocationId` / UUIDv7), never mutable display names or URL slugs.
   - A contributor that owns a control plane (`Tenancy`) hosts its own independent `kor::App` root with module-private control-plane entity types (`Module::local` alone shares the customer root `Scope` and cannot prevent customer `Store` selection from redirecting a `.prefer(...)` model).
5. **Lazy operations with zero-drift `.explain()`:**
   - Lazy operation builders (`Save<T>`, `Query`, `FindMany`, `WriteMany`) implement `IntoFuture` uniformly and expose `.explain()`.
   - `.explain()` and `.await` call the exact same internal `resolve()` function: `.explain()` stops prior to driver I/O and returns the flattened settings, winning contributors and layers (with secrets redacted), realized container names, active `Policy` checks, attached `Reaction`s, and compiled query/write templates.

### Four operational guarantees

1. **Bound selections across pillar boundaries:** `FindMany::within(selection)` takes a single bound selection (`WithinSelection<'a, T>` covering `Query<Records<T>>` and `Query<Restricted<'g, Records<T>>>`), enlists cleanly inside single-store `kor_data::transaction(...)`, checks permissions even on empty key sets, and chunks large key lists via `Read::read_many` (`Selection::filter_keys`) within one read snapshot.
2. **Fleet scaling via Sharding contributors:** Sharding enters as a contributor to the same Contributor Catalog and Scope Resolution pipeline, narrowing both request admission and background maintenance scopes to a worker pool's leased shard slice without altering domain code or `kor-data`.
3. **Real-path dev modules instead of bypass mocks:** Local development modules (`kor-auth-test` and `kor-tenancy` in `dev-open` posture) run functional local endpoints and a real local SQLite control plane seeded with a real development tenant, exercising 100% of the production resolution pipeline while failing startup if `dev-open` is ever selected in a `prod-closed` deployment.
4. **Zero-diff application graduation:** A baseline application crate must run unchanged (`git diff` empty across manifests, models, queries, and tests) as a personal local SQLite binary, a `dev-open` local multi-tenant service, and a `prod-closed` multi-tier deployment spanning shared tables, prefixed containers, and dedicated cross-engine stores.

## 3. Technical-debt ablation checklist

| Area | Debt in `677f2f8` | Action |
|---|---|---|
| `Save<T>` & `PartitionScope` | `Save<T>` implements a panicking `Future` with `Option` fields because `PartitionScope::scope` (`pillars/kor-data/src/container.rs:54`) bounds `F: Future`. | Change `PartitionScope::scope` to `F: IntoFuture`; implement `IntoFuture` on `Save<T>` and delete both `Option`s and `.expect(...)` panics. |
| `FindMany::within` (`winner-delivery.patch`) | Disassembled `(Records<T>, &Plan<T>)` fails with `SplitTransaction` inside single-store transactions (`ce1`), permits unsealed/sealed mixing (`ce2`), hits SQLite's `32,766` bind limit (`ce3`), and rejects `Permit` (`Restricted`). | Replace with `WithinSelection<'a, T>` over bound `Query<Records<T>>` and `Query<Restricted<'g, Records<T>>>`, transaction-safe route checking, and `Selection::filter_keys` chunking in `read_many`. |
| `p6-search` composition & security | Raw `.context(...)` hides search from `app.capabilities()` and silently shadows duplicates (`ce4`); `Text::under` duplicates `Permit` without column guards; `index.rs` persists earlier `BTreeMap` vectors before batch failure (`ce5`). | Package search via `Module::with` + `assemble` + `context_from`; generalize `Similar` over `Restricted<'g, Records<T>>` and delete `Text::under`; buffer `index.put` writes until batch inference completes. |
| Hardcoded metadata & legacy tenancy | `Tenant(pub i64)`, `with_legacy_tenants()`, and `Meta { tenant: i64, archived: bool }` remain hardcoded in `kor-data`, `kor-data-relational`, `kor-data-document`, and `kor-data-vector`. | Ablate `with_legacy_tenants()` and `Tenant(pub i64)`; isolate remaining metadata lowering behind one internal dimension seam ready for `LinqR`'s envelope-dimension support. |
| Resource naming & allocation slugs | `kor_data::prefix(u16, ...)` / `suffix(u16, ...)` bake magic priority numbers across unrelated crates into SQL table names; `poc/0/allocation` prefixes tables with mutable company codes. | Replace `u16` priorities with structural naming slots / explicit host ordering; use immutable allocation/tenant handles for physical prefixes. |
| Outbox `Reaction<T>` & explicit `App::builder()` | `Reaction<T>` only attaches to raw `kor_data_relational::Table<T>`; explicit `App::builder()` requires `M * A` manual `model.accept(&adapter)` calls. | Promote `Reaction<T>` to an `assemble`-collected Data contribution for `Database::new(...)` hosts; add an `Adapters` / `Offer<T>` bundle helper for explicit `App::builder()` parity. |
| Documentation & epic | Active architecture and plan pages mix current plain-`T` contracts with superseded `Tracked<T>` probes, legacy tenant coordinates, and unaligned milestone ordering. | Realign `VISION.md`, `AGENTS.md`, `docs/architecture/`, `docs/plans/foundation.md`, `docs/plans/delivery.md`, and `scripts/check_prototype.py` so active docs describe only the agreed design and historical notes stay archived. |

## 4. Reshaped capability waves

1. **Wave R0: Immediate bug and detritus ablation.** Land the refined `WithinSelection` delivery boundary (`winner-delivery.patch` + fixes for `ce1` through `ce5`), `Save<T>: IntoFuture`, `p6-search` `Module` + `Permit` alignment, `Reaction<T>` via `assemble`, `Offer<T>` explicit builder ergonomics, immutable allocation handles, structural naming slots (retiring `u16` priorities), and deletion of `with_legacy_tenants()` / `Tenant(pub i64)`. Realign active docs and plans to match.
2. **Wave R1: Contributor Catalog, Context-Flattened Scope Resolution, and `.explain()`.** Unify static `Setting<T>` (`F2`) with runtime `Scope` (`F7`) through the Contributor Catalog and Scope Resolution snapshot (with provenance and redaction), and ship zero-drift `.explain()` on `Save` and Data selections.
3. **Wave R2: Open Dimensions, narrow projections, and `Save::when(Rule<T>)` (with `LinqR` `0.4.3`).** Integrate `LinqR`'s envelope dimensions, `Query: Clone`, and inspectable field projections; delete `Pair<Meta, T>` (`managed.rs`); add `Save::when(Rule<T>)` across relational and document families; simplify `poc/0/previews` and `p6-search` read-1 projection.
4. **Wave R3: Dogfooded Tenancy Control Plane, `TestAuth`-style dev posture, and the Frozen-App + Unplanned-Contributor proofs.** Build the real local/production control-plane module (`dev-open` / `prod-closed`) over a frozen multi-entity application crate (`git diff app/ == 0`), demonstrate live cross-store tier cutover, and validate Studs 3 and 4 by adding a 100-line independent `Sandbox` or `Sharding` slice contributor with zero core edits.
