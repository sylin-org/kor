# KoR workspace and delivery plan

*29 December 2026 · [Revision 8 decisions](../architecture/decisions.md#6-revision-8-decision-ledger) · [Findings](../study/2026-12-29-preliminary/kor-revision-8-findings.md) · [Capability study](../study/2026-12-29-preliminary/kor-capability-study.md) · [M0 acceptance cases](#m0-acceptance-cases)*

We want to know whether two people can change the same application safely. Start with a supervisor and a worker competing for the last assignment slot. A compiler experiment can tell us whether a declaration works in Rust. The evidence we need here is what actually commits, what the losing writer gets back and what a subscriber sees.

The [prototype epic](prototype.md) asks a separate question. Can independent contributors give an application new capabilities without requiring a change to core? It tests [value placement](../study/value-placement.md) early. The ticket cases below remain the first delivery milestone.

## 1. Engineering invariants and repository boundaries

1. **Reuse LinqR.** LinqR owns query algebra, single-row policies, storage compilation and reusable engine operations. KoR owns which policies apply, persistence provenance, relationships, transitions, authorization and durable consequences. Keep a single binding for each guarantee so execution and `kor explain` cannot disagree.
2. **Keep the domain portable.** Enforce `unsafe_code = "forbid"` in every `kor-*` crate. With default features disabled, `kor` depends only on `kor-core`, `kor-macros` and `linqr`. Check the pure build on `wasm32-unknown-unknown`. Keep runtimes, providers and `linqr-store` behind the data boundary. Pass `PhysicalTemplate`, parameters and relation names there without exposing driver types to the domain.
3. **Prove enforcement.** Include a remedy in each public trait's `#[diagnostic::on_unimplemented]`. Lints can recommend `kor::spawn` and frame-owned time and IDs. Enforcement must survive a skipped lint. For every new operator, scope rule or adapter, disable its essential check in a test and show that the relevant case fails.
4. **Respect [developer sovereignty](../../VISION.md#developer-sovereignty-in-practice).** Conventions fill the gaps left by developer intent. They never supersede it. Test each default alongside an explicit application choice. Caller input cannot grant access. Honor the scope, invariants and guarantees the developer chose. See the [sixth-law audit of all 18 decisions](../architecture/developer-sovereignty.md).

---

## 2. Cargo workspace topology

The directory names describe the proposed owners of each responsibility. As the first crates land, check their actual dependencies. A pure domain build should need only `kor-core`, `kor-macros` and `linqr` through the facade. Keep `linqr-store` and provider dependencies on the data side of the boundary.

```mermaid
flowchart TD
    App["Application crate (uses `kor::prelude::*`)"] --> Facade["kor (feature-gated facade)"]
    Facade --> Core["core/kor-core (declarations, provenance, query bindings, scope, composition)"]
    Facade --> Macros["core/kor-macros (#[entity], #[value], #[view], #[prompt], #[event], #[command])"]
    Core --> LinqR["linqr"]

    Facade -.->|"feature = data"| Data["pillars/kor-data (routes, invariants, commit and reconciliation)"]
    Data --> Store["linqr-store"]
    Facade -.->|"feature = jobs"| Jobs["pillars/kor-jobs (Transactional Outbox, 3-phase #[on_enter], Schedules)"]
    Facade -.->|"feature = stream"| Stream["pillars/kor-stream (WatchStream, Router hub, DeliveryHost)"]
    Facade -.->|"feature = web"| Web["pillars/kor-web (Axum REST, SSE, OpenAPI 3.1, client.mjs, Studio)"]
    Facade -.->|"feature = mcp"| Mcp["pillars/kor-mcp (linqr-wire + linqr-codec MCP, preview/apply tools)"]
    Facade -.->|"feature = ai"| Ai["pillars/kor-ai (AiElection, model routing, Policy repair, AiReceipt)"]

    Facade -.->|"feature = sqlite"| Sqlite["kor-sqlite"]
    Sqlite --> Data
    Sqlite --> SqliteDriver["linqr-sqlite (managed worker + immediate tx)"]
    Facade -.->|"feature = postgres"| Pg["kor-postgres"]
    Pg --> Data
    Pg --> PgDriver["linqr-sqlx (PostgreSQL + pgvector)"]
    Facade -.->|"selected providers"| Docs["Document, key-value, columnar and vector adapters"]
    Docs --> Data

    Contribs["contributors/* (kor-tenancy, kor-soft-delete, kor-classification, kor-auth, kor-identity, kor-storage, kor-cache, kor-koi)"] --> Core
    Testing["testing/* (kor-conformance, kor-sim) & cli/kor-cli (explain, verify, diff)"] --> Core
```

| Tier | Crates | Role |
|---|---|---|
| `core/` | `kor-core`, `kor-macros`, `kor` | Domain declarations, identity and provenance contracts, LinqR bindings, execution scope, module composition and the feature-gated facade. |
| `pillars/` | `kor-data`, `kor-jobs`, `kor-stream`, `kor-web`, `kor-mcp`, `kor-ai`, `kor-cutover`, `kor-analytics` | Enforce relational invariants, reconcile committed changes, deliver live answers through `DeliveryHost`, serve web and MCP requests, and coordinate AI workflows. |
| `adapters/` | `kor-sqlite`, `kor-postgres`, `kor-mongodb`, `kor-parquet`, `kor-redb`, `kor-qdrant`, `kor-ai-{onnx,openai,ollama,anthropic,gemini}` | Bind store and model operations to providers and check which guarantees each can honor. |
| `contributors/` | `kor-tenancy`, `kor-soft-delete`, `kor-classification`, `kor-auth`, `kor-identity`, `kor-storage`, `kor-cache`, `kor-koi` | Supply scope, lifecycle, encryption, OIDC and OAuth 2.1, `BlobRef` cleanup, tagged caching and optional Koi and S² integration. |
| `testing/` & `cli/` | `kor-conformance`, `kor-sim`, `kor-cli` | Test adapters and application scope, simulate failures and explain behavior through `kor explain`, `verify` and `diff`. |
| `samples/` | `first_use`, `garden_coop` (chapters 1 to 4), `paradigm_shift`, `pulse_desk` | Carry an application through successive requirements and run earlier examples again to catch regressions. |

---

## 3. Work shared with LinqR

The initial assessment used LinqR 0.4.0. M0.1 can test construction, identity, classification metadata and per-instance provenance on that baseline. Before proposing upstream work, compare the chosen revision with the [later changes to projection lineage and local query completion](https://github.com/sylin-org/LinqR/commit/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95).

**M0.2 binds policies and delivers native queries.** Retire [`PolicyExt`'s empty fallback](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/policy.rs#L193) upstream. Require an explicit policy binding in generic code. Test rules across modules using concrete paths for the entity and generated proxy. [LinqR 0.4.0 forms a local proxy name](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr-macros/src/rules.rs#L109).

Keep LinqR's native rules, plans and questions. A [Rust 1.89 probe on `50987378`](../study/2026-12-29-preliminary/kor-revision-8-findings.md) exercised synthetic rows with two KoR [`Answer` implementations](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec.rs#L206) for `()` and `Reporting<M>`. Both use [`Dispatch`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec/futures.rs#L19) and mode-specific [`QuestionAsync`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec.rs#L157). Test these doc-hidden interfaces against each supported terminal and real storage. The [stock async adapter](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec/adapter.rs#L277) fixes the output row type. An open `AsyncFamily` blanket implementation overlaps the [`Ready` implementation](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec.rs#L242) and fails with `E0119`.

**M0.3 establishes writer compatibility.** Identify the active version of each enforced contract on the affected tables. Check cooperating writers against it in the write transaction or behind a deployment barrier that excludes incompatible sessions. A successful startup check can go stale.

**M0.4 needs one managed SQLite operation.** Add `driver.immediate(move |tx| ...).await` to the [existing worker](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-sqlite/src/driver/mod.rs#L120). One submission begins `BEGIN IMMEDIATE` before decision reads, runs synchronous typed queries and parameterized writes, and reports the commit outcome. Prevent reentry and escaped handles. Roll back on refusal or preview and [retire an unusable session](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-sqlite/src/driver/codec.rs#L666) if cleanup fails. Test cancellation both before and after admission.

Verify the [physical schema](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-sqlite/src/catalog.rs#L125) and fetch the complete entity and stamp in one SQLite statement. Test [remapping the question](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/question.rs#L85) through a generated projection onto the stored fields. Check that tenant, lifecycle and [the permit's row restriction](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/restricted.rs#L159) apply before ordering and limits. [`Permit::check`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/permit.rs#L318) only checks column access. Compare projected and complete reads against the same permitted keys. Establish what the existing mapping cannot express before proposing any upstream change. Matching column prefixes alone cannot prove correct hydration.

For capacity, count active assignments for the affected scoped parent inside the transaction. Audit excess counts with LinqR's existing [join and grouping](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/QUERY.md?plain=1#L526). An agent with zero matching tickets cannot exceed an unsigned capacity. A lower bound needs explicit coverage of absent groups.

**Before tracked keyset pagination.** [`SeekOp<Out>`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec.rs#L378) loses the distinction between whole rows and projections. Preserve that mode through the terminal and [saved-question composition](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec/terminals.rs#L194). Prove complete stamped rows, [cursor columns and lookahead](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/seek.rs#L597) together. Until then, keep tracked pagination unavailable. This does not delay `find`, `first` or `all`.

**M2 reuses [caller-owned PostgreSQL transactions](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-sqlx/src/pg.rs#L545).** Keep parent locking, guarded writes and retry policy in `kor-postgres`. Surface serialization conflicts distinctly if the existing error path cannot preserve them. Consider broader relationship operators upstream only when a standalone LinqR use case justifies them.

---

## 4. Delivery milestones

### Milestone 0 · Save a ticket and protect the last slot (`M0.1` to `M0.7`)

Start with a Todo and managed SQLite. Save it, reopen the database, edit the loaded Todo and save again. A stale copy must fail. This application needs no jobs, subscriptions, AI provider, server or CLI.

Then add the support domain. Start with the assignment rules and Data alone. Run the same invalid assignment directly and through a command. Repeat after enabling scope contributors, reactions and watches with their required providers. Use a controlled local stand-in for `prepare_reply`. Repeat the refusal with the CLI removed. The [Revision 8 decisions](../architecture/decisions.md#6-revision-8-decision-ledger) govern the [cases below](#m0-acceptance-cases). The [findings](../study/2026-12-29-preliminary/kor-revision-8-findings.md) record alternatives and counterexamples.

| Sub-stage | Scope & exit proof |
|---|---|
| **M0.1 · Domain** | Generate the conventional identity before persistence. Exercise explicit business keys, `#[protected]` hints, ordinary business methods and per-instance `Tracked<T>` provenance. Keep the pure build independent of storage. |
| **M0.2 · Expression** | Keep inherent LinqR rules on values and proxies. Use `ticket.needs_attention()` and `Ticket::query(\|t\| t.needs_attention()).all().await?` across crates. Bind the concrete single-row policy. Compile a `#[view(Ticket)]` with an optional nested path and refuse unapproved disclosure. |
| **M0.3 · Composition** | Assemble `app.with(domain)`. Bind module policies and enforced relationships independently of published views. Reject missing or ambiguous owners. Derive each writer's required contracts from these bindings. Data combines `LogicalPlan::needed_fields` with relationship, tenancy and deletion facts. Check fixed requirements at startup and actual scope, route and ad hoc queries when bound. |
| **M0.4 · Persistence** | Load complete entities and their revisions together. Exercise the save contract below inside the proposed SQLite operation. Keep working values private until commit and return recoverable edits on failure. Reject an indivisible operation across two SQLite files even when both use the same provider. |
| **M0.5 · Guarantees** | Run each synchronous managed attempt in one worker submission. Serialize on affected parents before authoritative reads. Check final state in business scope, read stability and active-owner entry. Pin time and IDs within a replayable attempt. |
| **M0.6 · Consequences** | Reuse original and final state. Commit required outbox rows with the write. After commit, reauthorize each subscriber and apply `selection.change`. Run reaction work outside the lock and recheck eligibility and revision before saving the result. |
| **M0.7 · Explanation** | `kor explain` reads actual bindings and refusals. `kor verify` reports undecidable single-row cases as unknown. `kor diff` distinguishes possible changes from observed changes. Removing the CLI leaves enforcement intact. |

#### M0 contracts

**Identity and construction.** A small declarative `new!(Todo { title, done: false })` supplies only the generated ID. Allocate it before the first save from the same replay-aware source as `TodoId::new()`. Reject an explicit `id` or `..base` in the helper. Use ordinary Rust literals to supply an ID or a business key. Leave missing business fields to Rust's required-field diagnostics.

Generate a concrete nominal key such as `AgentId`, transparent over UUIDv7. `Id<T>` names `<T as HasKey>::Key`. Honor an explicit `#[key]` field's Rust type verbatim. Resolve the target of `Option<Id<Agent>>` from the declaration. Use the target's declared key in inverse queries, including a non-`id` field such as `Country.code`. Require neither a redundant `#[to]` nor a handwritten conventional `id` field.

**Policy binding.** Bind the concrete entity's local policy once. Combine explicitly installed module contributions with [`Policy::and`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/policy.rs#L320), rejecting duplicate codes and predicates. Use the same combined policy for generic saves, validation and audits, even when the app exposes no routes. Give bare declarations stable codes. A failed `#[must]` rejects the write. A failed `#[should]` can be reported without rejecting it. KoR evaluates relational and transition checks using the additional facts the transaction supplies.

**Managed reads.** Every complete, authorized, identity-preserving entity read returns `Tracked<T>`. Bind the entity, identity, scope, route and observed revision from one snapshot. A second lookup for the latest stamp could let an old row overwrite an intervening edit. Refuse an incomplete entity read or offer a permitted projection.

Reject `Todo::query(|t| !t.done).distinct().all()` at compile time. LinqR [marks the result as projected](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/query/source.rs#L510) even though it still names the entity. Returning a detached `Todo` would turn the next save into a create. Apply the same restriction to other materializing terminals and saved questions. Selecting a field and then calling `distinct()` returns plain values.

Keep views plain, even when they contain a key. Exposing a full revision or an equivalent changing token can reveal a private edit to a caller who sees no change in the view. The default write check uses the full tracked stamp. Experiments with concurrency checks scoped to a view or a command are outside these acceptance cases.

**Save contract.** Enforce permissions, scope and applicable invariants on every path, including a deliberate replacement.

| Receiver and operation | Observed fact | Required result |
| --- | --- | --- |
| `todo.save().await` on `T` | No observed revision | Atomically create only if the scoped key is absent. Return `Tracked<T>` after commit. On a conflict return the unsaved value through `SaveError::recover()`. |
| `todo.save().await` on `Tracked<T>` | Observed identity, scope, route and revision | Require the same identity, scope and route. Replace only a live row matching that revision. Preserve edits on refusal. Publish the next stamp only after commit. |
| `todo.upsert().await` on `T` | Explicit intent to create or replace | Insert when absent or replace a live row after reading its authoritative pre-image in the transaction. Reconcile consequences against that pre-image. |
| Restore | A retained tombstone and authority to restore | Require explicit restoration. Neither save nor upsert revives a tombstone. Apply the same entry and capacity checks as a new active assignment. |

The adapter must never reuse a committed revision token for the same scoped key, even across hard deletion and recreation. Test that property without dictating a global sequence. A generated ID or a stale revision cannot identify which writer committed. When outcome recovery is promised, persist a receipt under a durable operation identity in the same transaction. Otherwise report uncertainty if acknowledgment is lost.

**Commands and membership.** Leave `fn approve(...)` callable on ordinary Rust values. Generate the sibling module `approve` with `approve::call`, `approve::preview` and `approve::submit`. Ordinary calls use native reference coercions. No tuple dispatch is required. Managed calls validate the proposal under current authority. Preview discards it. When jobs are enabled, submission queues inputs and execution rechecks them. A successful preview grants no right to apply stale work.

**Relationship integrity.** Each active enforced relationship needs a live parent in the final state of the transaction. Resolve scope from the target. A tenant-local parent must match its tenant. A global catalog can serve many tenants. Apply the declared role and lifecycle rules to decide which references remain active, including any explicit historical exceptions. Default to `Restrict` for soft and hard parent deletion while active dependents remain. Serialize competing changes and refuse a cooperating writer that cannot uphold the active contract, even if that binary never registered the child type. Unmanaged SQL needs separate database enforcement or access controls.

Compare the original and final active owners for each ticket in scope. A missing, deleted or non-assigned ticket has no active owner. For `Sam → Jo` the assigned ticket can be `Modified` while the Sam edge exits and the Jo edge is `Entered`. Check Jo's shift on entry under the same serialization that protects capacity. Revalidate affected capacities against all final active tickets in business scope, including tickets hidden from the caller. An unchanged assignment does not prevent its owner from clocking out.

**Classification.** Use `#[protected] description: String` and `#[protected] draft: Option<DraftReply>` on the ticket. The hint goes to leaves such as REST. Application code keeps ordinary Rust values and query semantics. [ADR-003 is deprecated](../architecture/developer-sovereignty.md#adr-003-is-deprecated). Core needs no masking policy engine.

**Storage.** The author declares one domain type. Generate private mappings only where storage needs additional fields. Preserve every stored field on complete reads. [Defaulting a skipped field](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr-macros/src/derive/struct_derive.rs#L221) can silently replace a saved draft with `None`.

**Watches and reactions.** A private edit changes the stored revision even when the public projection is identical. Compare permitted values by stable key for delivery. Recheck the full observed revision for pending work. [`Track`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-stream/src/keyed.rs#L696) calls `ExecAsync` directly. Check authority before each read and again before delivery, including when [a refresh was already pending](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-stream/src/changes.rs#L127). End a revoked watch with `AccessDenied`. Treating revocation as an empty snapshot could [send old values in exit events](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-stream/src/keyed.rs#L222).

#### M0 acceptance cases

Run these 25 cases with the smallest relevant set of components. Cases involving jobs or watches enable them locally. Test caller restrictions with a local permit and simulate revocation without an HTTP server. No case requires a live AI provider, PostgreSQL or a LAN service. [Case 26](#case-26-index-advice) belongs to the provider milestone.

| Case | Required observation |
| --- | --- |
| 1. Direct saves | Two independent SQLite handles race for the last slot. Exactly one assignment commits. |
| 2. Commands | Repeat the race through `#[command]` and once with one direct save and one command. A previously valid preview or queued call must recheck the last slot. |
| 3. Two relationships to Agent | A reporter-only edit skips the capacity check. A new assignee triggers it. |
| 4. Capacity reduction | Race the reduction with an assignment. No committed outcome exceeds capacity. |
| 5. Restricted caller | Allow complete reads of permitted rows. Hide one same-tenant ticket that would sort first. Compare complete and projected reads after remapping and limiting to one. Both return the first permitted ticket. The hidden ticket still counts toward capacity. |
| 6. Tenant-local IDs | Equal IDs in different tenants affect only their own records and counts. A task missing required scope refuses access even if it bypassed `kor::spawn`. |
| 7. Restore | Restoring a deleted ticket rechecks capacity even when its assignee is unchanged. |
| 8. Canceled edits and revocation | Priority `3 → 10 → 3` emits no membership job or stream event. Explicitly raised occurrences survive commit. Revoke access before a refresh and verify no query starts. Revoke while a read is pending and discard its result. Both watches end with `AccessDenied` and no synthetic exits. |
| 9. Rollback | No caller can use a provisional revision from a failed transaction. |
| 10. Cancellation before commit | When the transaction aborts, no rows, effects or success receipt survive. After admission the worker may finish even if the caller stops waiting. |
| 11. Cancellation after commit | For a command promising recovery, retrieve the receipt by operation identity without repeating effects. An ordinary save without a receipt cannot infer success from a duplicate key. |
| 12. Restart during `prepare_reply` | Resume work, recheck eligibility and revision, and never overwrite a newer draft. |
| 13. Cross-crate contribution | An invariant declared outside the entity crate still guards direct saves without a web host. |
| 14. Rule deployment | Lower the cutoff from 8 to 7 on seeded rows. Show new matches and zero historical jobs under `OnDeploy::NewTransitionsOnly`. |
| 15. Key reuse | Load `Country("BR")`, hard-delete it, recreate it, then try the stale save. The new lifetime survives unchanged even across a database restart. |
| 16. Developer control | With no web host, pass the ticket description to an ordinary `fn(&str)` and assign a new `String`. Save, query by the new text and verify it persisted verbatim. Repeat without `#[protected]`. Application behavior must match. |
| 17. Active-owner entry | With spare capacity, refuse assignment, reassignment, reopening and restore to an off-shift owner through direct and managed writes. Allow clock-out and unrelated edits to existing assignments. |
| 18. Detached writes | Race two creates of the same key. One succeeds and the loser recovers its edits. An authorized explicit upsert replaces a live row. Both verbs refuse a tombstone until explicit restore. |
| 19. Tracked conflicts | Refuse key, route or scope changes and stale writes. Compare proposed and current values only where the current read permit allows. Report historical changes only with an authorized baseline from the observed revision. Return `Conflict::Unavailable` without a revision or diff when the row cannot be disclosed. |
| 20. Concrete policy | A generic save rejects a known invalid row and accepts a warning-only row. The same policy reports both through an audit. Substituting an empty policy must break the test. After retiring the blanket fallback, require generic lookup without an explicit binding to fail compilation. |
| 21. Cross-crate calls | In a consumer crate, reject swapped generated IDs at compile time, preserve explicit key types, query an inherent rule and call a three-participant command on mixed plain and tracked references. Verify the sibling module's managed calls without importing a generated dispatch trait. |
| 22. Tracked entity reads | Require `Option<Tracked<Todo>>` for `find` and `first` and `Vec<Tracked<Todo>>` for `all`. Verify the same value types alongside reports from `measure` and `observe`. Edit and save each result. Interleave another writer to catch a separate stamp lookup. A stale edit must fail. Refuse tracked reads under partial field grants. Entity `distinct().all()` must fail to compile. Scalar `select(...).distinct().all()` returns plain values. |
| 23. Scoped live parents | Refuse an unsaved, wrong-tenant or deleted parent. Allow a global catalog and parent plus child created together in either order. Race assignment against parent deletion. Repeat with a parent-only writer and an open session predating a contract upgrade. Block incompatible writes, including soft deletion and capacity reduction. Allow authorized deletion once no active enforced edge remains. |
| 24. Private edits | Pause `prepare_reply` after its read. Edit only the description while eligibility holds. Reject the stale result. The public `AttentionItem` and stream reveal no change or revision. Store `Some(draft)`, reopen, edit only the subject and save. Verify the description and draft both survived. A missing column must never decode as an absent draft. |
| 25. Construction and replay | Compile `new!` with field shorthand. Reject missing required fields, supplied IDs, `..base` and business-keyed entities. Accept plain literals with explicit IDs or business keys. Force a retry after allocating two IDs. With the same pinned inputs, the retried command commits the same two distinct IDs in the same order as a clean run. |

---

### Milestone 1 · Serve the same operations over Web and MCP

Give a team an HTTP API, live updates over SSE and MCP tools from the operations it chooses to publish. The team should be able to test who can use each operation without writing a controller for every entity.

- **`kor-web` (`Axum`) and `kor-auth`.** Derive read, write and transition routes (`GET /tickets/needs-attention`, `POST /tickets/{id}/assign`). Support `KeyedView` SSE, RFC 9457 refusals, `Posture` gates, ES256/EdDSA bearer auth and a `DevelopmentOnly` `/auth/dev` persona switcher. Describe permitted inputs and published answers separately in OpenAPI 3.1 and the zero-build `/_kor/client.mjs` with `.d.ts`.
- Build `kor-mcp` with `linqr-wire` and `linqr-codec` over stdio and Streamable HTTP. Describe typed IDs with `x-kor-reference`. Expose permitted entity queries and `#[command]` preview and apply tools. Measure a two-tool discovery and execution mode against the full tool list.
- Test explicit field encryption at rest in `kor-classification` with `#[classified(encrypt_at_rest)]`, authenticated encryption and scope-bound keys. Refuse unsupported substring and range queries on ciphertext at `app.build()`. Use `kor-telemetry` to connect `linqr-tracing` to `tracing` and OpenTelemetry over OTLP.
- Let an application run the same checks as the pillar with `kor_conformance::certify_app!(support)`. Show which test fails when a required check is removed.
- **Sample proof.** Port `FirstUse` (`Approval`) and `GardenCoop` Chapters 1 and 3. Verify that HTTP and MCP apply the same transition guards as direct saves. Check what each audience sees in errors, conflict details, public views and SSE.

**REST acceptance check.** Mark `Customer.phone` and `Customer.email` as `#[protected]` strings. With no field read grant, default REST masks both. Grant phone read and verify only the phone appears in full. Remove that grant. For one partner, have application code supply “Call the branch office”, the last four digits, then the full stored phone verbatim. Each response must preserve the exact supplied value without an override attribute or a second mask. Email and other audiences keep their defaults. Rendering leaves storage unchanged. Naming a field cannot grant the caller disclosure, filter or write access. Reapplying a mask during serialization must fail this test.

---

### Milestone 2 · Move an existing application between stores

Try moving the same domain model between relational, document, key-value and columnar stores. Record which operations transfer unchanged and where an adapter must refuse a request.

- **Providers.** Add `kor-postgres`, `kor-mongodb`, `kor-redb`, `kor-jsondoc` and `kor-parquet` with explicit capability checks. On PostgreSQL, serialize affected parents with a lock or guarded revision advance. A decision about a population, including the absence of a match, needs serializable protection or an equivalent guarantee before its first decision read. Refuse unsupported operations and bound retries to replay-safe work. Only accept `#[unique_per]` when the adapter can enforce the scoped constraint.
- Use `ParadigmShift` to exercise `Data::partition("2026_12")`. Bind physical relations through `relations: &[String]`, provision partitions separately and retain the partition on shared Outbox entries. Try an existing table with `#[relational]`, two-way `#[stored(...)]` codecs and `StorageLifecycle::External` to prevent schema changes.
- **Legacy data audit.** Use the same bound `Policy<T>` as the save path. [LinqR pushes down one failure predicate](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/QUERY.md?plain=1#L619) and explains matching rows in Rust. Restrict a blocking audit to `RuleSeverity::Must`, include warnings in a review, and bound retrieval on large tables. Default to redacting protected values from generated explanations.
- Exercise `kor-cutover` with `CloseAndDrain`. Stream through `Rows::pull` and measure peak memory as row counts grow. Verify canonical `Scalar` values with BLAKE3 digests across SQLite, PostgreSQL and MongoDB. Archive older partitions in Parquet and repeat the same tenant-scoped LinqR queries.
- Port `ParadigmShift`. Adopt a legacy SQL table, publish REST, OpenAPI, SSE and MCP, then move data to document and Parquet storage. Record any domain edits the move requires.

#### Case 26. Index advice

Feed the actual scoped capacity count and attention queue plans to LinqR's [index advisor](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/storage/linqr-store/src/sql/advisor.rs#L371). Report candidates and their originating plans in `kor explain`. Advice never applies DDL, including on managed tables.

On representative seeded data, capture the provider's `EXPLAIN` for the executed SQL with its real parameter bindings. Compare it with a fixture where the candidate was installed explicitly. Include a partial index the planner cannot use for the bound query. Distinguish suggested, present and chosen indexes. Fail the case if KoR claims use from generated DDL alone or changes the schema during advice.

---

### Milestone 3 · Choose model routes and recover interrupted work

An application should be able to choose where a prompt runs, retrieve the evidence behind an answer and find out whether an interrupted call can be retried safely.

- **`kor-ai` and connectors.** Bind `#[prompt("...")]` to its concrete `Policy<Output>` for validation and bounded repair. Default to local processing for protected inputs. Test an explicitly selected remote route and refusal when a required locality guarantee cannot be met. By default, omit prompt and reply text from `AiReceipt` telemetry. Exercise `AiElection` across local ONNX and Ollama, shared `OpenAiWire` providers, Anthropic and Gemini.
- Test `#[embed("{name}. {description}")]` against LinqR `Vector<N>` columns using SQLite vector functions, pgvector with HNSW and `linqr-qdrant`. For `#[searchable]`, compare SQLite FTS5 and PostgreSQL `tsvector` results. Record how ranking and reciprocal rank fusion affect the final order, including which providers can supply BM25 scores.
- **Durable playbooks.** Resume from the last durably recorded step. If a provider completed a call before a worker crashed and its result was never recorded, require provider idempotency or reconciliation before promising a single charge. Cron and interval scheduling belong to `kor-jobs`.
- Complete `GardenCoop` chapters 2 and 4 and the `PulseDesk` exercises for `SafetyGate`, `OpsInvestigator`, checking evidence and authorized MCP triage.

---

### Milestone 4 · Review a rule change before deployment

Use the same rule change to test what a reviewer can predict, which failures can be reproduced and where the available evidence ends.

- Run `kor-sim` on one thread with virtual clocks and seeded IDs. Inject worker crashes between inference and commit, revoke access during a refresh and use recorded command `Question` predicates with `linqr::Router` to reproduce contention.
- Compare two revisions with `kor diff main..HEAD`. Aim for a 15-line review showing example `Witness` rows for changed rules, affected HTTP, MCP, SSE and Outbox consumers, and scope checks. Flag opaque code. Exercise `kor-studio` at `GET /_kor` with local assets and `DevelopmentOnly` access.
- **`kor-analytics`.** Materialize saved LinqR questions against tenant-scoped, row-group-pruned `linqr-parquet` snapshots. Record freshness requirements, provenance and coverage gaps.

---

### Milestone 5 · Add identity, storage and optional integrations

Test a standalone application first. Then enable the integrations it needs and verify what happens when an optional service disappears.

- Exercise durable `Identity` and `Membership` records, OIDC and an embedded OAuth 2.1 server with PKCE and device authorization for MCP clients. Test local storage and S3 with SigV4, including safe `BlobRef` cleanup after commit. Keep tenant scope in cache keys across local, SQLite and Redis caches. Check optional worker notifications over Redis, NATS and AMQP.
- **`kor-koi` and WASM.** An optional `koi-wire` contributor registers post-quantum HTTPS routes, maps verified Koi `ML-DSA-65` member identities into `CallerAuthority`, advertises MCP tools and discovers enrolled S² LAN GPU nodes. Discovery leaves the application’s model routing choices intact. Certify pure `wasm32-unknown-unknown` domain builds against the same single-row policies as native builds.

---

### Milestone 6 · Measure the cost of change and assess 1.0 readiness

Publish the methods and results, including regressions and limits. A smaller diff counts only if both applications still meet the same business requirements.

- Compare ten successive product changes in idiomatic `axum` with `sqlx` and in KoR (`V0` to `V10`). Start with a queue and introduce tenancy, branch scope, soft deletion, MCP, SSE and an AI draft reaction. Change a rule over 2,000 rows and archive older partitions in Parquet. Record these measures for both implementations.
  1. Coding-agent tokens for input context, generated changes and compiler repairs.
  2. Tokens spent on MCP tool definitions and query responses at runtime.
  3. Incremental `cargo check` time, binary size and resident memory.
  4. First-pass results on six fault tests covering contention, write skew, revocation, crashes and deployment storms.
- Before a 1.0 release, review security and publishing provenance for each crate. Check whether a roughly 1,500-token `llms.txt` and agent skills (`$kor`, `$kor-explain`, `$kor-diff`) suffice. Run workspace `cargo clippy -- -D warnings`, `RUSTDOCFLAGS=-Dwarnings cargo doc` and `cargo audit`. Exercise the 34 LinqR conformance mutations and the KoR suite against live PostgreSQL, MongoDB, Qdrant and SQLite.
