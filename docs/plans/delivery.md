# KoR workspace and delivery plan

*29 December 2026 · [Revision 8 decisions](../architecture/decisions.md#6-revision-8-decision-ledger) · [Findings](../study/2026-12-29-preliminary/kor-revision-8-findings.md) · [Capability study](../study/2026-12-29-preliminary/kor-capability-study.md) · [M0 acceptance cases](#m0-acceptance-cases)*

Begin with the [foundation epic](foundation.md) and its [four capability waves](foundation.md#capability-waves). [F0](f0-root-scope.md) establishes `App` as the host of one root scope. Use the same module definition in two hosts before adding configuration or runtime work. Through F12, exercise the [capability graph](../architecture/capability-graph.md) and cross-contributor connectors with KoR's own resources and observations.

[PoC 0](prototype.md) then challenges those choices with real operations from later milestones. The first two milestones exercise [four capabilities together](../architecture/capability-graph.md#four-stars-one-entity-operation). Keep the same Entity as an outside contributor adds branch scope, Data chooses a store for each operation and the pipeline applies an independent archive rule. Then give the application the [EntityController experience](#the-entitycontroller-test). A supervisor and a worker still compete for the last assignment slot. Check what commits, what the losing writer gets back and what a subscriber sees.

## Working goal

Deliver KoR as a general-purpose Rust meta-framework. Build on [P8](prototype.md#p8-architectural-review) and the [review through M0.3c](#review-before-m04). Follow the [capability graph](../architecture/capability-graph.md) through M0 to M6 in dependency order. Keep the smallest set of parts that gives independent authors useful choices. Apply the [nine founding laws](../../VISION.md#nine-founding-laws) to applications, contributors, families and adapters alike.

Keep the [four stars](../architecture/capability-graph.md#four-stars-one-entity-operation) in view. Follow one Entity as an outside contributor supplies scope, Data selects its adapter and applies the pipeline, and the application decides what EntityController may serve. Other kinds of applications must be able to leave those capabilities out.

Begin with the sentence the author wants to write. Try ordinary Rust, LinqR and existing contributors first. Include setup, defaults, explicit choices and recovery in the comparison. Exercise the public path from an independent crate with real providers. Remove the example, repeat the checks and deliberately break the handoff. Use no mocks or shortcuts as evidence. Revisit earlier decisions when a smaller design survives. Keep the graph and epics aligned with what actually ran.

Advance through verified local checkpoints. Surface consequential architectural decisions for discussion. Leave publication to an explicit decision by the maintainer. Preserve developer sovereignty at every layer.

## Recurring architectural review

Close every major milestone with three questions. Record the answers alongside its results, starting with [the PoC 0 review](prototype.md#p8-architectural-review).

1. **What can an independent author express today that they couldn't express before?** Show the first useful call and a second author using it through the same public surface. Include imports and startup.
2. **What machinery can we now eliminate?** Remove it in a disposable build. If a real failure returns, name the smallest owner that can address it. Keep the simpler working version when nothing breaks.
3. **What infrastructure knowledge is still leaking into application code?** Distinguish a deliberate choice from facts an author has to repeat. Trace each repeated fact back to the component that already knows it. Under [law nine](../architecture/open-decisions.md), vary that decision from an outside crate. Show what a second consumer inherits, what disappears on removal and which existing obligations remain.

Include commands, results and gaps. Name the decision that changes the next dependency, or explain why the current order still holds. Put a remaining question with its owner in the epic. A review can close without a new abstraction.

## 1. Engineering invariants and repository boundaries

1. **Keep query semantics in LinqR.** Use its questions, expressions and policies. Reuse compiler functions where they fit. KoR owns the [database adapters](../architecture/capability-families.md#the-linqr-boundary), including connections, transactions and physical execution. Bind each guarantee once so execution and `kor explain` agree.
2. **Keep the domain portable.** Enforce `unsafe_code = "forbid"` in every KoR crate. The default build directly depends only on `linqr` with its default features disabled. The [F2 configuration reader](foundation.md#f2--resolve-configuration) opts into `toml_edit` through the `toml` feature. The [F7.1 macros](../../core/kor-macros/Cargo.toml) are optional. [F8](foundation.md#f8-verification) enables `linqr/router`, `linqr/policy` for shared rule methods, and `linqr-stream` for `watch`. [M0.2](#m02-expression-evidence) also enables `linqr/policy` for model declarations and Data without pulling in streaming. Check the pure build on `wasm32-unknown-unknown`. Keep runtimes and database libraries outside it. Any `linqr-store` compilation belongs behind the family boundary.
3. **Prove enforcement.** Include a remedy in each public trait's `#[diagnostic::on_unimplemented]`. Lints can recommend `kor::spawn` and frame-owned time and IDs. Enforcement must survive a skipped lint. For every new operator, scope rule or adapter, disable its essential check in a test and show that the relevant case fails.
4. **Respect [developer sovereignty](../../VISION.md#developer-sovereignty-in-practice).** Conventions fill the gaps left by developer intent. They never supersede it. Test each default alongside an explicit application choice. Caller input cannot grant access. Honor the scope, invariants and guarantees the developer chose. See the [sixth-law audit of all 18 decisions](../architecture/developer-sovereignty.md).
5. **[Activate on demand](../../VISION.md#demand-driven-activation-in-practice).** Measure source work with zero, one and two consumers, then after each one leaves. Keep explicit startup and durable commitments in the test even when no live observer remains.
6. **[Make intent executable](../../VISION.md#make-intent-executable-in-practice).** Write the caller's first attempt before choosing a mechanism. Ask a second reader to predict the effects of the actual code. Resolve differences in the contributor that owns the decision. Include the work to start the app, change a default and recover from a failure.
7. **[Open decisions, inherited composition](../architecture/open-decisions.md).** Establish the ordinary path first. Show how a contributor can vary one decision through its owner and how a second consumer inherits the result. Keep the empty case free of unused work.

## 2. Cargo workspace topology

The [workspace](../../Cargo.toml) contains the [`kor` library](../../core/kor/Cargo.toml), [`kor-macros`](../../core/kor-macros/Cargo.toml), [`kor-media`](../../pillars/kor-media/README.md), [`kor-data`](../../pillars/kor-data/README.md), [Storage](../../pillars/kor-storage/README.md) and [AI](../../pillars/kor-ai/README.md), along with their current families and adapters. The [relational family](../../families/kor-data-relational/README.md) depends on Data and the LinqR SQL compiler. [SQLite](../../adapters/kor-data-sqlite/README.md) and [PostgreSQL](../../adapters/kor-data-postgres/README.md) each supply one driver. The [separate PoC 0 workspace](../../poc/0/Cargo.toml) can remove either one. The [`entity` feature](../../core/kor/README.md#give-a-model-an-identity) compiles independently of discovery. Media needs no host. The optional `discovery` feature compiles manifest choices on the build host. The `report` feature provides startup rendering independently. `launcher` combines both with an executor for applications that want KoR to drive their entry point. [Embedded hosts](../../core/kor/README.md#use-your-own-runtime) can drive the same application lifetime with no optional features. An author can depend on `kor` from the first day. Keep that import stable as the internals change. Give a responsibility a Rust module first. Split it into a crate when another consumer needs it independently, a compiler boundary requires it or keeping it together would force an unrelated dependency on an author.

The root sets the Rust edition, compiler floor, licensing, publication defaults and safety lint. Each package declares its own version and the dependencies it actually uses. Share versions in `[workspace.dependencies]` as packages begin to share dependencies. Keep feature choices with the consuming package. Check the portable package by itself so a larger workspace build cannot hide an accidental feature dependency.

The [functional milestones](foundation.md#functional-milestones) determine when to revisit these boundaries. [F0.8](f0-root-scope.md#first-structural-question) introduced LinqR for queries over installation descriptions. Update the [dependency check](../../.github/workflows/rust.yml) alongside any new dependency and explain which capabilities disappear if it is removed. A Cargo feature can make a capability available to the binary. Each app still chooses which modules participate and when they run. The [F7.1 launcher](foundation.md#f71--start-an-application-and-list-its-modules) treats active direct dependency names as an opt-in way to express that choice. Keep manifest handling outside the portable build. An embedded application can choose a different set from the same binary.

### Possible later boundaries

The arrows describe possible build dependencies across the roadmap. The [capability graph](../architecture/capability-graph.md) describes what a particular application selects and runs.
The shared operations shown under Web and MCP can begin as public Data APIs. Neither entry point requires the other. Each adapter depends on its family and the provider library it needs. The family depends on its parent capability. No parent lists all possible children. These package names are working examples. A family can begin as a module when it has no separate dependency or reuse boundary.

```mermaid
flowchart TD
    App["Application"] --> Facade["kor facade"]
    Facade --> Core["kor-core"]
    Facade -.->|optional expansion| Macros["kor-macros"]
    Core --> LinqR["linqr"]
    App -.->|data| Data["kor-data"]
    Data --> Core
    App -.->|sqlite| Sqlite["kor-data-sqlite"]
    Sqlite --> Rel["kor-data-relational"]
    Sqlite --> SQLiteClient["SQLite library"]
    App -.->|postgres| Pg["kor-data-postgres"] --> Rel
    Rel --> Data
    Rel -.->|compiler only| Compiler["linqr-store"]
    Mongo["kor-data-mongodb"] --> Document["kor-data-document"]
    Document --> Data
    Mongo --> MongoClient["MongoDB client"]
    PgVec["kor-data-pgvector"] --> Vector["kor-data-vector"]
    Vector --> Data
    Pg --> PgClient["PostgreSQL client"]
    PgVec --> PgClient
    Store["Filesystem adapter"] --> Objects["Object storage"]
    Objects --> Storage["Storage"]
    Storage --> Core
    AI["Inference adapter"] --> Protocol["Compatible protocol family"] --> AIParent["AI"]
    Contribs["Scope contributors such as Branches"] --> Core
    Archive["Archive contributor"] --> Data
    App -.-> Web["Web"]
    App -.-> MCP["MCP"]
    Web --> Operations["Published entity operations"]
    MCP --> Operations
    Operations --> Data
    AIParent --> Core
```

| Tier | Crates | Role |
|---|---|---|
| `core/` | `kor-core`, `kor-macros`, `kor` | Module declarations, composition, origins, demand and execution ownership, LinqR bindings and the feature-gated facade. Keep the pure plan usable without an executor. |
| `pillars/` | `kor-data`, `kor-jobs`, `kor-stream`, `kor-web`, `kor-mcp`, `kor-ai`, `kor-cutover`, `kor-analytics` | Enforce domain invariants, reconcile committed changes, deliver live answers through `DeliveryHost`, serve web and MCP requests, and coordinate AI workflows. |
| `families/` and `adapters/` | `kor-data-relational`, `kor-data-document`, `kor-data-vector` and their adapters | Families supply shared mappings, executable defaults and tests. Adapters supply the provider operations and optional native implementations. The same division applies to AI, Storage and other capabilities. |
| `contributors/` | `kor-tenancy`, `kor-soft-delete`, `kor-classification`, `kor-auth`, `kor-identity`, `kor-storage`, `kor-cache`, `kor-koi` | Supply scope, lifecycle, encryption, OIDC and OAuth 2.1, `BlobRef` cleanup, tagged caching and optional Koi and S² integration. |
| `testing/` and `cli/` | `kor-conformance`, `kor-sim`, `kor-cli` | Run common contract cases, inherited family cases and provider-specific checks. Compare default and native behavior, reproduce failures and show which path was selected. |
| `samples/` | `first_use`, `garden_coop` (chapters 1 to 4), `paradigm_shift`, `pulse_desk` | Carry an application through successive requirements and run earlier examples again to catch regressions. |

---

## 3. Query compilation and database execution

The initial assessment used LinqR 0.4.0. PoC 0 through M0.3c used [0.4.1](https://github.com/sylin-org/LinqR/blob/c5340a48be85303570ecc5c64bfce6265b8c4d35/Cargo.toml#L31). Test [query lowering](https://github.com/sylin-org/LinqR/blob/c5340a48be85303570ecc5c64bfce6265b8c4d35/storage/linqr-store/src/plan/lower.rs#L397) and [relational compilation](https://github.com/sylin-org/LinqR/blob/c5340a48be85303570ecc5c64bfce6265b8c4d35/storage/linqr-store/src/sql/chunks/query.rs#L276) directly. Inspect the emitted plan, parameters and results against KoR's actual bindings. No LinqR database driver belongs in the dependency graph. The [lineage and bounded local completion work](https://github.com/sylin-org/LinqR/commit/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95) grants no implicit permission to evaluate a query locally.

**[M0.2 binds policies and delivers native queries](#m02-expression-evidence).** Resolve the model's own rules on the concrete type. Data combines them with the host's declarations. Never ask LinqR 0.4.1’s [blanket implementation](https://github.com/sylin-org/LinqR/blob/c5340a48be85303570ecc5c64bfce6265b8c4d35/core/linqr/src/policy.rs#L193-L199) whether a model declared a rule.

Keep LinqR's native rules, plans and questions. A [Rust 1.89 probe on `50987378`](../study/2026-12-29-preliminary/kor-revision-8-findings.md) exercised synthetic rows with two KoR [`Answer` implementations](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec.rs#L206) for `()` and `Reporting<M>`. Both use [`Dispatch`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec/futures.rs#L19) and mode-specific [`QuestionAsync`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec.rs#L157). Test these doc-hidden interfaces against each supported terminal and real storage. The [stock async adapter](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec/adapter.rs#L277) fixes the output row type. An open `AsyncFamily` blanket implementation overlaps the [`Ready` implementation](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec.rs#L242) and fails with `E0119`.

**[M0.3](#composition-in-m03) establishes writer compatibility on each eligible source.** Identify the active version of each enforced contract on the affected tables. Check cooperating writers against it in the write transaction or behind a deployment barrier that excludes incompatible sessions. A successful startup check can go stale.

At M0.4, the family submits one complete operation to the selected adapter. The SQLite adapter uses a native library and starts `BEGIN IMMEDIATE` before decision reads. The PostgreSQL adapter uses a transaction on one session with protection for all decision reads. Roll back on refusal or preview. Retire an unusable session if cleanup fails. Test cancellation before admission and after it, including a lost commit reply.

Inspect the actual catalog against the family's expected schema and fetch the complete entity and stamp in one statement on each engine. Test [remapping the question](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/question.rs#L85) through a generated projection onto the stored fields. Check that applicable scope restrictions, lifecycle rules and [the permit's row restriction](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/restricted.rs#L159) apply before ordering and limits. [`Permit::check`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/permit.rs#L318) only checks column access. Compare projected and complete reads against the same permitted keys. Establish what the existing mapping cannot express before proposing any upstream change. Matching column prefixes alone cannot prove correct hydration.

For capacity, count active assignments for the affected scoped parent inside the transaction. Audit excess counts with LinqR's existing [join and grouping](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/QUERY.md?plain=1#L526). An agent with zero matching tickets cannot exceed an unsigned capacity. A lower bound needs explicit coverage of absent groups.

**Before tracked keyset pagination.** [`SeekOp<Out>`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec.rs#L378) loses the distinction between whole rows and projections. Preserve that mode through the terminal and [saved-question composition](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec/terminals.rs#L194). Prove complete stamped rows, [cursor columns and lookahead](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/seek.rs#L597) together. Until then, keep tracked pagination unavailable. This does not delay `find`, `first` or `all`.

Start `kor-data-sqlite` and `kor-data-postgres` together. Their [shared suite](prototype.md#p1b--swap-sqlite-and-postgresql) tests observations against identical expectations. Separate engine checks cover SQLite contention and PostgreSQL serialization failures. PostgreSQL needs no vector extension. No binding inherits a transaction from a shared connection pool.

---

## 4. Delivery milestones

### What each author should be able to say

Start with the [P7 observations](prototype.md#p7-observations-from-the-working-tree). Follow [P7.1 through P7.3](prototype.md#p71-write-the-first-attempt) and [P8](prototype.md#p8--remove-the-examples-and-account-for-the-machinery) before treating a PoC convenience as a delivery contract. Reuse the same exercise for each milestone below. The requests are design and acceptance criteria. The implementation evidence stays with its milestone.

| Stage | Give the author this request | Check the prediction against the running system |
| --- | --- | --- |
| M0.1–M0.2 | “Assign this ticket. Show the queue only what staff may see.” | Keep a plain method callable. Apply the same rule on a value and in a query. Check the restricted result at the store. A local projection of an unauthorized whole record fails the test. |
| M0.3a–M0.3c | “Give each branch its own queue and recycle bin.” | Reuse the declaration for membership, routing and authorized reads. Keep both branches active in one host. |
| M0.3d | “Give my app a model with its own rules. Let just one host offer a recycle bin.” | Inspect the model’s dependencies, import the bin in one consumer and try to archive an unsaved edit. |
| M0.3e–M0.3f | “Save my Todo with the adapter I added. Let me give one customer a separate database.” | Check the ordinary collection, inherited partition naming and the schema used by verification. Remove tenancy from a fresh app. |
| M0.4 | “Use this staffing rule with our store. Save my edit.” | Install the requirement once. Exercise one store, then both branches in the same host. Distinguish detached creation, tracked editing and deliberate replacement. Recover the proposal on conflict. |
| M0.5–M0.7 | “Either complete the assignment or leave it alone. Tell me why.” | Race for the last slot. Explain the refusal under current authority. Compare a transient observer with work owed after a restart. The author chooses the promise without picking an isolation level. |
| M1 | “Let staff read this queue on the web. Let this tool submit a reply.” | Select the operation and audience independently. Check the default mask and the author's explicit output. Enabling one entry point must leave the other unpublished. |
| M2 | “Move this catalog and tell me which clients must change.” | Keep application calls stable. Show ownership transfer, the stale writer's refusal and a failed transfer. Index advice must require a separate decision to apply it. |
| M3 | “Prepare a draft locally. Find the original I can read.” | Make the request, destination and chosen evidence legible. Disconnect the permitted route, revoke a hit and interrupt a call. Preserve permissions and uncertainty about external effects. |
| M4 | “Who starts receiving reminders if I lower the threshold?” | Show changed examples, registered consumers, and unknowns for opaque code. Keep possible differences separate from observed ones. Reviewing a rule starts no jobs. |
| M5 | “Use this identity provider and keep these files in the branch library.” | Change one integration without teaching the domain its protocol. Reopen old content under the new default. Remove the optional integration and check which operation actually needs it. |
| M6 | “Change automatic renewal and leave manual renewal alone.” | Compare first guesses, repairs and the files required to find the right owner. Confirm the unchanged path as well as the new one. |

At each stage give an outside contributor the same request from the other side. What would they have to implement, and what can their caller now reuse? Record an application shortcut that merely shifts setup to every contributor as a cost.

### When a chain can replace several statements

Use the [P7.1 results](prototype.md#p71-results) whenever a delivery example composes work. Keep a named intermediate when it owns a proposed edit, a committed identity or a result the caller will reuse. Keep the [explicit call](../study/2026-12-31-intent/async-pipelines.md#use-todays-types-as-the-control) alongside a proposed shortcut until the same resource use, visible results and recovery have been demonstrated.

- **M0 · Tracked edits.** Try `Ticket::require(id).assign(&agent).save().await?` against an ordinary local edit. Include a failed save and inspect the edited observation. [Tracked saves](../../pillars/kor-data/src/record.rs#L637-L647) borrow it today. Keep the named edit if the shortcut loses the proposal or means a different write. Run the same race under the same transaction owner.
- **M1 and M2 · Reads and transfer.** Preserve the source's ability to apply permits, filtering, ordering, projection and limits before fetching records. Never replace native or streamed transfers with whole-object materialization just to use a common verb.
- **M3 · Generation and search.** Let a caller use a supplied image without model access. For generated content, expose who selects the model, approves disclosure, names a result and chooses indexed fields. Interrupt between independent effects. A Rust future cannot supply a durable receipt or determine whether a lost response is safe to retry.
- **M4 through M6 · Evidence.** Explain declared and observed work separately. Remove optional contributors, repeat the direct path and measure the cost of a second author implementing the same vocabulary. Include diagnostic quality, imports, allocation and extra I/O in the comparison.

### Milestone 0 · Save a ticket and protect the last slot (`M0.1` to `M0.7`)

[PoC 0 evidence](prototype.md#p1-related-write-evidence) now covers direct saves competing for the last slot, an assignment racing a capacity reduction and an audit before adoption. The current `Agent::limit` declaration supplies the queryable rule. [M0.4a](#m04a-evidence) adds the parent deletion race. [Archive](../../poc/0/partitions/tests/archive_capacity.rs) exercises capacity on restore. Commands and final-state checks across several changes remain open.

Start from the [P8 review](prototype.md#p8-architectural-review) and [author costs](../study/p8-author-cost.md). Run the same Todo application on file-backed SQLite and PostgreSQL. Save it, restart the process, edit the loaded Todo and save again. A stale copy must fail. This application needs no jobs, subscriptions, AI provider, web server or CLI.

Then add the support domain. Start with the assignment rules and Data alone. Run the same invalid assignment directly and through a command. Repeat after enabling scope contributors, reactions and watches with their required providers. Run `prepare_reply` against a real approved local model when testing the AI example. Record unrun cases as open. Repeat the refusal with the CLI removed. The [Revision 8 decisions](../architecture/decisions.md#6-revision-8-decision-ledger) govern the [cases below](#m0-acceptance-cases). The [findings](../study/2026-12-29-preliminary/kor-revision-8-findings.md) record alternatives and counterexamples.

| Sub-stage | Scope & exit proof |
|---|---|
| **[M0.1 · Domain](#m01-domain-evidence)** | Generate the conventional identity before persistence. Exercise explicit business keys, `#[protected]` hints, ordinary business methods and per-instance `Tracked<T>` provenance. Keep the pure build independent of storage. |
| **[M0.2 · Expression](#m02-expression-evidence)** | Keep inherent LinqR rules on values and proxies. Use `ticket.needs_attention()` and `Ticket::query(\|t\| t.needs_attention()).all().await?` across crates. Bind the concrete single-row policy. Compile a `#[view(Ticket)]` with an optional nested path and refuse unapproved disclosure. |
| **[M0.3a · Scope contributor](#m03a-scope-evidence)** | An outside crate can require a branch. Data and a storage consumer honor it independently. |
| **[M0.3b · Entity routing](#m03b-routing-evidence)** | Given those requirements and the chosen stores, bind the right adapter for each concurrent operation in one host. Preserve the identity of the actual source on a tracked edit. |
| **[M0.3c · Data pipeline](#m03c-pipeline-evidence)** | Combine the bound source, scope, domain rules and an independent Archive contribution. Carry the read and write cases through M0.4–M0.7. |
| **[M0.3d · Subtraction](#m03d-evidence)** | Remove duplicate rule machinery and move archive vocabulary to its contributor. Reproduce today's gaps from an independent crate. |
| **[M0.3e · Placement](#review-before-m04)** | Exercise conventional discovery, deterministic defaults, named resources, built-in partitioning and optional tenancy through public contributions. |
| **[M0.3f · Consistency](#review-before-m04)** | Apply the assembled mapping to administration, auxiliary writes, audits and handoff. |
| **M0.4 · Persistence** | Exercise both KoR relational adapters through one mapping and save contract. Read complete values and revisions in one snapshot. Expose committed observations only and recover proposals on refusal. Reject indivisible work across different transaction owners, even on the same engine. |
| **[M0.4a · Record lifetime](#m04a-evidence)** | Honor retention on delete. Keep an earlier observation stale even if the key returns after restart or transfer. Preserve the removal’s own pending work. |
| **[M0.4b · Conflict disclosure](#m04b-evidence)** | Preserve the proposal and the original address. Compare only what the caller may read now. |
| **M0.4c · Related changes** | Check final membership across related writes on one transaction owner. Include two roles and a shared parent. |
| **M0.4d · Outcomes** | Distinguish cancellation, rollback and a lost reply. Define what commands need to recover an outcome. |
| **M0.5 · Guarantees** | Execute each attempt in one transaction on the selected adapter. Protect affected parents and decision reads. Check final state in business scope, read stability and active-owner entry. Pin time and IDs for replay. |
| **M0.6 · Consequences** | Commit required outbox rows with the write, even without listeners. After commit use the foundation's watches to route relevant changes, reauthorize and apply `selection.change`. Run reaction work outside the lock and recheck eligibility and revision before saving the result. |
| **M0.7 · Explanation** | `kor explain` reads actual bindings and refusals. `kor verify` reports undecidable single-row cases as unknown. `kor diff` distinguishes possible changes from observed changes. Removing the CLI leaves enforcement intact. |

#### M0.1 domain evidence

**What can another author express?** The [support model](../../poc/0/domain/src/support.rs) needs one import, `use kor::prelude::*;`. An [outside caller](../../poc/0/domain/tests/support.rs) can write `ticket.assign(&sam)` before either record is saved. The ordinary method sets the owner and stage. A LinqR collection can filter on that stage. The domain has two [direct dependencies](../../poc/0/domain/Cargo.toml) and needs no application startup.

A second author can ask `Ticket::is_protected(&["description"])` without constructing a ticket. [Nested tests](../../poc/0/domain/tests/embedded.rs) cover an absent parent, a type alias, a renamed column and a field outside the query. [Document tests](../../poc/0/document/tests/embedded.rs) check the parent hint against its declared children and retain the refusal for an incomplete mapping. The marker supplies no authorization.

**What could we remove?** The [Todo](../../poc/0/relational/tests/process.rs) and [capacity](../../poc/0/relational/tests/capacity_process.rs) process tests used to unpack a generated identity and construct its wrapper again. Now `let id: Id<Todo> = text.parse()?;` recovers it. A creator, two competing editors and a final reader each start a separate host against one database. The losing editor retains its proposal. A [composite key](../../poc/0/relational/tests/batch.rs) can be corrected after refusal on the same observation. An independent copy still sees its old revision.

[An application with a supplied string key](../../poc/0/relational/tests/protected.rs) opens the same table with and without the hint on SQLite and PostgreSQL. There is no migration. The app filters on the original address, saves its own mask and restores the original verbatim. No wrapper, extra policy or adapter hook participates. The [subtraction run](../../scripts/check_prototype.py) checks the pure domain dependency tree and deliberately drops a nested hint and the second key comparison.

**What still reaches the author?** LinqR 0.4.1 emitted `::linqr` paths. The [M0.3d migration](#review-before-m04) uses the upstream path option to remove the second dependency. A managed application still imports `Record`, binds a table and opens a scope. At this checkpoint the relational family could not yet store Ticket’s stage. [M0.2](#m02-expression-evidence) added symbol mapping to the shared relational family and tested the whole ticket. Assigning in memory makes no claim about live references or capacity at commit.

The domain and the four SQL cases below passed on Rust 1.89.0 and 1.100.1. The MongoDB embedded cases passed on 1.100.1. The reduced build checked ten dependency trees, passed 18 test commands and caught all 14 deliberate faults. We reran the affected suites after improving diagnostics and enum derive handling.

Reproduce the checks from the repository root. The [domain checks](../../poc/0/domain/README.md#run-the-checks) also run with Rust 1.89 and compile for WebAssembly.

```sh
cargo test --manifest-path poc/0/Cargo.toml --frozen -p p1-domain
python -B scripts/check_postgres.py cargo test --manifest-path poc/0/Cargo.toml --frozen -p p1-relational --all-features --test process --test capacity_process --test batch --test protected
python -B scripts/check_mongodb.py cargo test --manifest-path poc/0/Cargo.toml --frozen -p p1-document --test embedded
python -B scripts/check_prototype.py --mutate --postgres --mongodb
```

#### M0.2 expression evidence

**What can another author express?** “Show the tickets that need attention. An assigned ticket needs an owner.” The [domain author](../../poc/0/domain/src/support.rs) imports `kor::prelude::*` and writes two predicates. Only `assigned_has_owner` carries `#[must]`. A caller can ask `ticket.needs_attention()` on a value. A [queue author](../../poc/0/relational/tests/tickets.rs) declares `#[view(Ticket)]` in another crate and runs the same question inside the application scope.

```rust
let queue = Ticket::query(|t| t.needs_attention())
    .select(AttentionItem::project)
    .all().await?;
```

Omit `select` to get tracked tickets. The [SQL host](../../poc/0/relational/tests/tickets.rs) imports `kor_data::{Manage, Record}`, calls `table.ensure().await?` and builds with `App::builder().store(table).build()?`. SQLite and PostgreSQL both refused an ownerless assignment on create and edit, kept the proposal for correction and checked the rule again after reopening. The [relational family](../../poc/0/relational/tests/symbols.rs) maps enum labels and checks their declared order. Neither driver changed.

A [document reader](../../poc/0/document/tests/embedded.rs) selects `draft.summary` into an optional field. MongoDB returned only the selected title and summary in its first batch. An absent draft yielded `None`. The reader's explicit permit refused the whole record and a renamed protected field. Field hints alone impose no restriction. A [misspelled source or wrong output type](../../poc/0/domain/README.md#choose-the-fields-in-a-view) fails at compile time.

**What can we remove?** On LinqR 0.4.1, `Ticket::policy()` saw the rule while `T::policy()` through `PolicyExt` returned an empty policy in generic code. [KoR resolves the declaration on the concrete model](../../core/kor/src/declared.rs). An entity without a rule needs no empty implementation. [Data](../../pillars/kor-data/src/lib.rs) starts with `T::model_policy()?` and folds in the installed declarations once per assembly. [Two hosts](../../poc/0/records/tests/model.rs) can add different checks. A duplicate code, repeated predicate or [failed capture](../../poc/0/domain/tests/invariants.rs) remains an error. Inside a running scope `rules::<T>()?` returns the combined policy.

**LinqR handoff.** LinqR owns predicate capture, rule metadata and fallible construction. KoR owns the optional declaration and Data owns composition. In a disposable build against LinqR `053d16e`, we removed KoR’s [temporary builder](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/core/kor-macros/src/rules.rs) and `Invariants` trait. Forwarding the annotated impl to `linqr::rules` and selecting `DeclaredPolicy::declared_policy()` passed the domain, generic host and SQLite ticket tests. A separate application with only `kor` in its manifest also passed on Rust 1.89 and stable using LinqR’s configurable macro paths. The trials caught private-method warnings and disabled methods referenced by generated code. Both fixes passed with warnings denied.

**What still reaches the author?** At M0.2 the workspace pinned published LinqR 0.4.1. Each domain crate still had to list `linqr`. [M0.3d](#m03d-evidence) removed that requirement with published 0.4.2 and kept the one-dependency consumer as a regression test. An author using raw `Queryable` now supplies `Entity` for managed registration. A host adding rules must pass the combined policy to `ensure_with`. The optional embedded read ran on MongoDB and the enum tests ran on SQL. Neither proves support for those shapes on the other family.

The reduced build checked ten dependency trees, passed 18 test commands and detected 19 deliberate faults. The added faults hid a capture error, lost a model rule, omitted it from schema checks, accepted a corrupt symbol and let a protected source through a renamed field. Run from the repository root.

```sh
cargo test --manifest-path poc/0/Cargo.toml --frozen -p p1-domain -p p1-records
python -B scripts/check_postgres.py cargo test --manifest-path poc/0/Cargo.toml --frozen -p p1-relational --all-features --test tickets --test symbols
python -B scripts/check_mongodb.py cargo test --manifest-path poc/0/Cargo.toml --frozen -p p1-document --test embedded
python -B scripts/check_prototype.py --mutate --postgres --mongodb
```

**Next dependency.** The same model can already serve two separate hosts. [M0.3a](#composition-in-m03) asks how an outside contributor can require a branch for work inside one host. Establish that fact before deciding where to route a read or a save.

#### Composition in M0.3

**Acceptance plan.** [P7.3](prototype.md#p73-results) checked one fixed writer per model in two concurrent hosts. A deferred choice selects an operation. It leaves each host’s store in place. Here one running host must serve East and West, two branches of the same tenant. Give them the same ticket ID and different subjects. Keep the entity, the query and the edit unchanged. Start with [a single binding](../../pillars/kor-data/src/lib.rs) as the control. Use real stores provisioned by the host.

Use the same typed composition with `app.with(domain)` and the F7.1 convention. Bind policies and enforced relationships independently of publication. Install the staffing relationship once. Derive the required contracts for both writers. Reject missing or ambiguous fixed owners at build. Check decisions that depend on a call when the relevant facts are available.

##### M0.3a · Let another crate require a branch

Build Branches outside the entity and framework crates. It declares which subjects require a branch and supplies the current value from an established membership. Keep a shared catalog outside that requirement. Start on one store with both branches.

- Give East and West concurrent requests. Check lookup, counts and a write in each. A nested operation restores the enclosing branch on return or cancellation. A background task with no required branch must refuse before accessing either store. An application that never opted in still works.
- Let an independent storage consumer apply the same requirement to its own mapping of attachment names to immutable versions. Give both branches `report.pdf`. Verify the contents, then remove Storage and repeat the Data cases.
- Repeat with tenancy supplied through the same public contribution path. The [legacy tenant](../../pillars/kor-data/src/record.rs#L23-L38) cannot stand in for a missing required value. Leave Core unaware of both dimensions.

###### M0.3a scope evidence

**What can another author express?** “Keep each branch’s tickets and reports together. Let everyone use the country catalog.” The [outside contributor](../../poc/0/branches/README.md) depends only on KoR. It exports a key for the account and one for a confirmed membership. The [desk module](../../poc/0/desk/src/lib.rs) chooses which subjects use them. The [host](../../poc/0/partitions/README.md) installs `.with(branches::<Ticket>())`. No additional field, argument or filter appears on Ticket. The application authenticates the caller and obtains membership from the account's directory. A key identifies a scope. It cannot vouch for a caller.

[One database](../../poc/0/partitions/tests/branches.rs) holds East and West in the same table, under one account, with identical business IDs. Another account also has an East. Both SQL adapters apply the keys to reads, projections, native counts, batch lookup, inserts, replacements and edits. Missing membership or account stops the operation before a session opens. A nested switch, including cancellation, leaves the outer caller in East. An edit attempted in West keeps its proposal and can be retried in East. Reversing declaration order preserves the original mapping. Removing the requirement cannot open an existing scoped table.

The [staffing test](../../poc/0/partitions/tests/staffing.rs) uses Cargo discovery and explicit module installation against the same tables. A child needs its parent in the same branch. Two branches can each use the last slot. An explicitly [tenant-wide unique field](../../poc/0/partitions/tests/unique.rs) still covers both branches. The [attachment consumer](../../poc/0/library/README.md) has no Data dependency. Three copies of `report.pdf` resolve independently, including after publishing a replacement. The host keeps its name index in memory. The files remain readable by version after reopening the library.

**What machinery went away?** Calling `Scope::get` directly worked for one known type but left other authors guessing which facts were required. The first host accepted duplicate keys. Assembling those declarations separately in each consumer repeated the same registration and slot. [One F12 assembly](../../core/kor/src/scope_keys.rs) now supplies both. An independent [feed consumer](../../core/kor/tests/scope_keys.rs) needs neither pillar. A contributor can inspect the ordered names without reading any live facts. F7 supplies values only when an operation asks. The raw tenant coordinate remains independent, so its fallback cannot satisfy a required account.

The [count implementation](../../pillars/kor-data/src/query.rs) uses LinqR’s native reduction on the same read path. [Observed SQL](../../poc/0/relational/tests/count.rs) returns one scalar even for zero matches. The LinqR implementor confirmed the 0.4.1 contract. `PhysicalTemplate::output_types()` describes row, group and aggregate outputs. `Count` and `Exists` deliberately leave that list empty. The [relational family](../../families/kor-data-relational/src/execute.rs) uses `TerminalDemand::Count` to decode a single value with a checked conversion to `u64`. Data checks the conversion to `usize`. This needs no new accessor. KoR’s proof covers `Count`. Both drivers inherit the scoped mapping and execution path from their family. Removing Storage and the name index leaves the Data tests intact.

**What still reaches the author?** A host retains the shared table to run `ensure_managed` after assembly. For a related pair it keeps both handles and calls `parent.ensure_related(&children)`. This is a candidate for simplification once M0.3b establishes which bindings own provisioning. Store authors receive the full [partition](../../pillars/kor-data/src/provider.rs). Document storage, [vector spaces](../../families/kor-data-vector/README.md), SQL outbox records and SQL content placement refuse extra keys until their private mappings can carry them. A standalone vector consumer registers its subject with `use_scope_keys::<T>()`. A host that manages T through Data already participates. [A refused copy](../../poc/0/placement/tests/placement.rs) must leave its source unopened. The original SQL administration methods, including audit and handoff, still expect the original layout.

The [reduced workspace](../../scripts/check_prototype.py) checked 13 dependency trees, passed 23 test commands and detected 25 deliberate faults. A second reduced copy caught two more after the uniqueness and copy checks changed. One dropped a tenant-wide constraint on the business key. The other opened the source before refusing a scoped copy. We repeated the affected tests against both SQL engines. The branch tests also passed on Rust 1.89 and stable with Storage removed.

[Reproduce the host and removal tests](../../poc/0/partitions/README.md#change-the-composition) from the repository root.

```sh
cargo test --frozen -p kor --no-default-features --test scope_keys
python -B scripts/check_postgres.py --vector cargo test --manifest-path poc/0/Cargo.toml --frozen -p p6-colors --features vector
python -B scripts/check_postgres.py cargo test --manifest-path poc/0/Cargo.toml --frozen -p p1-partitions -p p1-relational -p p2-placement --all-features --test branches --test unique --test staffing --test count --test files --test placement
python -B scripts/check_prototype.py --mutate --postgres --mongodb
```

**Next dependency.** A partition identifies which rows belong together inside a store. [M0.3b](#composition-in-m03) needs the identity of the actual store as well. Use a key and revision that coincide across two destinations. A tracked edit must remain with the original observation when the host changes its choice.

##### M0.3b · Choose the source for this operation

**First failing case.** In a disposable outside host we put two real SQLite tables behind one `.store(switch)`. The switch forwarded `Read<Ticket>` and `Write<Ticket>` according to a request fact. We kept the account and East membership fixed and seeded the same ID at the same revision in files A and B. We loaded A, changed its subject to `"from A"` and saved with B selected. Reading B returned `"from A"` where we expected `"only B"`. [The receipt](../../pillars/kor-data/src/record.rs) checks the partition and the registered source. Both remained identical. A provider that secretly changes its destination breaks that assumption. The framework must resolve the concrete binding before dispatch so a tracked edit can recognize its source.

Keep the branch declaration. Give East and West separate SQLite files, then give West PostgreSQL. Run both requests through one host without restarting. Verify the persisted contents independently. Repeat with a single default and no branch routing. Keep [field placement](prototype.md#p5-destination-evidence) independent.

The [P8 search counterexample](prototype.md#p8-architectural-review) returned the expected key with a distance computed from another tenant’s data. For each branch, check a value that depends on the source, such as a projected subject or a count over different sets of rows. Deliberately route only the projection to the other branch. The test must catch the error even if a later lookup uses the correct store.

- Start with [P7.2](prototype.md#p72-results), where a gallery can change the destination of a copy while the entity stays in the same catalog. Exercise a host default, a model choice, a branch placement and an explicit application choice within the allowed scope. Give the model a different default from the host. Apply a required branch placement to that model. Verify that a permitted explicit choice wins over a preference and cannot bypass required isolation. Record which choice won and why. An unknown, unauthorized or incompatible explicit destination fails without falling back. Check the actual adapter's capabilities before effects.
- Load in East and try to save in West. Separately, change East's destination after loading. Use identical keys and matching revision values on two fresh stores to expose a check that compares only the key, revision or outer router. Preserve the edit on refusal. Both originals survive.
- Bind an indivisible command to one actual transaction owner. Reject a split even when both stores use the same adapter. With M0.6, change the route during a subscription. It must never compare answers from different stores as changes to the same queue.

###### M0.3b routing evidence

**What can another author express?** “Keep East here. Send West to its PostgreSQL database. Let this import choose a different catalog when the branch permits it.” The [host](../../poc/0/partitions/README.md#choose-the-database) names the tables. [Data](../../pillars/kor-data/src/route.rs) decides between the host default, a model preference, the application's placement and a scoped choice. A required placement cannot be displaced. [Static errors](../../poc/0/partitions/tests/choices.rs) surface at build. An explicit unknown store, a denied choice and an attempted write to a read-only binding all failed with zero new sessions. A set promising a writer through `writes` must have a writer on every binding.

[The outside application](../../poc/0/partitions/tests/routes.rs) populated both branches on every store with the same ticket ID and revision. It distinguished them by projected subject and count. Concurrent reads first used two SQLite files. Pending reads for West saw PostgreSQL when the host changed its choice before polling. East kept its file. Separate fixed hosts checked the persisted values. A cross-branch edit and a change of store within one branch both left the proposal available. Retrying on the original binding succeeded. `app.explain()` located both contributor declarations without evaluating the callback. `Ticket::route()?` explains a prospective choice. A [tracked record](../../pillars/kor-data/src/record.rs) reports its actual last successful route. Neither report includes partition values.

**What machinery went away?** One application callback consumes the same partition that the provider receives. Selection happens before dispatch. The [existing receipt check](../../pillars/kor-data/src/record.rs) compares the concrete source and full partition. A new reason for choosing the same source is harmless. A switch hidden inside a provider remains unobservable, so each registration must represent a stable source. Data needs no database dialect, routing service or second query language. Neither driver nor Core changed. Without a choice, `.store(table)` still suffices.

`save_together([&mut agent, &mut ticket]).await?` requests one commit. [Data](../../pillars/kor-data/src/record/together.rs) checks each tracked edit through the ordinary save path and stages it without I/O. The [family](../../families/kor-data-relational/src/write.rs) checks the actual connection factory of every edit. A different file on the same adapter failed before opening a session, even when the two stores had identical public names. [Observed on both engines](../../poc/0/partitions/tests/together.rs), a stale second edit rolled back the first update, both proposals survived, and only a successful retry advanced the receipts.

**What still reaches the author?** The host holds shared table handles for explicit provisioning. A placement callback sees the scope key names and supplies the application's decision. Its body is opaque. Selecting a source neither migrates data nor authorizes membership. The transaction proof covers plain tracked edits. A grouped write refuses content, reactions or count limits until the family supports their final-state checks and publication together. A declared command with decision reads, retry and replay remains M0.4–M0.5 work.

A [paused subscription](../../poc/0/live/tests/queue.rs) changed store during a refresh. It stopped without delivering departures from the old queue. The new subscription started in the empty store. A [tenant-only index](../../poc/0/colors/tests/gallery/vector.rs) refuses named stores. A [record store name](../../poc/0/placement/tests/placement.rs) cannot become a field destination with the same spelling. These limits keep separate choices independent.

The reduced workspace checked 14 dependency trees, ran 24 positive test commands and detected all 31 deliberate faults. Four new faults discarded the observed source, redirected only projections, treated the same dialect as one transaction owner and allowed an explicit choice to contradict a required placement. The mixed-engine routing and transaction cases passed on Rust 1.89 and stable. The SQLite-only and PostgreSQL-only builds each ran without the attachment library.

Run from the repository root.

```sh
cargo test --manifest-path poc/0/Cargo.toml --frozen -p p1-partitions --no-default-features --features sqlite
python -B scripts/check_postgres.py cargo test --manifest-path poc/0/Cargo.toml --frozen -p p1-partitions --all-features
python -B scripts/check_postgres.py cargo test --manifest-path poc/0/Cargo.toml --frozen -p p6-live --all-features
python -B scripts/check_postgres.py --vector cargo test --manifest-path poc/0/Cargo.toml --frozen -p p6-colors --features vector
python -B scripts/check_prototype.py --mutate --postgres --mongodb
```

**Next dependency.** M0.3c starts with an outside Archive contributor. Keep the source and partition fixed while asking which rows count, which a caller can see and which still consume a business resource. Opening one branch's recycle bin must never broaden the branch or the grant.

##### M0.3c · Compose the Data pipeline

Add Archive from a third-party crate with no knowledge of Branches. Test both installation orders. Data owns how contributions combine at each operation. Try typed declarations and existing LinqR questions first. Justify any new connector with a failing outside consumer.

| Operation | Evidence to collect |
| --- | --- |
| Read | Combine required scope, live membership and row permissions before sorting, paging or counting. Include `LogicalPlan::needed_fields`, relationship keys and any lifecycle facts the store needs. Hide the first candidate behind each restriction in turn. Check lookup, projection and count against the same allowed keys. Including archived records relaxes only Archive. |
| Write | Stamp the applicable branch, reject a conflicting one and check the authoritative prior state. Compare direct save, explicit upsert, command, deletion and restore as M0.4–M0.5 land. Exercise an independent rule through each applicable path. Count every active assignment in business scope, including those hidden from the caller. |
| Observe | In M0.6, compare the committed queue with a fresh authorized query after archive and restore. A rollback sends nothing. Durable obligations survive zero listeners. Remove optional async helpers and repeat the direct operations. |

**Exit across M0.4–M0.7.** Extend [cases 5–8, 13, 19 and 23](#m0-acceptance-cases) with these variations. Include a deliberate break in branch filtering, binding identity and lifecycle composition. Show the contributor origin and effective route in the explanation without revealing private values. Repeat the plain Todo application on a fresh store with Branches and Archive absent. An existing store requiring those contracts still rejects an incompatible writer. Carry the same branches into [M1](#the-entitycontroller-test).

###### M0.3c pipeline evidence

**What can another author express?** “Move this ticket to our branch’s recycle bin. Give the desk a way to inspect the bin and the supervisor a way to restore it.” The [outside contributor](../../poc/0/archive/src/lib.rs) knows Data and KoR. It imports no domain, branch, driver or storage code. The [host](../../poc/0/partitions/README.md#open-the-branchs-recycle-bin) supplies both modules. The entity author adds nothing. The host decides who receives `InspectArchive` or `Restore`. A caller with one grant need not have the other. An explicit LinqR permit restricts reads. Authority to issue writes is a separate application decision.

The [external application](../../poc/0/partitions/tests/archive.rs) installs the contributors in both orders and locates their origins with `app.explain()`. A ticket in West, an archived ticket in East and a private ticket in East each sort ahead of the first visible ticket. SQLite and PostgreSQL agree on that page, the lookup, batch, projection and count. Including removed records relaxes only membership. A [narrow question](../../families/kor-data-relational/src/read.rs) asks LinqR for the title alone. The physical plan also demands the tenant, the field needed by the permit and, when applicable, membership. The source supplies the required branch. Complete reads get the revision and membership with the row.

**What machinery went away?** A branch changes the key. An archive changes membership under the same key. An extra scope key would allow a detached create to reuse the original identity. A flag on Ticket would force every model and caller to know about the bin. Instead [Data](../../pillars/kor-data/src/retention.rs) assembles a single optional declaration using F12. A [managed question](../../pillars/kor-data/src/provider/managed.rs) adds the requested membership to the existing mandatory conditions. Both drivers inherit the [conditional write](../../families/kor-data-relational/src/write.rs). An unsaved edit cannot hitch a ride on a transition. The original observation survives refusal. Both transitions advance the revision. A stale grouped save rolls back its other edit. A fresh Todo table without either module still works.

The [capacity cases](../../poc/0/partitions/tests/archive_capacity.rs) distinguish a hidden assignment from an archived one. A hidden assignment consumes the slot. Archiving releases it. Restoring requires both a live parent and a free slot. While reviewing the first design we found that checking only the changed table left the other writer’s contract unchanged. When only Agent gained an archive, a Ticket process could still count an archived owner as present. [Both contracts](../../families/kor-data-relational/src/limit.rs) now record the pair’s membership requirements. The separate Ticket host uses the existing locked contract read. It needs no Agent registration or extra schema query.

[Two watches](../../poc/0/live/tests/archive.rs) follow the visible queue and bin through archive and restore. Their samples agree with fresh authorized queries. The direct operations also run without watch support. Removing the live filter, the upsert guard, the child count filter or the peer requirement caused four distinct failures in [disposable copies](../../scripts/check_prototype.py).

**What still reaches the author?** The host keeps table handles for provisioning. A contributor imports the record extension and supplies a scope check. The application grants authority and recovers a refused proposal. Tables with content or durable work refuse retention. Document storage refuses a retained model. No migration, purge, general command retry, durable archive reaction or open-ended lifecycle extension follows from this proof.

**Verification.** The reduced workspace checked 15 dependency trees, ran 25 positive commands including MongoDB and detected 34 deliberate faults. That run began before the two-ended contract change. A fresh copy then caught all four archive faults, including the new separate-writer case, for 35 distinct faults across the two runs. The focused archive, capacity and watch tests ran on SQLite and PostgreSQL on stable and Rust 1.89. The root workspace passed with all features and with defaults off. The grouped stale edit and ordinary Todo also ran without watch support.

```sh
python -B scripts/check_postgres.py cargo test --frozen --manifest-path poc/0/Cargo.toml -p p1-partitions -p p6-live --all-features --test archive --test archive_capacity --test assembly
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p1-partitions --no-default-features --features sqlite
python -B scripts/check_prototype.py --mutate --postgres --mongodb
```

**Next dependency.** Recheck the full operation under the ninth law before expanding persistence.

#### Review before M0.4

The [ninth law](../architecture/open-decisions.md) changes the order of work. M0.3c proved that an outside author could change membership while a caller kept the same query. It also left Data assuming a tenant, application code assembling stores and administrative paths reconstructing only part of the binding. The review below led to [M0.3d](#m03d-evidence), [M0.3e](#provider-and-resource-evidence) and [M0.3f](#m03f-evidence). Those sections record the behavior that now carries into M0.4.

| Checkpoint | Keep | Reopen |
| --- | --- | --- |
| [F0–F7.1](foundation.md#open-decisions-across-the-foundation) | One root per host, local choices, demand, acquired resources and scope tied to work. | Separate a loaded provider from a mutable inventory of resources. Validate the [same nested use](f0-root-scope.md#what-a-nested-consumer-inherits) in two hosts. Keep tenant identity and placement out of Core. |
| [F8–F12.3](foundation.md#open-decisions-across-the-foundation) | Passive inspection, owned observations, typed inputs and assembly across crates. | Observe an inventory change without opening every resource. Explain the winning default and why an explicit choice failed. Use the same public input for built-in and outside contributors. |
| [P0–P8](prototype.md#recheck-the-prototype-under-the-ninth-law) | Compare direct Rust, reuse families, carry caller preferences, test recovery, remove the example. | Trace through a consumer of a consumer. Vary Storage without changing Marketing. Vary Data without moving an existing image. |
| [M0.1](#m01-domain-evidence) | Identity, complete field paths and optional presentation hints belong to the model. | Add partitioning, tenancy and history with no domain fields or extra derives. Keep projection, permission and persistence distinct. |
| [M0.2](#m02-expression-evidence) | One predicate works locally and in a query. Generic hosts add independent checks. | Remove the temporary policy implementation and direct LinqR dependency from ordinary model crates. Carry the same policy to administration. |
| [M0.3a](#m03a-scope-evidence) | Independent authors declare required facts once. Data and an attachment consumer can use them differently. | Retire [implicit tenant zero](../../pillars/kor-data/src/record.rs#L23-L38) and the compulsory [SQL](../../families/kor-data-relational/src/mapping.rs) and [MongoDB](../../adapters/kor-data-mongodb/src/catalog.rs) tenant fields. A required fact does not prescribe a column. |
| [M0.3b](#m03b-routing-evidence) | A tracked edit retains its actual source. A group needs a single transaction owner. | [Named bindings](../../pillars/kor-data/src/route.rs) are fixed at assembly. Separate provider election, resource allocation, per-use routing and proof of exclusive placement. |
| [M0.3c](#m03c-pipeline-evidence) | Visibility changes without weakening capacity checks. Writer contracts protect peer-only writers. | At M0.3c, Archive verbs appeared on every record and query. [M0.3d](#m03d-evidence) moved them into Archive. [Verification](../../families/kor-data-relational/src/mapping.rs#L412-L490) and [relationship audits](../../families/kor-data-relational/src/limit.rs) need the same assembled layout as the write. |

Use the [specialist review](../README.md#check-the-evidence) and its counterexamples as regression inputs. Keep the [25 cases](#m0-acceptance-cases) and their numbers. These checks vary the composition under the cases. They do not count as completed cases.

##### M0.3d · Remove accidental requirements

> I want to write model rules with KoR alone. A model that does not use Archive should never have to learn its vocabulary.

1. Isolate the dependency change. Upgrade the LinqR family and affected locks together from the current registry pin to published [0.4.2](https://github.com/sylin-org/LinqR/releases/tag/v0.4.2) with no path overrides. Use `<T as linqr::policy::DeclaredPolicy>::declared_policy()` for fallible retrieval. Remove the [temporary builder](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/core/kor-macros/src/rules.rs) and [private stand-in](../../core/kor/src/declared.rs) where upstream now suffices. Keep KoR's concrete optional binding for models without declarations and generic `Policy::and` composition for host contributions. Forward the re-export path through derives, `#[rules]` and nested `q!`.
2. Compile an external domain crate with only KoR. Cover private and configuration-gated predicates, an entity with no invariants, a generic host, duplicate codes and predicates, and capture errors. Repeat the [SQLite ticket behavior](../../poc/0/relational/tests/tickets.rs). Keep tracked keyset pagination independent of this removal.
3. Return `is_archived`, `archive`, `restore`, `archived_only` and `including_archived` to the Archive contributor. An outside crate without that dependency should fail to find those methods. Importing the extension grants no authority. Refuse unsaved local edits before opening a transaction. Report a different failure when the stored revision has advanced. Preserve the proposal and measure the cost on models that never install retention.
4. Reproduce the administrative mismatch before changing placement. Record the current refusal on a scoped store, a child-only archive with a parent-only writer, split lookups with `keys_per_query(1)` and the restricted whole-record watch. Preserve safe refusals until the positive cases below work. Do not relax schema verification to make a test pass.

###### M0.3d evidence

**What can an independent author write?** A [domain package](../../poc/0/domain/Cargo.toml) declares only `kor` with `entity` enabled. It can declare a model, write one predicate on the value and proxy, and project a named view. A [different host](../../poc/0/records/tests/model.rs) can add checks to a model with or without its own invariants. An author who needs a recycle bin imports `p1_archive::*`. Their call remains `ticket.archive().await?`. The model needs no awareness of the bin.

**What did we remove?** Published LinqR 0.4.2 handles predicate capture, diagnostics and rule construction. The [macro](../../core/kor-macros/src/lib.rs) forwards the library path through `kor::linqr`, including nested `q!`. The temporary builder and `Invariants` trait are gone. [Concrete dispatch](../../core/kor/src/declared.rs) still distinguishes no declaration from a failed declaration before a generic caller sees the model. [Private methods, conditional methods and a failing capture](../../poc/0/domain/tests/invariants.rs) exercise that distinction. Duplicate codes or predicates still fail host assembly. Media, Poster, Sound and Exhibit also lost direct LinqR dependencies. Five affected lockfiles resolve the published crates without overrides.

**Which decisions stay with the contributor?** [Archive](../../poc/0/archive/src/lib.rs) supplies the record and query operations. Data owns [retention](../../pillars/kor-data/src/retention.rs) and the original observation. It calls the contributor’s grant check at execution. In a disposable outside package with no Archive dependency, the compiler reports `E0599` for each of the five removed methods. Importing the methods without installing retention still refuses the operation. A grant to inspect the bin does not authorize a restore.

**What does this cost?** A retained observation keeps the original scalar values so an edit followed by an exact undo can still be archived. An ordinary observation keeps only its key scalars. The [baseline test](../../pillars/kor-data/src/record.rs) checks a 64 KiB non-key value and compares the size of the stored baseline with the old key and flag. Both occupied 32 bytes on Windows x86-64, excluding heap data. The check measures representation size only. The [single and grouped checks](../../poc/0/partitions/tests/archive.rs) advance the baseline only on success. SQLite and PostgreSQL opened zero sessions for an otherwise valid dirty archive or restore. The caller recovered the proposal with `UnsavedChanges`. A stale, unchanged value still reached the writer and returned `Conflict`.

**What still reaches the host?** [One-key batches](../../poc/0/partitions/tests/archive_bindings.rs) preserve branch, membership, permit and duplicate positions. A host editing only capacity still honors retention installed solely on the child. At M0.3d, `verify`, `verify_with`, `Related::audit` and `change_rules` refused a managed branch and archive layout with `Schema` on both engines. [M0.3f](#m03f-evidence) closed that gap. The [supervisor](../../poc/0/live/tests/restricted_watch.rs) can read the permitted SQL projection but cannot register a whole-record watch with a local projection. Carry the watch refusal into M0.6. M1 must demonstrate the permitted answer before publishing a queue.

**Verification.** Windows x86-64, Rust 1.89.0 and stable. Both compilers passed the workspace with default features disabled and with all features, the three independent host workspaces with all features, bootstrap and subtraction checks. Stable passed Clippy and rustdoc with warnings denied. WebAssembly builds covered the domain and Core. The portable tree contains only KoR and LinqR with default features off. The [Studio checks](../../poc/0/studio/README.md#run-from-the-repository-root) passed with and without the contributor.

The [reduced workspace](../../scripts/check_prototype.py) checked 15 dependency trees and 25 test runs including real SQLite, PostgreSQL and MongoDB. The first injected fault triggered the grouped rollback assertion before the single-record assertion. After matching the specific missing `UnsavedChanges` result, the full mutation phase detected all 36 faults in a fresh copy. Reproduce the checks from the repository root.

```sh
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p1-domain -p p1-records
cargo build --frozen --manifest-path poc/0/Cargo.toml -p p1-domain --target wasm32-unknown-unknown
python -B scripts/check_postgres.py cargo test --frozen --manifest-path poc/0/Cargo.toml -p p1-partitions -p p6-live --all-features --test archive --test archive_capacity --test archive_bindings --test restricted_watch
python -B scripts/check_prototype.py --mutate --postgres --mongodb
```

**Dependency on placement.** M0.3e starts with an application that has one configured adapter, then adds a second eligible provider. The [placement requirements](../architecture/open-decisions.md#choose-a-provider-and-a-resource) need a public choice among providers without asking the model author to assemble stores.

##### M0.3e · Let contributors decide where work belongs

> I added a database. Let me save a Todo. When I add a second one, let me choose the default.

Prove each dependency separately. No dashboard, identity provider or cluster manager is needed for this stage.

| Order | Outside proof | Counterexample |
| --- | --- | --- |
| 1. Provider and resource | Start with a direct eligible adapter and configuration through conventional startup. Repeat with SQLite and PostgreSQL together. Confirm automatic election, an owner override, a model preference and a scoped selection against actual data. Add another named instance of an installed provider to a running host. | Reverse discovery order. Add a private transitive adapter. Offer two unrelated databases of one kind without a default. An explicit unavailable name must fail before dispatch. A new default cannot redirect a tracked edit or existing allocation. |
| 2. Absence and naming | Start fresh with no tenancy on both SQL engines and MongoDB. Inspect actual schemas, indexes, filters and documents. Use [built-in partitioning](../architecture/open-decisions.md#partitioning-belongs-with-data) with an independent naming contribution. Read colliding IDs in base, archive and nested partitions. | Remove partitioning input. No synthetic tenant, residual tenant predicate or empty suffix may remain. Reject collisions, unsupported fixed mappings and attempts to reinterpret an old tenant-bearing store. |
| 3. Scope and placement | Use the same declaration for shared rows, independent tables or collections, and verified dedicated databases. Vary one dimension at a time. Mix tenant database, branch container and a residual field. Clear just the partition. | Keep both branches on each store as in [the existing probe](../../poc/0/partitions/tests/routes.rs). Alias two bindings to one database. Refuse an unprovable split of [tenant-wide uniqueness](../../poc/0/partitions/tests/unique.rs). Never treat a different URL as proof of isolation. |
| 4. Inherited use | Let a second contributor select an archive partition. Show that naming, remaining restrictions, authority and ownership follow the operation without tenant code in that contributor. | Change scope or retire the resource during use. Finish or refuse under the bound ownership. No write may drift into another customer's destination. |

Run the common document operations on real MongoDB. Where a family cannot meet a requested capability, verify the refusal and keep positive support open. Inspect the physical data independently of the managed reader.

###### Provider and resource evidence

Order 1 connects [the direct dependency](../../poc/0/databases/Cargo.toml) to [a save](../../poc/0/databases/tests/choice.rs). Core offers each concrete module to a declaration before erasing its type. Data uses that moment to bind the model to a family. F12 assembles the available providers and owner configuration once. F7 carries a scoped choice. The existing Data pipeline still owns policies, validation and tracked edits. No entry point is published.

[SQLite and PostgreSQL](../../poc/0/databases/tests/providers.rs) elect the same provider in reverse order. An owner, a model and a scope can each make a different choice. [MongoDB](../../poc/0/document/tests/discovery.rs) exercises the same API without SQL. A private helper can compile PostgreSQL without offering it to the application. Ambiguous same-kind locations require a choice. A retired name cannot be reused. A required allocation survives changes to the default. [A second placement rule](../../poc/0/databases/tests/choice.rs) used to replace the first, even when the first denied the operation. Both paths now reject repeated choices at startup.

The [subtraction check](../../scripts/check_prototype.py) keeps the outside hosts and removes later applications. Dropping the successful first-use lease makes a lost table quietly reappear. The outside proof rejects that behavior. The framework that remains consists of typed discovery, family binding and a per-host inventory that feeds existing routing and shared acquisition.

A typed declaration currently needs to accept every direct factory result. Ordinary modules work without special handling. The running host knows the available resources. Persistent customer grants, onboarding and moving data between locations remain separate work.

###### Container and placement evidence

[An ordinary save](../../poc/0/databases/tests/containers.rs) produces a table keyed by `id` on SQLite and PostgreSQL. [MongoDB](../../poc/0/document/tests/partitions.rs) has one unique business index and stores only the revision beside the model. [Managed lowering](../../pillars/kor-data/src/provider/managed.rs) accepts zero restrictions and checks the required guards before applying a query. The [native projection](../../poc/0/document/tests/native.rs) still applies permission before taking the first answer. A host opening an older numeric tenant layout must request `with_legacy_tenants()` explicitly. No automatic conversion took place.

Two outside authors can choose a market and a language in either order. [Archive](../../poc/0/archive/src/lib.rs) can then ask for a nested partition with no knowledge of those choices. The same key retrieves different records in the base, archive and year. Replacement, clearing and cancellation restore the enclosing choice. Selecting a partition neither moves a record nor changes archive membership.

Keep `ScopeKey<T>` about the required fact. [Data](../../pillars/kor-data/src/container.rs) gathers all the facts before deciding which belong in a name. One branch declaration supports a shared field for A and a separate table for B. For D, a dedicated database, branch table and required region field work together. Clearing the archive leaves all three in force. The family binds the actual relation, key and remaining restrictions. A tracked edit and a live answer retain the original scope even where the stored discriminator disappears.

A second store pointed at D's exact database. Removing [the owner comparison](../../families/kor-data-relational/src/ownership.rs) let E read it. The relational family checks a durable assignment on each new session, including a check for a marker on an ordinary connection. Assignment requires a fresh database prepared offline. With a writer lock held, retirement left the pending save on its original resource and refused the next use. MongoDB refuses exclusive placement until it can establish comparable evidence.

A conditional name can vary by branch even when its component is the tenant ID. Removing the split check let a tenant-wide unique claim span tables. Both families conservatively refuse active name components for those claims. [The outside checks](../../scripts/check_prototype.py) deliberately break both the owner and split checks. [Vector search](../../poc/0/colors/tests/gallery/vector.rs) refuses a container it cannot identify. Automatic enumeration of dynamic containers and administration of related tables, durable effects and content across those placements remain open for M0.3f and later stages.

**What remains after removing Archive?** A caller can use `partition("archive").scope(work)` directly. The SQL and document families share the same scoped input, naming rules and rejection of unsupported splits. Data has no dependency on a recycle bin or tenant registry. No additional host lifecycle or global interception mechanism was needed.

**What still reaches the host?** The host names its models and supplies provider settings, permission to provision and any explicit placement rules. A contributor adding a partition has to handle the scope result as well as the operation result. The resource holds one binding per model and resolved name until retirement. A workload with unbounded names needs a lifetime decision before using that convention. This led to [explicit coverage for administrative work](#m03f-evidence).

**Reproduce the checks.** Run the [database host](../../poc/0/databases/README.md), [MongoDB cases](../../poc/0/document/README.md) and the reduced workspace with `python -B scripts/check_prototype.py --mutate --postgres --mongodb`. The reduced run detected 39 deliberate faults. The independent hosts exercise discovery without the database application. The [capability graph](../architecture/capability-graph.md#four-stars-one-entity-operation) keeps endpoint publication separate.

##### M0.3f · Use one effective mapping everywhere

> Verify and change the rules on the very stores this application writes.

Derive the binding for each configured placement from the same declarations used by the operation. An authorized administrator can inspect a physical layout without impersonating a member. State the intended coverage of a whole-store action. If a binding cannot be enumerated or verified, report the gap and refuse an incomplete change.

* Provision, verify without mutation, check installed rules, change rules, audit relationships, adopt existing stores and [hand off ownership](../../families/kor-data-relational/src/handoff/mod.rs) with the same names, fields, retention and contracts. Include indexes, blobs, outbox and any other affected auxiliary state. Recheck compatible contracts in the transaction or under a barrier excluding older writers.
* On SQLite and PostgreSQL, exercise `verify`, `verify_with`, `change_rules` and `Related::audit` on ordinary, branched and archived tables. Count only live rows in each full business scope. A hidden live assignment counts. An archived one does not. Seed matching IDs across branches. Corrupt one branch and require the audit to find precisely that violation. A parent-only writer must respect child retention and vice versa.
* Repeat equality, count, projection, ordered windows and split key lookups with the same permit. Cover edits, grouped refusals and restore. Vary independently the container, a required predicate, a writer contract and the audit grouping. Each deliberate fault must make the relevant outside assertion fail.

**Exit.** Record real provider results, unavailable prerequisites, remaining refusals and the cost of the unscoped path. Repeat the [workspace checks](../../CONTRIBUTING.md#rust-checks), bootstrap and subtraction checks and `python -B scripts/check_prototype.py --mutate --postgres --mongodb`. Keep artifacts disposable. The results must distinguish today's archive flag, selecting a partition and actually transferring data.

###### M0.3f evidence

**What can an independent author do?** An operator can prepare a location before admitting a user. The same model can go straight to `save`. Both paths use the adapter the application already has.

```rust,ignore
use kor::prelude::*;
use kor_data::{Database, Databases, Record, Store, manage};

#[entity]
struct Todo { title: String }

let app = kor::app!(using = [manage::<Todo>()])?
    .with(Database::new("sqlite", "todos.sqlite").create_if_missing())
    .build()?;
let db = app.run(|db: &Databases| db.clone())?;
app.scope(db.at(Store::named("sqlite")).make_available::<Todo>()).await??;
app.scope(new!(Todo { title: "Ship it".into() }).save()).await??;
```

[SQLite](../../poc/0/databases/tests/choice.rs), [PostgreSQL](../../poc/0/databases/tests/providers.rs) and [MongoDB](../../poc/0/document/tests/partitions.rs) take the same request. The adapter can create an unassigned SQLite file, install tables in an existing PostgreSQL database or initialize a MongoDB collection with its validator, indexes and writer requirements. Creating a server, adopting an existing unmanaged collection and replacing a missing dedicated database each require other decisions.

**What can we remove?** The operator needs no test record, impersonated session, alternate schema or separate startup routine. Preparation and ordinary first use share one acquisition per host binding. In the [retry case](../../poc/0/databases/tests/choice.rs) a missing volume prevents preparation. After the volume appears, the same host can prepare the mapping concurrently with its first save. Without the creation grant, `make_available` only checks existing storage. A successful binding does not repeat provisioning on a later request. The owner still gets a fresh check. [Inspection](../../pillars/kor-data/src/databases/catalog.rs) can address a particular mapping or check the current partition on a snapshot of all active locations. It stops on the first failure and identifies the store. Each provider checks its own database. There is no common instant across databases.

[One contributor](../../poc/0/databases/tests/containers.rs) varies the location, table name and remaining fields. The owner can supply all coordinates to inspect a dynamic address without granting access to its rows. Omitting one fails. The same change of SQL rules stops an old writer in both regions sharing the table. A sibling branch, the archive partition and another database keep their original contracts. A different host cannot use the inventory as its own.

[The outside SQL tests](../../poc/0/partitions/tests/archive_bindings.rs) measure one session per verification with or without a writer check on ordinary, branched, retained and combined bindings. The ordinary case reuses the base layout. The catalog adds a factory function per eligible model and provider. It adds no verification round trip to a regular save. A fresh ordinary table needs no tenant or archive column. The tests compare filtered reads, counts, projections, ordered windows and one-key batches under the same permit. A failed grouped edit rolls back. The caller keeps the edit for a retry.

[Auditing](../../poc/0/partitions/tests/audit_scope.rs) groups both ends of a relationship by the complete business identity. A hidden live assignment counts. An archived assignment does not. Repeated IDs in different branches remain independent. A failed adoption leaves both previous writers usable. A successful adoption excludes both. A deliberately broken branch produces the expected totals without returning the affected keys.

[Choosing a partition](../../poc/0/databases/tests/containers.rs) selects a name. [Archiving](../../poc/0/partitions/tests/archive.rs) changes membership in place. [Handoff](../../poc/0/partitions/tests/managed_handoff.rs) transfers data. The complete SQL inventory includes each managed partition. The copy preserves binary scope values, revisions, archive flags, uniqueness and supported pending work. [Omitting a work table](../../poc/0/relational/tests/interrupt.rs) leaves the source open for repair. Retrying an interrupted transfer requires the original reservation.

**What still reaches the owner?** A placement function can answer a particular question without knowing the set of all possible addresses. That set belongs to the contributor with the inventory. The current owner supplies dynamic coordinates explicitly. An SQL rule change affects a whole table and compares the installed writer requirement inside its transaction. There is no atomic change across databases. [MongoDB inspection](../../adapters/kor-data-mongodb/README.md) reads the validator, indexes and contract separately. It cannot fence older writers for a rule replacement. Unsupported coverage returns a refusal. A handoff cannot transfer owned blobs. [Maintenance](../../poc/0/placement/tests/relocate.rs) refuses placements whose auxiliary records cannot preserve the full identity. No administrative operation automatically becomes an endpoint.

**Verification.** The root workspace and independent hosts passed on Rust 1.89.0 and 1.100.1. Both toolchains passed bootstrap and subtraction, the database and partition suites on SQLite and PostgreSQL, and all 20 MongoDB cases. The stable runs also covered placement, live reads, Media, Marketing and Studio, including Studio without its optional contributors. Formatting, Clippy, documentation, portable WebAssembly builds and link checks passed. Cargo still reports the existing optional `kor-storage-file` dependency warning in `p4-assets`.

`python -B scripts/check_prototype.py --mutate --postgres --mongodb` isolated 17 dependency trees, passed 28 test commands and caught all 46 deliberate faults. The [deliberate changes](../../scripts/check_prototype.py) include dropping the partition, skipping preparation, creating a file without permission, merging scope groups, accepting stale writers, omitting part of a transfer and ignoring an installed document contract. Carry the same checks into M0.4 before extending persistence.

##### What M0.4 inherits

* **Cases 3, 15, 18, 19, 22 and 23.** [M0.4a](#m04a-evidence) established that a stale observation cannot match a recreated `Country("BR")` even after a restart. Check two relationships, a shared catalogue parent, related edits and parent plus child creation against final state on one owner. Keep cross-owner refusal. Retain proposed values and restrict conflict details under current authority, including `Conflict::Unavailable`.
* **Cases 10 and 11.** Distinguish cancellation before admission, rollback, a lost reply and a recoverable commit. Keep ownership stable across reconciliation. Prove any promised History copy or Recycle Bin move rolls back with the edit and does not trigger itself. Do not require every entity to carry history.
* **M0.5–M0.7.** Carry the same decisions into command retries and active-owner checks, durable consequences, projected watches and explanations. A caller with only a projection grant must never need to read the full record. Keep the current refusal until the store projects under that grant. A scope change or revocation requires a fresh authorized answer or termination. Keep enforcement effective without the CLI.

##### M0.4a evidence

**What can an independent author do?** “Delete the record I read.” The [host](../../poc/0/databases/Cargo.toml) uses `kor` with `entity` and `discovery`, `kor-data` and its chosen adapter. The call works in a local task. No web host or retention package is required.

```rust,ignore
use kor::prelude::*;
use kor_data::{Database, Record, manage};

#[entity]
struct Todo { title: String }

let app = kor::app!(using = [manage::<Todo>()])?
    .with(Database::new("sqlite", "todos.sqlite").create_if_missing())
    .build()?;
app.scope(async {
    let task = new!(Todo { title: "Send the invoice".into() }).save().await?;
    task.delete().await?;
    Ok::<_, Box<dyn std::error::Error>>(())
}).await??;
```

A second author [installs Archive](../../poc/0/partitions/tests/archive.rs) and calls the same method. The live query loses the record, an authorized reader finds it in the archive, and restore recovers the original. A different contributor can require a grant to remove it. Refusal returns `error.proposal`. [Losing a SQLite file](../../poc/0/databases/tests/choice.rs) leaves the file missing, even with creation enabled. Once the operator returns the original file, the caller can retry a known refusal on that binding.

**What could we remove?** The application supplies no deletion mode, revision or table name. Core gained no lifecycle machinery. The [relational family](../../families/kor-data-relational/README.md#delete-and-reuse-a-key) reuses the writer requirement it already checks inside the transaction. A table needs nine extra bytes only after a permanent removal. There is no per-key ledger, new column or additional lookup on ordinary saves. The cost is a stronger PostgreSQL lock on that table’s writer requirement during deletion. New rows sharing a table can start at a higher revision even when their own key is new.

* **Case 15.** [Reusing BR](../../poc/0/relational/tests/lifetimes.rs) rejects stale edits, grouped writes and stale deletes. A deferred constraint aborts the commit and preserves the original row and writer requirement. Exhausting the revision range also leaves both intact. The test reopens SQLite and [restarts PostgreSQL](../../poc/0/relational/README.md#reuse-a-business-key) while a reader holds the old observation. In a separate compatibility check, a running client built from `18537c2` could still read after the new client deleted the record. Both its create and upsert returned `Incompatible` on both engines.
* **Cases 9 and 23.** [Two processes](../../poc/0/relational/tests/delete_process.rs) race the first assignment against removal of its parent. Exactly one succeeds. Each host exposes just its own writer and uses the installed relationship. [Branch scope](../../poc/0/partitions/tests/staffing.rs) keeps the same ID in a different branch independent. The host still configures the relationship before choosing which store to expose.
* **Two other consumers.** [Exit work](../../poc/0/relational/tests/ongoing.rs) keeps the removal’s revision. Current work ends and a later entry gets a fresh revision. A failed reconciliation restores the row and pending work together. [Handoff](../../poc/0/relational/tests/lifetime_handoff.rs) carries the minimum revision even when the last row disappeared between inventory and retirement. This ran within and between the two SQL engines.

**What still reaches the author?** To keep older applications writing to a table, upgrade them before the first permanent removal. Direct SQL can invalidate the contract. [MongoDB](../../poc/0/document/tests/records.rs) and [bindings with owned content](../../poc/0/placement/tests/placement.rs) refuse permanent deletion. MongoDB still needs durable revision allocation. Content owners need to decide how long to keep the bytes. A known refusal leaves the caller’s proposal intact. A lost acknowledgment still requires reconciliation.

**Verification.** `python -B scripts/check_prototype.py --mutate --postgres --mongodb` isolated 17 dependency trees, passed 29 test commands and caught 50 deliberate faults. After consolidating the retention check, a fresh reduced build ran the example above, checked that Archive’s five verbs disappear without the contributor, and caught all five removal faults in the [updated suite](../../scripts/check_prototype.py). Four repeat the earlier run. The fifth, reusing the removal’s own work revision, brings coverage to 51 distinct faults. The [server restart command](../../poc/0/relational/README.md#reuse-a-business-key) isolates the PostgreSQL restart from other tests.

**Next dependency.** [M0.4b](#m04b-evidence) takes [case 19](#m0-acceptance-cases). What can the author learn about a conflicting record after their read access changes? Keep the original route and scope, recheck current authority and disclose no stamp or diff when the row is unavailable. M0.4c needs final-state checks before several related edits can commit together. M0.4d distinguishes cancellation and recovery before commands depend on them.

##### M0.4b evidence

**What can an independent author do?** “Show me my title next to the one I can read now.” Start with the same [SQLite host](../../poc/0/databases/Cargo.toml) as M0.4a and enable `guard` on `kor-data`. The example uses a row rule for a reader who can see every column of a visible task.

```rust,ignore
use kor::{linqr::guard::Permit, prelude::*};
use kor_data::{Conflict, Database, Error, Record, manage};

#[entity]
struct Todo { title: String }

let app = kor::app!(using = [manage::<Todo>()])?
    .with(Database::new("sqlite", "compare.sqlite").create_if_missing())
    .build()?;
app.scope(async {
    let mut mine = new!(Todo { title: "First".into() }).save().await?;
    let mut peer = Todo::require(mine.id).await?;
    mine.title = "My edit".into();
    peer.title = "Published".into();
    peer.save().await?;
    assert!(matches!(mine.save().await, Err(Error::Conflict)));

    let reader = Permit::from(Todo::rule(|t| t.title != "Private"));
    assert_eq!(mine.compare(&reader, |t| t.title).await?, Conflict::Compared {
        proposed: "My edit".into(),
        current: "Published".into(),
    });
    Ok::<_, Box<dyn std::error::Error>>(())
}).await??;
```

[Case 19](#m0-acceptance-cases) keeps the proposal in the author's hands. The save reports a conflict without fetching the winner. The author can compare, reload, start a new edit or do nothing. A [supervisor](../../poc/0/live/tests/restricted_watch.rs) can ask for the same `AttentionItem` view as the queue. That permission still leaves a private note out of reach and cannot start a watch that needs a complete ticket.

**What could we remove?** [Data](../../pillars/kor-data/src/record/comparison.rs) asks one LinqR question twice, first on the proposed value and then at the original address. The [key predicate](../../pillars/kor-data/src/record/lookup.rs) comes from batch lookup. The watch's source check also protects this read in builds with `guard` alone. No adapter method, schema change, extra copy per edit or new Core contract was needed. Ordinary equality works on the two answers. [Remove `kor-data/guard`](../../scripts/check_prototype.py) and a tracked edit still saves, but loses `compare`. The five comparison checks each break a different part of the contract. They catch a missing permit on either value, a read sent to the wrong store and an answer delivered after a move or revocation.

* [SQLite and PostgreSQL](../../poc/0/relational/tests/comparison.rs) return one title in one session. Changing only the private note leaves both visible answers equal and the original edit stale. Changing the proposed key or losing permission on the proposal stops before opening a session. Revoking a live guard or moving the route after the database replies withholds both answers. Dropping the table reports a provider failure. A [missing file](../../poc/0/databases/tests/choice.rs) stays missing even when the owner authorized its initial creation.
* After a [grouped save](../../poc/0/partitions/tests/together.rs) rolls back, a reader can compare the ticket subject while the agent's capacity remains hidden. The application reuses the agent's original observation in a successful retry.
* [MongoDB](../../poc/0/document/tests/embedded.rs) returns only the requested fields, including an optional nested value. [Composite keys](../../poc/0/relational/tests/batch.rs) require permission to filter on each part.
* Changing [store](../../poc/0/databases/tests/choice.rs), [container](../../poc/0/databases/tests/containers.rs), host or logical scope cannot substitute another record with the same ID. [Archive](../../poc/0/partitions/tests/archive.rs) removes a record from live comparisons until restore. A new occupant of a reused key can appear if visible. Comparing it never authorizes a stale save.

**What still reaches the author?** Supply a current permit. Its row rule is fixed. A [live guard](../../poc/0/relational/tests/comparison.rs) can invalidate that grant while I/O is pending. A new permit elsewhere cannot revoke an old one on its own. Data checks the binding and column permissions again before delivery. A denied or missing answer gives `Conflict::Unavailable`, without fields or a revision. The caller learns what is visible at read time. Reconstructing what changed since load or settling an uncertain commit needs separate evidence.

**Next dependency.** M0.4c starts with “Release a slot and lower the agent's capacity together.” In a disposable copy of the [staffing test](../../poc/0/partitions/tests/staffing.rs), SQLite and PostgreSQL refused the group in both orders. Each proposal could still be compared. Saving the ticket first and then the agent worked, but exposed an intermediate state. Ask for one commit in either order and refuse a capacity reduction that still leaves too many assignments. Include two roles pointing at the same target, a shared catalogue parent and a parent created with its child. Keep the original observations on refusal.

#### M0 contracts

**Identity and construction.** A small declarative `new!(Todo { title, done: false })` supplies only the generated ID. Allocate it before the first save from the same replay-aware source as [`TodoId::fresh()`](../../core/kor/README.md#give-a-model-an-identity). Reject an explicit `id` or `..base` in the helper. Use ordinary Rust literals to supply an ID or a business key. Leave missing business fields to Rust's required-field diagnostics.

Generate a concrete nominal key such as `AgentId`, transparent over UUIDv7. `Id<T>` names `<T as HasKey>::Key`. Honor an explicit `#[key]` field's Rust type verbatim. Resolve the target of `Option<Id<Agent>>` from the declaration. Use the target's declared key in inverse queries, including a non-`id` field such as `Country.code`. Require neither a redundant `#[to]` nor a handwritten conventional `id` field.

**Policy binding.** Bind the concrete entity's local policy once per applicable composition. Combine explicitly installed module contributions with [`Policy::and`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/policy.rs#L320), rejecting duplicate codes and predicates. Use the same combined policy for generic saves, validation and audits, even when the app exposes no routes. Give bare declarations stable codes. A failed `#[must]` rejects the write. A failed `#[should]` can be reported without rejecting it. KoR evaluates relational and transition checks using the additional facts the transaction supplies.

**Managed reads.** Every complete, authorized, identity-preserving entity read returns `Tracked<T>`. Bind the entity, identity, scope, route and observed revision from one snapshot. A second lookup for the latest stamp could let an old row overwrite an intervening edit. Refuse an incomplete entity read or offer a permitted projection.

Reject `Todo::query(|t| !t.done).distinct().all()` at compile time. LinqR [marks the result as projected](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/query/source.rs#L510) even though it still names the entity. Returning a detached `Todo` would turn the next save into a create. Apply the same restriction to other materializing terminals and saved questions. Selecting a field and then calling `distinct()` returns plain values.

Keep views plain, even when they contain a key. Exposing a full revision or an equivalent changing token can reveal a private edit to a caller who sees no change in the view. The default write check uses the full tracked stamp. Experiments with concurrency checks scoped to a view or a command are outside these acceptance cases.

**Save contract.** Enforce permissions, scope and applicable invariants on every path, including a deliberate replacement.

| Receiver and operation | Observed fact | Required result |
| --- | --- | --- |
| `todo.save().await` on `T` | No observed revision | Atomically create only if the scoped key is absent. Return `Tracked<T>` after commit. On a conflict return the unsaved value in [`Refused<T>.proposal`](../../pillars/kor-data/src/record.rs#L371-L374). |
| `todo.save().await` on `Tracked<T>` | Observed identity, scope, route and revision | Require the same identity, scope and route. Replace only a live row matching that revision. Preserve edits on refusal. Publish the next stamp only after commit. |
| `todo.upsert().await` on `T` | Explicit intent to create or replace | Insert when absent or replace a live row after reading its authoritative pre-image in the transaction. Reconcile consequences against that pre-image. |
| `todo.delete().await` on `Tracked<T>` | A live, unedited observation with the same key, revision, route and scope | Apply any installed retention requirement. Otherwise require safe permanent removal. On refusal return the proposal. |
| Restore | A retained tombstone and authority to restore | Require explicit restoration. Neither save nor upsert revives a tombstone. Apply the same entry and capacity checks as a new active assignment. |

The adapter must never reuse a committed revision token for the same scoped key, even across hard deletion and recreation. Test that property without dictating a global sequence. A generated ID or a stale revision cannot identify which writer committed. When outcome recovery is promised, persist a receipt under a durable operation identity in the same transaction. Otherwise report uncertainty if acknowledgment is lost.

**Commands and membership.** Leave `fn approve(...)` callable on ordinary Rust values. Generate the sibling module `approve` with `approve::call`, `approve::preview` and `approve::submit`. Ordinary calls use native reference coercions. No tuple dispatch is required. Managed calls validate the proposal under current authority. Preview discards it. When jobs are enabled, submission queues inputs and execution rechecks them. A successful preview grants no right to apply stale work.

**Relationship integrity.** Each active enforced relationship needs a live parent in the final state of the transaction. Resolve scope from the target. A tenant-local parent must match its tenant. A global catalog can serve many tenants. Apply the declared role and lifecycle rules to decide which references remain active, including any explicit historical exceptions. Default to `Restrict` for soft and hard parent deletion while active dependents remain. Serialize competing changes and refuse a cooperating writer that cannot uphold the active contract, even if that binary never registered the child type. Unmanaged SQL needs separate database enforcement or access controls.

Compare the original and final active owners for each ticket in scope. A missing, deleted or non-assigned ticket has no active owner. For `Sam → Jo` the assigned ticket can be `Modified` while the Sam edge exits and the Jo edge is `Entered`. Check Jo's shift on entry under the same serialization that protects capacity. Revalidate affected capacities against all final active tickets in business scope, including tickets hidden from the caller. An unchanged assignment does not prevent its owner from clocking out.

**Classification.** Use `#[protected] description: String` and `#[protected] draft: Option<DraftReply>` on the ticket. The hint goes to leaves such as REST. Application code keeps ordinary Rust values and query semantics. [ADR-003 is deprecated](../architecture/developer-sovereignty.md#adr-003-is-deprecated). Core needs no masking policy engine.

**Storage.** The author declares one domain type. Generate private mappings only where storage needs additional fields. Preserve every stored field on complete reads. [Defaulting a skipped field](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr-macros/src/derive/struct_derive.rs#L221) can silently replace a saved draft with `None`.

**Watches and reactions.** A private edit changes the stored revision even when the public projection is identical. Compare permitted values by stable key for delivery. Recheck the full observed revision for pending work. [`Track`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-stream/src/keyed.rs#L696) calls `ExecAsync` directly. Check authority before each read and again before delivery, including when [a refresh was already pending](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-stream/src/changes.rs#L127). End a revoked watch with a typed refusal, currently [`WatchError::Revoked`](../../pillars/kor-data/src/watch.rs#L37). Treating revocation as an empty snapshot could [send old values in exit events](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-stream/src/keyed.rs#L222).

#### M0 acceptance cases

Use the same 25 base cases on both engines wherever a store participates. Apply the [M0.3d through M0.3f variations](#review-before-m04) to the relevant cases. Run an unscoped control and install an optional tenancy contributor for cases that require it. The [M0.3 variations](#composition-in-m03) also exercise both adapters in a single host. Run pure compile-time cases once. Record failures or missing prerequisites per engine. Use local permits and revoke them at controlled points without an HTTP server. Cases 12 and 24 need one real inference route for the [drafting example](../guides/support.md). A [thumbnail job](prototype.md#a-real-reaction-and-a-live-answer) can exercise the same recovery mechanism in PoC 0 but cannot close those cases. The wider provider matrix belongs to later milestones. [Case 26](#case-26-index-advice) checks index advice.

| Case | Required observation |
| --- | --- |
| 1. Direct saves | Race two independent connections for the last slot, once on SQLite and once on PostgreSQL. Exactly one assignment commits per run. |
| 2. Commands | Repeat the race through `#[command]` and once with one direct save and one command. A previously valid preview or queued call must recheck the last slot. |
| 3. Two relationships to Agent | A reporter-only edit skips the capacity check. A new assignee triggers it. |
| 4. Capacity reduction | Race the reduction with an assignment. No committed outcome exceeds capacity. |
| 5. Restricted caller | Allow complete reads of permitted rows. Hide one same-tenant ticket that would sort first. Compare complete and projected reads after remapping and limiting to one. Both return the first permitted ticket. The hidden ticket still counts toward capacity. |
| 6. Tenant-local IDs | Equal IDs in different tenants affect only their own records and counts. A task missing required scope refuses access even if it bypassed `kor::spawn`. |
| 7. Restore | Restoring a deleted ticket rechecks capacity even when its assignee is unchanged. |
| 8. Canceled edits and revocation | With no listeners, a real entry commits its required job. Priority `3 → 10 → 3` emits no membership job or stream event. Preserve two equal explicit occurrences. Run the [watch cases](foundation.md#watch-acceptance-cases) with two filters. Revoke access before refresh and verify no query starts. Revoke during a read and discard its result. Both watches report revocation with no synthetic exits. |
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

Establish the authorized session at each boundary. Prove that a direct call, REST request, job and MCP tool inherit the same applicable resource and membership decisions. A request field naming a tenant is insufficient. Keep resource administration separate from publishing a business operation.

#### The EntityController test

> Give the team a REST API for its task list. Later, let supervisors assign a ticket from their branch queue.

Reproduce the small authoring cost of [Koan's controller](../architecture/capability-graph.md#source-evidence). Use the [M0.3 app](#composition-in-m03) and a separate Todo resource. Keep the same domain, scope requirements, providers and Data operations. Start with no public routes or tools. Today's [`manage::<T>()`](../../pillars/kor-data/src/lib.rs#L97-L139) assembles policy and is already called by `store` and `read_from`. The [one-line REST sketch](../study/serving.md#what-an-application-author-should-experience) sets an authoring budget. Its spelling is open. Publication must neither register Data twice nor grant a caller access.

| Step | What the author decides | Acceptance |
| --- | --- | --- |
| M1.1 · Conventional resource | Publish Todo to a team over REST in one declaration. | Inherit listing, keyed lookup, create, conditional edit and removal where supported and granted. Separate writable inputs from returned fields. A stale edit preserves the proposal. Keep the same rules as local saves without a controller per model. |
| M1.2 · Named operation | Publish the [triage rule and view](../guides/support.md#share-a-view-across-http-mcp-and-a-live-stream) to supervisors. Offer assignment without general edit rights. | A known ID cannot widen membership. Bind branch, source, row and field grants before filter, count, order, page or relationship expansion. Inspect the actual provider work on a large queue. A bounded page after fetching the entire table fails. Unsupported requests fail explicitly. |
| M1.3 · Independent delivery | Choose REST, a live answer or an MCP tool for a published operation. | Run Web alone, MCP without Web, then both with matching grants. Assigning ticket 43 removes it from triage. Recheck membership at execution, including after preview. Compare authorized answers, refusals and action effects. The live queue returns the complete permitted set up to 500 rows or reports incompleteness. |
| M1.4 · Change and removal | Make the resource read-only, then remove Web. | A POST that queries still works. Writes disappear from OpenAPI, generated clients and MCP discovery. Reject stale mutation requests at execution. Removing Web leaves permitted MCP calls working. Removing both leaves direct edits subject to the same Data rules. |

Keep the audience and accepted operation independent of the wire format. Have a third-party crate invoke the same permitted operation through public APIs with Web and MCP absent. It must need no private controller state or duplicated membership check. Check that rendering cannot widen the answer. A [local view of a whole-record watch](../../pillars/kor-data/src/watch.rs#L9-L16) requires full read rights today. Demonstrate projection under restricted grants at the store before claiming the public queue works.

- **`kor-web` (`Axum`) and `kor-auth`.** Derive read, write and transition routes (`GET /tickets/needs-attention`, `POST /tickets/{id}/assign`). Support `KeyedView` SSE, RFC 9457 refusals, `Posture` gates, ES256/EdDSA bearer auth and a `DevelopmentOnly` `/auth/dev` persona switcher. Describe permitted inputs and published answers separately in OpenAPI 3.1 and the zero-build `/_kor/client.mjs` with `.d.ts`.
- Build `kor-mcp` with `linqr-wire` and `linqr-codec` over stdio and Streamable HTTP. Describe typed IDs with `x-kor-reference`. Expose permitted entity queries and `#[command]` preview and apply tools. Measure a two-tool discovery and execution mode against the full tool list.
- Test explicit field encryption at rest in `kor-classification` with `#[classified(encrypt_at_rest)]`, authenticated encryption and scope-bound keys. Refuse unsupported substring and range queries on ciphertext at `app.build()`. Use `kor-telemetry` to connect `linqr-tracing` to `tracing` and OpenTelemetry over OTLP.
- Let an application run the same checks as the pillar with `kor_conformance::certify_app!(support)`. Show which test fails when a required check is removed.
- **Sample proof.** Port `FirstUse` (`Approval`) and `GardenCoop` Chapters 1 and 3. Verify that HTTP and MCP apply the same transition guards as direct saves. Check what each audience sees in errors, conflict details, public views and SSE.

**REST acceptance check.** Mark `Customer.phone` and `Customer.email` as `#[protected]` strings. With no field read grant, default REST masks both. Grant phone read and verify only the phone appears in full. Remove that grant. For one partner, have application code supply “Call the branch office”, the last four digits, then the full stored phone verbatim. Each response must preserve the exact supplied value without an override attribute or a second mask. Email and other audiences keep their defaults. Rendering leaves storage unchanged. Naming a field cannot grant the caller disclosure, filter or write access. Reapplying a mask during serialization must fail this test.

---

### Milestone 2 · Move an existing application between stores

Extend [M0.3b](#composition-in-m03) to branches on different families. Exercise the common operations on MongoDB and a relational store in one host. Request a guarantee unavailable on one route. Only that operation should refuse. Selecting among provisioned sources leaves existing data in place.

Exercise a deliberate change to the default with existing allocations. Compare a new tenant and an existing one after restart. Verify an interrupted transfer, old-writer exclusion and recovery before switching the existing allocation. Reusing a familiar resource name cannot authorize a different physical owner.

Separately, try moving the same domain model between relational, document, key-value and columnar stores. Record which operations transfer unchanged and where an adapter must refuse a request.

- **Providers.** Extend the SQLite and PostgreSQL suite to existing schemas and partitions. Expand MongoDB coverage. Exercise key-value, document and columnar families with KoR adapters for redb, JSON documents and Parquet. On PostgreSQL, serialize affected parents with a lock or guarded revision advance. A decision about a population, including the absence of a match, needs serializable protection or an equivalent guarantee before its first decision read. Refuse unsupported operations and bound retries to replay-safe work. Only accept `#[unique_per]` when the adapter can enforce the scoped constraint.
- Use `ParadigmShift` to extend the [built-in partition trials](#review-before-m04) to time-based naming, legacy tables and cross-family transfers. Bind physical relations through `relations: &[String]`, provision partitions separately and retain the partition on shared Outbox entries. Try an existing table with `#[relational]`, two-way `#[stored(...)]` codecs and `StorageLifecycle::External` to prevent schema changes.
- **Legacy data audit.** Use the same bound `Policy<T>` as the save path. [LinqR pushes down one failure predicate](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/QUERY.md?plain=1#L619) and explains matching rows in Rust. Restrict a blocking audit to `RuleSeverity::Must`, include warnings in a review, and bound retrieval on large tables. Default to redacting protected values from generated explanations.
- Extend the [offline round trip](prototype.md#switching-with-existing-records) to `kor-cutover` with `CloseAndDrain`. Stream through `Rows::pull` and measure peak memory as row counts grow. Verify canonical `Scalar` values with BLAKE3 digests across SQLite, PostgreSQL and MongoDB. Archive older partitions in Parquet and repeat the same tenant-scoped LinqR queries.
- Port `ParadigmShift`. Adopt a legacy SQL table, publish REST, OpenAPI, SSE and MCP, then move data to document and Parquet storage. Record any domain edits the move requires.

#### Case 26. Index advice

Feed the actual scoped capacity count and attention queue plans to LinqR's [index advisor](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/storage/linqr-store/src/sql/advisor.rs#L371). Report candidates and their originating plans in `kor explain`. Advice never applies DDL, including on managed tables.

On representative seeded data, capture the provider's `EXPLAIN` for the executed SQL with its real parameter bindings. Compare it with a fixture where the candidate was installed explicitly. Include a partial index the planner cannot use for the bound query. Distinguish suggested, present and chosen indexes. Fail the case if KoR claims use from generated DDL alone or changes the schema during advice.

---

### Milestone 3 · Choose model routes and recover interrupted work

An application should be able to choose where a prompt runs, retrieve the evidence behind an answer and find out whether an interrupted call can be retried safely.

- Vary the approved AI route and Media queue independently of Data and Storage in the same session. Repeat through Poster and Marketing. The higher-level consumers should need no knowledge of tier names or provider settings.
- **`kor-ai` and connectors.** Bind `#[prompt("...")]` to its concrete `Policy<Output>` for validation and bounded repair. Default to local processing for protected inputs. Test an explicitly selected remote route and refusal when a required locality guarantee cannot be met. By default, omit prompt and reply text from `AiReceipt` telemetry. Exercise `AiElection` across local ONNX and Ollama, shared `OpenAiWire` providers, Anthropic and Gemini.
- Test `#[embed("{name}. {description}")]` against LinqR `Vector<N>` columns through separate KoR vector adapters for SQLite vector functions, pgvector with HNSW and Qdrant. For `#[searchable]`, compare SQLite FTS5 and PostgreSQL `tsvector` results. Record how ranking and reciprocal rank fusion affect the final order, including which providers can supply BM25 scores.
- **Durable playbooks.** Resume from the last durably recorded step. If a provider completed a call before a worker crashed and its result was never recorded, require provider idempotency or reconciliation before promising a single charge. Cron and interval scheduling belong to `kor-jobs`.
- Complete `GardenCoop` chapters 2 and 4 and the `PulseDesk` exercises for `SafetyGate`, `OpsInvestigator`, checking evidence and authorized MCP triage.

---

### Milestone 4 · Review a rule change before deployment

Use the same rule change to test what a reviewer can predict, which failures can be reproduced and where the available evidence ends.

- Run `kor-sim` on one thread with virtual clocks and seeded IDs. Inject worker crashes between inference and commit, revoke access during a refresh and use recorded command `Question` predicates with `linqr::Router` to reproduce contention.
- Compare two revisions with `kor diff main..HEAD`. Aim for a 15-line review showing example `Witness` rows for changed rules, affected HTTP, MCP, SSE and Outbox consumers, and scope checks. Flag opaque code. Exercise `kor-studio` at `GET /_kor` with local assets and `DevelopmentOnly` access.
- **`kor-analytics`.** Materialize saved LinqR questions against tenant-scoped Parquet snapshots with row-group pruning through KoR's columnar family. Record freshness requirements, provenance and coverage gaps.

---

### Milestone 5 · Add identity, storage and optional integrations

Test a standalone application first. Then enable the integrations it needs and verify what happens when an optional service disappears.

Exercise the [optional tenancy contributor](../architecture/open-decisions.md#let-a-session-establish-scope) end to end. Let an owner list and add resources of installed kinds, grant eligible choices, provision a dedicated deployment and onboard a customer while the shared host continues serving others. Keep the administrative registry independently reachable. Test concurrent users, revocation, ingress to the dedicated deployment and a runner selecting all basic-tier tenants. Require a fresh authorized scope per job. Remove tenancy entirely from the standalone application.

Reuse [Branches](#composition-in-m03) in an outside crate. Carry the same branch through a job, an attachment lookup, a cache key and a vector search. Seed matching IDs and names in both branches. Inspect the returned bytes and search candidates as well as the final answer. Remove each optional consumer independently. Keep the scope declaration and entity unchanged.

- Exercise durable `Identity` and `Membership` records, OIDC and an embedded OAuth 2.1 server with PKCE and device authorization for MCP clients. Test local storage and S3 with SigV4, including safe `BlobRef` cleanup after commit. Keep tenant scope in cache keys across local, SQLite and Redis caches. Check optional worker notifications over Redis, NATS and AMQP.
- **`kor-koi` and WASM.** An optional `koi-wire` contributor registers post-quantum HTTPS routes, maps verified Koi `ML-DSA-65` member identities into `CallerAuthority`, advertises MCP tools and discovers enrolled S² LAN GPU nodes. Discovery leaves the application’s model routing choices intact. Certify pure `wasm32-unknown-unknown` domain builds against the same single-row policies as native builds.

---

### Milestone 6 · Measure the cost of change and assess 1.0 readiness

Publish the methods and results, including regressions and limits. A smaller diff counts only if both applications still meet the same business requirements.

- Compare ten successive product changes in idiomatic `axum` with `sqlx` and in KoR (`V0` to `V10`). Start with a queue and introduce tenancy, branch scope, soft deletion, MCP, SSE and an AI draft reaction. Change a rule over 2,000 rows and archive older partitions in Parquet. Record these measures for both implementations.
  1. Coding-agent tokens for input context, generated changes and compiler repairs. Preserve the initial attempt from a human and an agent before either sees the example. Record which attempts compiled, which predicted effects matched, the first useful diagnostic and the number of unrelated files needed for repair.
  2. Tokens spent on MCP tool definitions and query responses at runtime.
  3. Incremental `cargo check` time, binary size and resident memory.
  4. First-pass results on six fault tests covering contention, write skew, revocation, crashes and deployment storms.
- Before a 1.0 release, review security and publishing provenance for each crate. Check whether a roughly 1,500-token `llms.txt` and agent skills (`$kor`, `$kor-explain`, `$kor-diff`) suffice. Run workspace `cargo clippy -- -D warnings`, `RUSTDOCFLAGS=-Dwarnings cargo doc` and `cargo audit`. Exercise the 34 LinqR conformance mutations and the KoR suite against live PostgreSQL, MongoDB, Qdrant and SQLite.
