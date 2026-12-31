# Architectural sufficiency · Review of KoR's first 18 decisions

The [fifth founding law](../../../VISION.md#eight-founding-laws) is adopted. This review recommends changes to the mechanisms in the [Revision 5 decision ledger](kor-revision-5-record.md#6-revision-5-decision-ledger). For the outcome, see the [Revision 6 ledger](kor-revision-6-record.md#6-revision-6-decision-ledger) and [findings](kor-revision-6-findings.md). Revision 6 retains nominal generated keys and settles the detached save contract.

## Start with the smallest useful application

```rust
todo.done = true;
todo.save().await?;
```

A developer who loaded this Todo expects the change to persist or a useful conflict to come back. They should be able to close the program, open it again and find the same Todo. They should also be able to leave out jobs, live subscriptions, AI, an HTTP server and the CLI.

For that application the save needs the entity, its observed identity and revision, the authorized route and the applicable write guarantees. It has no reason to start a dispatcher, maintain subscriber state, index unrelated predicates or record every edit. A declared guarantee must still have an owner. If a required contributor is missing, composition must fail.

**The biggest reduction is to let each component consume facts its neighbor already established.** KoR needs a place to compose the application. A central engine that interprets every pillar's policies would make every new pillar a change to the core.

## Three places to remove machinery first

### Build the application once

Use `app.with(support)` to identify the domain. Let each installed pillar bind the declarations it understands. Data builds its reverse dependencies. A web or MCP exposure binds a named query, its permitted view and the operations the author chose to publish. The host checks that every requested guarantee has a compatible owner. A missing or ambiguous binding is an error.

The resulting bindings are the material for `kor explain`. A second registry that reinterprets the same declarations could disagree with the running application. LinqR already supplies [rules](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/ir/plan.rs#L146), [detached questions](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/question.rs#L1) and [field usage](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/ir/plan.rs#L1111). Preserve those objects through binding.

Keep the core ignorant of SQL isolation modes, HTTP roles, retry schedules and AI routing. Adding an HTTP exposure must not be how a data invariant becomes registered. Start a headless worker with the same domain and verify it rejects the same invalid save.

### Publish a revision only after commit

For a synchronous command, keep the working values inside the transaction. A caller's existing stamp stays at the observed revision until commit succeeds. A new tracked result can be constructed after commit. On a rollback, discard the working values. This removes the need for a list of escaped provisional stamps and code to invalidate each one.

There is still a real failure to handle. A commit can succeed just before the caller loses the acknowledgment. Where retry safety is promised, give the operation a durable identity and let the caller recover the committed outcome. A generated entity ID alone cannot establish whether a command and its effects ran.

### Share the original and final state

For each touched identity within its route and scope, retain the first committed value and the final proposal when an active guarantee needs them. This pair answers several different questions.

| Consumer | Question | Work it owns |
| --- | --- | --- |
| Data | Would the proposed state violate a declared invariant? | Validate the final proposal in business scope under the store's concurrency guarantee. |
| Transition guard | Did a restricted change occur? | Compare the relevant business values before and after, including entry and exit. |
| Preview | What would this call change? | Run the same preparation and validation, return the permitted diff and discard the proposal. Recheck on apply. |
| Jobs | Did a durable reaction become due? | Use [whole-row membership changes](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/ir/plan.rs#L180) and persist required outbox rows in the transaction. |
| Stream | What changed for this subscriber? | After commit, recheck authority and compare the [permitted selection](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/src/exec.rs#L818). |

An edit from priority 3 to 10 and back to 3 produces no membership transition. Two explicit business events raised during the same operation can still represent two real occurrences. Keep those occurrences separately. A private field change can matter to a job while leaving every public projection unchanged.

## Decision review

Each row names the smallest mechanism worth keeping and the case that would expose an overcorrection. These are proposed checks for the [delivery plan](../../plans/delivery.md).

### Application surface and identity

| Decision | Recommendation | Evidence to require |
| --- | --- | --- |
| `KOR-ADR-001` · Application idiom | **Keep** ordinary Rust methods. Require framework participation only for behavior that another component consumes. | A pure `todo.complete()` works in a unit test without constructing a host. |
| `KOR-ADR-002` · Observation and entity | **Keep** the distinction. Reuse LinqR for read-only values. | A telemetry observation supports queries without acquiring a generated ID, mutation operations or a data route. |
| `KOR-ADR-003` · Role attributes | **Narrow** generation to what the role requires. Derive capabilities from actual field bounds. Do not grant publication, copying or ordering merely because a type is an entity. | A string-keyed entity compiles, sensitive fields stay out of generated diagnostics, and an entity without an exposure has no public route. |
| `KOR-ADR-004` · Provenance | **Keep** one stamp per observed value. Publish it on commit. Drop the proposed need to repair provisional stamps outside the transaction. | A stale clone fails. A rollback leaves the previous stamp intact. Reusing a deleted key cannot validate an old stamp against a new lifetime. |
| `KOR-ADR-007` · Identity | **Remove** the mandatory nominal wrapper. Generate a UUIDv7-backed `id` before persistence by convention. Honor an explicit key's type and value. Allow a domain newtype when the distinction matters. | A new parent can be referenced before save. A string-keyed country has no extra UUID. Two raw UUIDs remain interchangeable in Rust. |
| `KOR-ADR-008` · Relationships | **Narrow** an edge to the declared target and field role. Use the child-side trait for inverse navigation where needed. Do not infer a relationship, cascade, access grant or validation rule from a matching scalar type. | Two links to Agent have different roles. A reporter edit has no effect on assignment capacity. An unrelated UUID field creates no edge. |

### Queries, composition and storage

| Decision | Recommendation | Evidence to require |
| --- | --- | --- |
| `KOR-ADR-005` · Query execution | **Narrow** KoR's wrappers to name, host binding and awaitable execution. Leave query algebra and evaluation in LinqR. | The instance predicate, query, watch and exposure use one declaration. A detached question can be inspected without performing I/O. |
| `KOR-ADR-006` · Scope propagation | **Keep** a scoped execution boundary. Bind the host and required scope before access. Treat spawn lints as advice. A watch retains enough context to reauthorize without retaining an open transaction. | Bypassing the spawn helper cannot select a default tenant. Revocation during refresh prevents the next forbidden delivery. |
| `KOR-ADR-009` · Relational invariants | **Narrow** the reverse index to declared edges, predicate dependencies and contributed membership changes. Begin with conservative checks of affected parents. Defer general monotonicity analysis. | Restoring a ticket can consume capacity without changing its assignee or stage. A capacity reduction can fail without any ticket edit. |
| `KOR-ADR-010` · Serialization | **Keep** the shared conflict point in the store. Let the adapter choose the mechanism. Revalidate against authoritative state after contention. | Two independent writers compete for the last slot. Exactly one succeeds even when each caller can see only part of the population. |
| `KOR-ADR-013` · Atomicity | **Keep** one transaction owner per indivisible operation. Check fixed bindings at startup and dynamic routes before effects. | Two SQLite files use the same provider. A command spanning both is refused before either file changes. |
| `KOR-ADR-017` · Capability checks | **Reuse** the selected provider's existing compilation and refusal paths. Check fixed plans at build and dynamic questions at binding. Eliminate a second KoR table of supported operators. | A supported startup plan does not authorize an unsupported ad hoc query. No partial result or silent local scan is returned. |
| `KOR-ADR-018` · SQLite | **Reuse** the [managed worker](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-sqlite/src/driver/mod.rs#L120). Add one transaction-bound execution primitive upstream. KoR supplies the business work. | Begin before decision reads. Refusal rolls back both entity and outbox. Re-entering the same worker or escaping its session is impossible or rejected. |

### Commands, consequences and views

| Decision | Recommendation | Evidence to require |
| --- | --- | --- |
| `KOR-ADR-011` · Commands | **Share** one ordinary function and one managed execution path. Preview discards the proposal. Submission records inputs for later execution through the same path under current authority. | A previously valid preview becomes invalid when the last slot is taken. Applying it and executing the queued command both refuse. |
| `KOR-ADR-012` · Determinism | **Narrow** replay guarantees to controlled inputs and effects. Keep repeat execution in tests. Retry only work whose effects are safe to repeat. | A command that sends an external message twice can produce identical row diffs. A double-run comparison cannot certify its purity. |
| `KOR-ADR-014` · Reconciliation | **Share** original and final values. Drop per-save membership logs. Keep explicit events and the durable outbox where requested. | A canceled change produces zero membership jobs. A hidden-only edit produces no subscriber delta. Explicit occurrences survive. |
| `KOR-ADR-015` · Reactions | **Reuse** the normal guarded write after external work. Keep revision and eligibility checks. Acknowledge the durable job atomically with its result where they share a store. | A crash after provider success and before local recording can repeat the remote call. A single charge needs provider idempotency or reconciliation. |
| `KOR-ADR-016` · Views | **Reuse** the generated named [projection](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr-macros/src/derive/projection.rs#L27) across explicitly exposed consumers. Each boundary still checks access. | A renamed field fails compilation. A correctly typed private summary is still denied to an unauthorized reader. |

## Where the recent proposals add too much

**Command syntax.** A macro that emits a separate implementation for every mixture of plain and tracked references needs up to `2^n` combinations for `n` participants. The [two-argument experiment](KoR-application-experience-review.md#53-three-compiler-verified-surface-simplifications-rustc-1890-and-11001) establishes that dispatch works for the tested pairs. Try one borrowed participant conversion per parameter and a separate managed call by key. If keeping the same spelling forces an expanding list of implementations or poor diagnostics, keep the ordinary function and give the managed call one explicit entry point. Test a third participant before committing to the syntax.

**Identity and replacement.** A raw key answers which record. The stamp answers which version the caller observed. Neither establishes permission to replace a row. The [first-save discussion](KoR-application-experience.md) and [independent review](KoR-application-experience-review.md) disagree on a detached save colliding with an existing key. That is a product decision. Decide the outcome explicitly before choosing verbs. Do not infer replacement intent from whether a UUID looks freshly generated.

An alias such as `type KeyOf<T> = <T as HasKey>::Key` can carry the target in the declaration for the macro to record. The alias conveys no nominal distinction after type resolution. In isolated LinqR 0.4.0 probes on Rust 1.89.0 and 1.100.1, optional UUID and string-key joins worked, and a ticket ID also compiled as an agent ID. Blanket string-key conversion accepted `Id<Currency>` in a country lookup. Minimal reproductions of the proposed blanket equality and key conversions collided with existing same-type implementations (`E0119`). Leave those conversions out. When swapping identifiers must be a compile error, use distinct domain types at the relevant boundary.

**Transition rules.** If the business requires an on-shift agent for a new active assignment, compare the effective owner before and after. The effective owner is the assignee while the ticket is active and assigned, otherwise absent. Check a newly present or changed owner under the same transaction as the save. Reopening a resolved ticket can activate an unchanged assignee. A field-change hook misses that case. Clocking out later changes no assignment. This one comparison uses the existing pair of rows and needs no separate transition engine.

**Sensitive output.** The proposed sensitivity engine in the [specialist review](KoR-application-experience-review.md#52-compile-time-and-boot-time-sensitivity-taint-propagation-pii-laundering) tries to infer arbitrary information flow. Start with a narrower contract. Give the public-summary operation a permitted input view. An operation that needs a private description must keep its output restricted until an authorized release step. Make opaque or unknown output ineligible for automatic publication. Test a model that echoes the description verbatim. Local execution alone says nothing about who may read that echo.

**Later infrastructure.** Let an outbox reader recover work without a broker. Add broker wakeups when measured latency warrants them. Add a cache when a measured read needs it and scope, revocation and invalidation are accounted for. Generate an additional client or compact tool protocol when a real consumer demonstrates the need. None of these capabilities should be required to save a Todo.

## Where to start

1. **M0.1–M0.3.** Run the Todo example with only persistence. Inspect its dependencies and active bindings. Then enable the support domain without Web or MCP and prove its invariants still apply.
2. **M0.4–M0.6.** Keep one guarded commit path. Test two writers, a rollback, a canceled transition and a revoked subscriber. Disable each essential check in isolation and confirm its test fails.
3. **M0.7.** Explain one refusal from the plan and bindings used to make it. Remove the CLI and repeat the operation. It must fail for the same reason.

The measure of a smaller core is what an application can leave out while retaining every guarantee it asked for.
