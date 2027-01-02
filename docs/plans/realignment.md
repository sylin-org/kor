# Realignment before new capabilities

[Capability graph](../architecture/capability-graph.md#when-a-contributor-hosts-an-application) · [Delivery](delivery.md) · [Specialist evidence](../study/rust-specialist/review.md) · [Reply to the orchestrator](../study/rust-specialist/orchestrator-reply.md)

This is the current sequence. The [specialist proposal](../study/rust-specialist/realignment-and-ablation.md) records the starting point. Finish each removal and verify the surviving public path before building the next layer. Web, MCP and production identity stay downstream.

## R0 · Remove competing mechanisms

- Keep plain entities and one lazy write. Choosing a destination consumes an unstarted proposal. Awaiting consumes it once. Keep ordinary scope and transaction behavior.
- Keep a question bound to its input and permission. Test empty keys, a single transaction, oversized batches, grant failures and filtering **after** the original window. The disassembled prototype in the review was a patch, never a contract.
- Use one module assembly for independent search declarations, durable reactions and explicit adapter offers. Check duplicate registration, discoverability, restricted ranking and revocation during failed inference. Defer persistent index point writes until the inference batch succeeds.
- Remove the implicit tenant across Data, native families, vector indexes, auxiliary writes and fixtures. Keep optional retention private to its owner. Replace naming priorities with structural positions and display names with stable allocations. Inspect the real physical layout. A new name or key shape requires explicit data migration.
- Run the [repository checks](../../CONTRIBUTING.md#rust-checks) and record gaps. The general contributor inventory, control plane and operation `.explain()` belong to later waves.

### R0 evidence and limits

| What an author can rely on | Where it is exercised |
| --- | --- |
| A save can be directed before it starts. Starting it consumes the proposal. | [Compile-time ownership check](../../pillars/kor-data/src/operation.rs) and [transactions](../../poc/0/databases/tests/transaction.rs) |
| A bound lookup preserves the original window and grant. Phase B returns one entry per distinct key in first-request order. A transaction can read its own writes. | [Empty input, suspended access and 33,000 SQLite keys](../../poc/0/relational/tests/selection.rs) and [one snapshot across chunks](../../poc/0/relational/tests/snapshot.rs) |
| An independent module can declare durable work on a configured database. Removing or duplicating a declaration has an observable consequence. | [Installation, rollback and explicit locations](../../poc/0/databases/tests/reactions.rs) |
| A display rename leaves data in place. A collection with no row contribution carries no discriminator. | [Renaming an allocation](../../poc/0/databases/tests/resources.rs), [native documents](../../poc/0/document/tests/native.rs) and [partition layouts](../../poc/0/document/tests/partitions.rs) |
| Search uses a caller’s bound selection and persists no new index points from a failed inference batch. | [Composition and grants](../../poc/0/search/tests/selection.rs), [suspended ranking](../../poc/0/search/tests/delivery.rs) and [pgvector](../../poc/0/search/tests/index.rs) |

R0 exercises real SQLite, PostgreSQL, pgvector and MongoDB stores. Controlled embedding providers make inference failure and revocation repeatable. The first ranking read narrowed in [R2](#r2-review). An index can be created before inference finishes and an optional in-memory memo may retain successful inputs. A provider failure while publishing an already inferred batch can leave a subset of valid points. No transaction spans inference and the index.

The R0 working tree based on `677f2f8` passed the [Rust checks](../../CONTRIBUTING.md#rust-checks) for the root workspace on stable and Rust 1.89, the portable WebAssembly builds on stable, and both workspaces’ lint checks. The [reduced prototype](../../scripts/check_prototype.py) built without the later contributors. Across disposable runs, the named tests detected all 66 deliberate faults, including the three MongoDB cases. The archive and duplicate-insert probes were rerun after their assertions were made specific to the failing operation.

Existing installations must migrate any affected keys, names and stored layouts explicitly. Rebuild affected search indexes from authorized inputs. No fallback reads from old addresses.

## R0.1 · Prove what disappears

R0 established that the installed features work together. Repeat the observations from a fresh application after removing each contributor. Start with a note containing only its generated ID and text.

- In SQL the standalone table contains the model fields. Removing the last durable reaction removes work sequencing, high-water updates and the corresponding exclusive writer lock. Preserve the installed writer contract, transactional rollback and durable ordering when requested. Check handoff with and without work. A binary relocation compares the relevant ownership and content, independent of a work sequence.
- Ordinary `delete()` removes the current key in the active partition. Check that a partial key cannot remove a neighboring row and that a rollback preserves both the row and any pending work. Retention can keep the stored row instead. An explicit archive or restore remains a separate operation.
- Distinguish typed application values, presentation masks, permission to rank and the model allowed to receive inputs. Verify with an independent consumer. Avoid a framework-wide prohibition based on presentation metadata.
- Track the remaining storage projection and document envelope through R2, where native input bindings replace them. Verify a standalone collection contains top-level model fields and native identity, with no optional metadata.

At each wave review the public calls as a newcomer, record the concrete consequence of removing each mechanism and verify both presence and absence. Keep the [eleven laws](../../VISION.md#founding-laws) and [capability graph](../architecture/capability-graph.md) in view.

### R0.1 review

**First reading (laws 1, 4, 8, 11).** “If I delete the French translation, what happens to the English one?” [One consumer](../../poc/0/records/src/lib.rs) gives two translations the same article number, a third translation the same language and another account the identical key. SQLite, PostgreSQL and MongoDB must preserve all three neighbors. The [copy job](../../poc/0/databases/tests/removal.rs) that cares about a specific generation checks it inside its transaction. The check stays with that job.

**Ownership (laws 2, 3, 5, 6, 9).** Retention preserves the stored row. A plain SQL table carries [no work sequence](../../poc/0/relational/tests/lifetimes.rs). Only durable work needs to distinguish key reuse across [handoff](../../poc/0/relational/tests/lifetime_handoff.rs). A writer contract still prevents hosts with incompatible declarations from taking turns on a single table. Changing an installed layout requires a migration. No automatic conversion is implied.

**Activation and recovery (laws 7, 10).** [Search](../../poc/0/search/tests/selection.rs) captures text as a LinqR expression. A typed read of a masked email remains possible. Ranking on the same field requires permission to sort before the model sees anything. A permitted field still works. The app chooses what may go to the model. [R2](#r2-review) removes whole rows from ranking. [Lost commit replies](../../poc/0/marketing/tests/publish/acknowledgment.rs) still require reconciliation by key.

The R0.1 provider suites passed on SQLite, PostgreSQL 17, MongoDB and pgvector. The reduced build caught all 66 deliberate faults on its disposable copy. After the final simplification to reuse the locked contract in durable deletion, the SQL suites and root tests passed again on the working tree. Both workspaces passed Clippy with warnings denied. The root also passed its Rust 1.89 tests.

## R1 · Resolve context once

Extend the existing assembly inventory with the declared inputs and outputs needed for inspection. Reuse settings and scope. A contributor decides how to resolve its own layers. Core has no universal precedence list for tenants, tiers, jobs or deployments. Reject unresolved conflicts at the owner that can judge them.

The [layout probe](../../scripts/layout.rs) gives R1 a baseline. On both SQLite and MongoDB, five saves in two partitions rendered two names but called the project reader five times. Inspection alone opened no connection. Repeat the probe with an unrelated language override, a partition change and a new project. A reader can be reused only when its inputs are known to be unchanged.

On entry or a relevant context change, publish immutable effective values and redacted provenance. Avoid copying an entire graph or acquiring a driver for an unused capability. A child override ends with its scope. Verify two unrelated contributors, sibling sessions, cancellation and independent roots.

For lazy operations, share the decision path between execution and `.explain()`. Inspect up to the first required I/O and say which choices remain unknown. Never run a second implementation to predict the answer. A previous explanation cannot authorize execution.

### R1 review

**First reading (laws 1, 4, 8, 11).** “What will this save do? Can I still await it?” [`save.explain()?`](../../pillars/kor-data/README.md#inspect-an-operation-before-it-runs) borrows the proposal. LinqR already gives a managed query the same call. Both inspect the current binding. A [changed assignment](../../poc/0/databases/tests/particles.rs) can still refuse the write. The ordinary caller learns no planning API.

**Composition (laws 3, 5, 6, 9).** [Scope inputs](../../core/kor/src/scope/input.rs) belong to individual readers. An assembly registers them on its existing catalog slots. A setting owner offers a typed key and another module can [supply it](../../core/kor/README.md#let-a-contributor-supply-a-scoped-value). A pin wins. Removing the supplier restores the prior value and removes the runtime edge. The [print job](../../core/kor/tests/scope.rs) uses the same mechanism as resource naming without Data or a tenant vocabulary. In R3 a refused assignment ends sign-in. An absent session leaves the host setting intact.

**Lifetime and failure (laws 2, 7, 10).** The five writes above now resolve the project once on each provider. Two distinct physical names still require two renders. The first request for a snapshot shares its result with siblings. Replacing the input starts a new lifetime. Mutating a value behind an unchanged pointer cannot invalidate a snapshot, so a [live prefix](../../poc/0/databases/tests/particles.rs) explicitly samples each time. Snapshot readers receive only the declared input. Dropping a child leaves its parent intact.

**Limits.** The catalog describes declared dependencies. It cannot enumerate arbitrary Rust reads. Data reports the configured resource and contributions known before native execution. A direct binding may keep its provider private. A guarded wrapper that lacks LinqR inspection stays opaque. A batch explanation leaves the input idle. No execution grant or guarantee of native success follows from a description.

The [layout probe](../../scripts/layout.rs) originally recorded 42.5 MB allocated across 100,000 scopes with one input. Copying installed settings per scope increased that to 48.1 MB. Sharing the immutable installation now takes 22.5 MB in both the empty host and the two-provider host, with 500,000 allocations and zero reallocations in each run. This measures cumulative allocation volume on one Windows build. It establishes no latency guarantee. Snapshot values remain local to their supplying frame.

## R2 · Reuse bound selections and open storage dimensions

Follow [LinqR ADR 0061](https://github.com/sylin-org/LinqR/blob/7245a0a05e26365fa8d66321838179f99d66a937/docs/adr/0061-reusing-bound-selections.md). Phase B uses published LinqR 0.4.3. `Query::clone` requires cloneable stored input and delivery. It preserves the binding, grants no renewed authority and creates no snapshot.

1. Freeze a `Plan::select`. Rank through a named KoR key/text view. Restrict keys **after** the original window. Bind grants at the source or through checked questions, then evaluate a saved question on `std::slice::from_ref(winner)`. Recheck before disclosure where the contract requires it.
2. First try `StorageRelation<Binding>` over `T`. Use per-slot metadata to bind physical resources, container names and mandatory row constraints at each native input before stage zero. Exercise SQL input CTEs and document `$match`. Keep global inputs independent. Refuse missing bindings. Prove key uniqueness and cross-coordinate join behavior, including self joins.
3. Report a reproducible managed dispatch, projection or enforcement gap upstream. Do not assume a new pipeline seal, `under`, `Value`, `with_key`, template field or driver ABI. Never repair an unrestricted read by filtering locally.
4. Evaluate opt-in `save().when(rule)` separately as a native conditional write. Plain saves retain replacement semantics. A caller can choose a domain condition without adopting a framework version field.

### R2 review

**First reading (laws 1, 4, 8, 11).** “Which of these results best match my words?” The [caller](../../poc/0/search/README.md) still supplies only a selection, prompt and limit. The host chooses a text expression. Search adds the key once. A [composite-key loser with an unreadable body](../../poc/0/search/tests/selection.rs) can still participate. Only the winner requires a whole record.

**Composition (laws 3, 5, 6, 9).** [Managed lowering](../../pillars/kor-data/src/provider/managed.rs) takes the model directly. The SQL CTE and MongoDB match constrain the physical input before user stages. No membership proxy, placeholder archive field or document envelope remains. Wrapped collections require an explicit migration. The [two-input compiler](../../poc/0/questions/README.md) binds global and local occurrences independently. Native primary keys bound the local identity. A missing coordinate or an ambiguous local join fails before execution. Managed dispatch still rejects additional inputs. The join proof establishes the compiler contract only.

**Execution and recovery (laws 2, 7, 10).** Published LinqR 0.4.2 lets the [ranker](../../poc/0/search/src/lib.rs) reuse the bound source and plan separately. A cloned binding preserves restrictions. It holds no snapshot during inference. A saved question on each delivered row discards a changed input. The [failure cases](../../poc/0/search/tests/delivery.rs) also cover suspended work. The SQL compiler can name unused fields in intermediate windows. The [relational family](../../families/kor-data-relational/src/execute.rs) supplies nulls for these names without fetching those values. SQLite and PostgreSQL both exercised a mapped title after a window.

**Open decision.** What does `save().when(rule)` mean if the key is missing? A predicate about the previously stored value can only match an existing record. A conditional upsert could still insert. An author who wants either behavior can reasonably be surprised by the other. No current consumer requires that choice. Keep ordinary `save()` unchanged. Before adding an operation, identify a caller, choose the missing-row result, and verify a native conditional replacement and its failure under contention. A pre-read followed by an unconditional save is insufficient.

## R3 · A contributor hosts an application

Start with a [standalone checklist](../../poc/0/checklist/README.md). Freeze its manifest, implementation and tests. Add the [registry](../../poc/0/registry/README.md) to a solution host and then repeat with [training exercises](../../poc/0/rehearsal/README.md). Verify each contributor alone, both together and the original program after removal.

### R3 review

**First reading (laws 1, 4, 8, 11).** “If I remove the hosted service, where will my next note go?” In `TenancyApp.sqlite`, the same file as before. A host can supply an explicit location. An operator can assign another store at sign-in. The application still calls `save()`. The [host](../../poc/0/registry/tests/registry.rs) can write `session.run(&app, add("paper")).with(exercise(7))`. An extra helper that started a second scope would have discarded the session. The training contributor now supplies one value to the existing scope.

**Composition (laws 3, 5, 6, 9).** [Configuration](../architecture/configuration.md) belongs to the capability. The control plane presents the same choice in the operator’s vocabulary. The registry uses an independent `App`, private models and ordinary transactions. Only an assignment crosses into the product. Data uses [one public setting](../../poc/0/databases/tests/source.rs) for deployment and session choices. The former placement policy, separate source declaration and durable database-owner check are gone. A chosen database leaves explicitly declared row predicates and uniqueness rules in place.

**Execution and recovery (laws 2, 7, 10).** The [restart test](../../poc/0/databases/tests/isolation.rs) checks actual SQLite files through installation, omission and restoration. The [control plane](../../poc/0/registry/tests/registry.rs) rejects an unrecognized identity and a conflicting allocation, rolls back duplicate enrollment, and survives a customer rollback. Adding a missing location preserves the current default. A failed open reaches the caller. The same session succeeds after the operator restores the volume. An existing session retains its chosen destination. A [live decision](../../poc/0/databases/tests/particles.rs) supplies both binding and provenance in one read. A preview reserves nothing.

**Removal.** The [reduced build](../../scripts/check_prototype.py) checks the application dependency graph including development dependencies. The checklist runs without allocation, registry, training, PostgreSQL, MongoDB or Storage. A separate [Core reduction](../../scripts/check_subtraction.py) retains a running application with just Core and LinqR. The [layout probe](../../scripts/layout.rs) exercises the same operation on an empty host and one with settings installed.

**Limits.** The registry proves composition with SQLite. `development` requires an explicit build feature and constructor. Production identity, continuous revocation, data migration and remote resource provisioning are separate concerns. The [database example](../../poc/0/databases/README.md) still lists managed models at startup.

### What earns a test

Ask what a user could lose if a plausible change went undetected. A fresh value and a loaded value with the same key request the same deletion. A separate test for each way of constructing the value adds little. Dropping one key component could remove another translation. Dropping a contributed predicate could remove another account’s copy. The [shared test](../../poc/0/records/src/lib.rs) distinguishes those mistakes on three providers.

The [capacity scenario](../../poc/0/relational/tests/capacity.rs) distinguishes reporting a ticket from consuming the last slot. This replaced a test of the staffing declaration itself and removed its test dependency. The [transaction test](../../poc/0/partitions/tests/drafts.rs) gives a rejected draft an unused key, then tries an occupied key with valid contents. Either failure must roll back the other insert. No check assumes an ordering between unrelated errors.

The [layout probe](../../scripts/layout.rs) measures how many names the host retains. Retaining every name indefinitely would be a poor requirement. The check that matters is that retiring the store releases its names. The [ordinary consumer](../../poc/0/databases/tests/particles.rs) checks which records it can see after removal, independent of how names are cached.

### Verification record

The [Rust checks](../../CONTRIBUTING.md#rust-checks) exercised the root on stable with all features and with default features disabled, and on Rust 1.89 with all features. The portable Core builds passed with and without observation. Both workspaces passed formatting and Clippy with warnings denied. Rustdoc ran with warnings denied. The independent launch, extension and regional hosts passed. The [bootstrap](../../scripts/check_bootstrap.py) and [subtraction](../../scripts/check_subtraction.py) exercises also passed.

SQLite, PostgreSQL 17, MongoDB and pgvector ran against real storage. The registry passed with development identity enabled and with that feature absent. The standalone checklist’s manifest, README, source and test hashes stayed unchanged. The [profile](../study/scoped-operations/layout.md) compares a plain host with the configured one. The optional Data flow, name resolution and Media timing probes also ran separately. The test counts across these runs overlap.

After the test review, the root passed with all features and with defaults disabled. The full prototype passed with SQLite, PostgreSQL 17, pgvector and MongoDB. The six optional probes ran separately, including [Ollama](../../poc/0/exhibit/tests/printing.rs) with a local model. Rustdoc still skips the partial README examples. The [reduced build](../../scripts/check_prototype.py) passed without the later contributors. Each of the 66 deliberate faults produced the expected failure in its named test on a disposable copy.
