# KoR as a meta-framework, independent review

[Study index](README.md) · [Review brief](kor-meta-framework-review-prompt.md) · [Founding laws](../../../VISION.md#nine-founding-laws)

## Pass 1. Independent conclusions

```rust
let cards = Todo::query(|t| t.user().active).select::<TodoCard>().await?;
```

Imagine this is the application's entire read. A user becomes inactive between pages. Another loses permission to see the owner's address. The store cannot sort by a protected value. A worker is still delivering yesterday's cards. Which promises survive? That is the test I would apply to KoR. The domain author should have to explain what an active owner means once. Every component acting on that decision owes an account of what it could actually establish.

These are design sketches. I inspected the [KoR vision](../../../VISION.md), [application surface](../../../README.md), [contributor constraints](../../../AGENTS.md), Koan at `c7dd101a8e` and LinqR at `50987378` before consulting the three proposals. I read source and test expectations, without running the suites. I distinguish LinqR's uncommitted work below. Source links now point to the reviewed commits. For work that was local at review time, the links use the subsequent LinqR commit `8b8c472`.

### 1. What must travel

Three different questions survive a handoff.

- **Where did this value come from?** A direct rename still denotes the source field. The same output type can be filled from either a private title or a public caption.
- **What affected the decision?** An owner relationship, a predicate, a sort key or an aggregate can change membership, order or counts without contributing a single displayed field.
- **What did the application promise here?** An allowed response, a storage requirement and permission to send text to a model have different audiences, lifetimes and owners. None follows automatically from the others.

Keep identity, scope, explicit module composition and the means of associating an operation with its declarations in core. Let Rust carry ordinary values and typed units. Use LinqR's bound expressions for inspectable work. Each contributor interprets its own declarations where the action is possible. A store can check coverage for each write, a scheduler can apply retention to copies, a transaction can record required audit facts alongside a change, and an AI route can decide whether it may receive the assembled prompt. A string formatted by arbitrary Rust does not carry a proof of its inputs. If the application requires confinement, choose an eligible destination before handing it the string. No framework-wide rule interpreter is needed.

LinqR's [notes](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/entity/schema.rs#L88) describe leaves. [Projection lowering](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr-macros/src/derive/projection.rs#L45) binds expressions to slots. The [guard](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard.rs#L106) and [permit](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/permit.rs#L85) can check source uses, while [presentation](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/src/present.rs#L50) shapes a result separately. A set of used columns cannot tell which output was a direct copy. A filtered count may disclose something even with no field in the output. A generated mask is a sensible default. An author supplying that audience's value has already made that presentation decision, even if the bytes match the input. A remote caller has made no such decision.

Koan's [classification check](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/ClassifiedRealization.cs#L23) illustrates a gap. It enumerates demanded fields but checks for the presence of any transform contributor. Register a transform for a different field and that particular check passes. For an explicit promise, ask whether this field on this route is covered. Recheck facts that can change after startup at the point of use.

### 2. When an adapter gap can be closed

First establish equivalent observable results, authority to move the necessary data, and a bound on the additional work. Then choose the cheapest eligible path. A common implementation earns its place when it can uphold those conditions across providers.

| Request | Legitimate shared work | Decisive refusal |
| --- | --- | --- |
| Sort or filter beyond provider support | Keep mandatory scope at source, fetch necessary candidates and fields, evaluate in order, then apply the final window | Lost precision, forbidden transfer, changed error order or exceeded budget |
| Search a stored encrypted field | Restore inside an authorized boundary before comparing, with a finite candidate budget | The process cannot see plaintext or the source must enforce that predicate |
| Encrypt a value at rest | Use one storage transform if every promised write path and copy is covered | A bulk importer or another writer can bypass the claimed protection |
| Publish committed changes | A durable outbox written in the same commit can feed a polling relay | Polling current rows cannot reconstruct intermediate commits, deletions or unrelated writers |
| Traverse stores | Batch a bounded set of permitted keys when independently timed reads suffice | The caller needs one instant of truth or atomic effects across unrelated stores |

Koan's [read planner](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/Reads/ReadPlan.cs#L170) distinguishes pinned filters, other predicates, sort, seek and final windows. The whole-input path explains why a page of ten is no work bound. LinqR's [native input fixture](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/storage/linqr-store/tests/native_input.rs#L124) demonstrates early existence versus full counting. That driver starts with native candidates. It does not rescue arbitrary refused SQL. The pinned provider matrix (`50987378:docs/PROVIDERS.md`, lines 444–493) distinguishes missing operations from already lost values. Its cross-source [local execution](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/PROVIDERS.md?plain=1#L370) limits transfers without creating a common snapshot.

Expose what moved, why, candidate and byte limits, deadline, peak working set and terminal outcome to an authorized operator. Bound fan-out separately. A complete response must wait for success, including an overflow probe. A fallible stream may deliver a prefix if the consumer has explicitly accepted that contract. A prefix cannot establish absence.

**Local checkout observation.** Beyond the pinned revision, I found [slot origins and source traversal](https://github.com/sylin-org/LinqR/blob/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95/core/linqr/src/ir/plan.rs#L895), [renamed and joined examples](https://github.com/sylin-org/LinqR/blob/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95/core/linqr/tests/lineage.rs#L54), a [single-source completion planner](https://github.com/sylin-org/LinqR/blob/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95/storage/linqr-store/src/driver/local/split.rs#L186) and a [stream overflow example](https://github.com/sylin-org/LinqR/blob/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95/adapters/linqr-sqlite/tests/local.rs#L212). These are uncommitted observations, not a released guarantee. A self-join still has two distinct roles for the same schema and field. A stream can emit a row before reporting excess candidates.

### 3. One relationship, several questions

```rust
#[entity]
pub struct Todo {
    pub user: Id<User>,
    pub category: Option<Id<Category>>,
}

#[view(Todo)]
pub struct TodoCard {
    #[select(user.name)]
    pub owner: String,
}

let nearby = todo.relatives().await?;
```

Use the field as the role. Two references to the same person remain distinct. Optionality permits no parent. It says nothing about reverse uniqueness, ownership or deletion. A unique reference gives at most one child. An ordinary reference gives many. A many-to-many association has two roles and may have its own business state. Resolve the actual key mapping and inverse at module binding. Require a choice only for genuine ambiguity.

Koan's [task graph](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/fundamentals/TaskGraph/Todo.cs#L32), [single-root loader](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/EntityModelExtensions.cs#L711), [collection and stream extensions](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Extensions/RelationshipExtensions.cs#L14) and [batch loader](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Relationships/RelationshipGraphLoader.cs#L15) suggest one vocabulary. The timing and authority differ.

- A relationship predicate decides membership **before** paging. Use existence for “any matching child” so two matches never duplicate the root. Scope both sides. A projected path needs defined missing-value semantics. A watch depends on changes to the parent even when no todo changes.
- Load relatives **after** choosing roots. Batch per edge, preserve root order and duplicates, and use bounded batches with cancellation for streams. Application code operates within its chosen scope. HTTP and MCP each need an intentional exposure decision.
- Koan's [governed expansion](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Endpoints/GovernedRelationshipExpander.cs#L54) reapplies target visibility. Its [test](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Web/Koan.Web.WellKnown.Tests/RelationshipExpansionGateSpec.cs#L25) holds the root visible while a child disappears. A null-versus-omitted distinction assumes the reference itself is visible. Suppress that distinction when the edge is private. Apply field answers, finite depth, total fan-out and response size across the request.
- For deletion, default to `Restrict`. Choose `Cascade` or nullable `SetNull` deliberately. Discover affected records under write authority, including children invisible to the caller. Close the race with concurrent insertions. Resolve overlapping paths once, check final invariants and commit net reactions with the changes. Rollback emits nothing. Refuse an atomic claim across independent stores.

### 4. Defaults that survive deployment

Koan's [environment gate](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/KoanEnvGate.cs#L206) distinguishes consent from development-only behavior. Its [classification module](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Classification/Initialization/ClassificationModule.cs#L19) separates local key custody from a missing transform. Its [test auth module](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Connectors/Web/Auth/Test/Initialization/TestAuthModule.cs#L26) can describe a login tool while the [gate](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Connectors/Web/Auth/Test/Infrastructure/TestProviderGate.cs#L18) removes controllers. The [integration test](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Auth/Koan.Web.Auth.Integration.Tests/TestProviderGateSpec.cs#L17) asks whether routes and offers are actually absent.

Keep a conservative hop bound in production. Let an operator explicitly elect a suitable local service where that deployment can support it. Remove identity simulators outside development even when installed. A public application need not buy an identity provider. An exposed operation requiring authenticated identity needs a real binding or must remain unavailable. Never promote development identities or queued simulator effects just by changing the environment name.

Give a tunable behavior one stable name, typed units, owner, default, allowed range, override scope, precedence and remedy. Generate reference material from the same declaration. Show which setting won and where, which implementation was selected, and what the deployed operation could actually do. Koan separates [configuration lookup](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Configuration.cs#L97) from [redacted reporting](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Provenance/ProvenanceModuleWriter.cs#L103). Preserve that separation. Do not turn every internal choice into a permanent setting.

### 5. The month-six test

A renewal is due on Friday. A Thursday deployment renames a field and changes the grace period. On Friday the owner loses access. An old worker retries a payment after a timeout. No entity write moved the calendar. Who should still be charged, told or shown what?

I would design this journey before adding capabilities. Separate what was agreed when the obligation arose, what must still be allowed when it executes, and what the outside world has already done. A reproducible old decision can coexist with a newly forbidden disclosure. A lost acknowledgement leaves an unknown effect. Neither retrying a command nor replaying today's query answers all three questions.

The author needs ordinary business language for due dates, amendments, cancellation and uncertainty. The framework owes durable wake-ups, version-aware interpretation, reconciliation, and useful reasons for refusal or delay. A field rename that strands a live obligation should be explained at the declaration and affected consumer, before release. The most important missing dimension is time across deployments.

## Pass 2. What I would keep, change and defer

I compared the [sixth-law review](kor-sixth-law-review.md), [LinqR brief](linqr-capability-elevation-and-note-lineage-prompt.md) and [meta-framework synthesis](kor-meta-framework-capabilities-and-lifecycle.md) with the [amended Revision 8 ledger](../../architecture/decisions.md#6-revision-8-decision-ledger). The recommendations below leave that ledger unchanged.

**Keep the model. Drop the universal fallback ladder. Design the lifetime of a business commitment next.**

The strongest test of this meta-framework is what happens when somebody installs a new capability a year from now. A reporting contributor should be able to discover the existing renewal rule and its dependencies. Installing it should change no disclosure, eligibility decision, queued work or published schema. An author can then ask a genuinely new question with that rule. That is [availability, activation and permission](../../../VISION.md#why-a-meta-framework) applied in both directions. The same test works when removing a contributor. If something still depends on it, name the affected operation and the promise it would lose.

| First impression | What the proposals changed |
| --- | --- |
| Carry the origin and decide at the boundary. | The sixth-law example settles the exact order. Construct the permitted answer first. Let the author edit it. Preserve that answer across codecs of the same publication. |
| Prefer the cheapest eligible execution. | The host may deliberately choose custody, locality or stable costs over speed. Eligibility comes first. Honor explicit routing, then optimize within the remaining freedom. |
| Typed relationships enable traversal. | They also make accidental expansion easy. Adding a child must not silently widen an existing `with=all` response. |
| Show the winning setting. | Show deliberate choices equal to today's default too. They determine what happens on upgrade. |
| Investigate time across deployments. | Start with the difference between a queued intention and a completed external effect. It determines which history needs preserving, even for applications without a workflow engine. |

### 1. Let notes describe facts and let the publication settle its answer

The [directory example](kor-sixth-law-review.md#smallest-convincing-rust-example) is persuasive because of one ordinary assignment.

```rust
answer.phone = branch.reception.clone();
```

The author should be able to write that even if the numbers happen to be equal. Initialize permitted defaults first. Pass the author an ordinary writable representation alongside the authorized source inputs. Serialize the result directly. Keep independent tools, logs and model inputs independent. Generated debug formatting can redact by convention. Do not try to police explicit Rust logging. Retain ADR-003's deprecation.

Use an existing view when it already describes the entire answer. A generated output shape pays for itself when the author wants a mutable copy with defaults. There is no need to generate a second public model for every entity, hydrate every field for a fixed projection, maintain dirty bits or infer intent from matching bytes. If the author asks for `&Customer`, budget for that read. A hook taking a whole entity cannot simultaneously promise that the omitted source columns were never read.

For a numeric salary, a hidden value is neither zero nor a string. A structurally smaller view is the cleanest default for a fixed audience. Use an optional output when absence has the intended meaning. If a required value has no valid default, let the author construct that view directly. Requiring an already-valid intermediate `Answer` before the author can supply the only valid value would defeat law six. Do not conflate redaction with a genuinely unknown salary when the contract distinguishes them.

**Narrow “lossless lineage” to facts that can actually be recovered.**

| Case | What KoR can know | Limit on the inference |
| --- | --- | --- |
| `Customer.phone` forwarded as `contact` | The bound slot points to a specific source leaf. | Another query can populate the same struct from a public number. Never stamp one query's origin onto the reusable output type. |
| Employee and manager phones in a self-join | Both have the same schema and field. The relation occurrence distinguishes the roles. | [Source leaf lookup](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/join/tree.rs#L219) alone cannot select the right audience or row authority. |
| Filtered count, group key or derived text | The plan can expose uses and dependencies, sometimes with no projected source slot. | An empty list of value sources says nothing about membership. A calculation neither automatically clears nor universally inherits every input's notes. |
| Optional embedded draft or array | A contributor can define how its hints apply to paths and elements. | [Field lowering](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr-macros/src/derive/struct_derive.rs#L326) requires one leaf for field notes and assigns the slice. An outer wrapper can replace inner hints. A collection-level limit need not apply to each element. |
| Stored outbox event or free-form prompt | A declared payload or prompt binding can preserve selected facts. | A process-local schema address and column ordinal cannot identify a historical payload after a deployment. An arbitrary formatted string has no recoverable dataflow proof. |

A field protected in storage may be displayed by an authorized publication. A retention requirement for an archive may be irrelevant to an ephemeral view. Forward origin information for the contributor to interpret. Copying every instruction onto every destination can itself violate the author's intent.

One further boundary matters. A missing optional contributor cannot explain its own absence. For an explicit storage requirement, the declaration or binding that creates the requirement must retain enough information to demand the responsible implementation even when that feature is absent. Test by removing the **last** provider. A hint is free to go unused. A chosen obligation cannot disappear with its plugin.

Keep the [caller query distinction](kor-sixth-law-review.md#technical-constraints-grounded-in-primary-source-paths). A leaf offering a masked directory should close ad hoc uses of hidden inputs by default, including inference through grouping, diagnostics, counts, order and cursors. A named exact lookup deliberately releases some membership information. Decide who can ask it independently of the default field display. [LinqR's usage categories](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/ir/plan.rs#L18) fold aggregates into projection and grouping into sorting. The [guard](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard.rs#L179) does not make every veiled projection inaccessible. Check the requested operation at publication binding and install mandatory scope independently. Do not invent a universal ban on application queries.

### 2. Share the question about capability, leave the answer with its owner

The [synthesis](kor-meta-framework-capabilities-and-lifecycle.md#the-capability-elevation-rule-across-all-pillars) makes a strong case for ordinary business rules surviving an adapter change. Its reading of [ADR-017](../../architecture/decisions.md#6-revision-8-decision-ledger) is too restrictive. The ledger already requires refusal of an **unsupported guarantee**. [The contributor guidance on unsupported work](../../../AGENTS.md#rust-boundaries) excludes silent residual filtering. An explicitly selected equivalent plan satisfies both. No relaxation of the decision is necessary.

`NativeLeaf → LocalBridge(cap) → PostureGate` mixes three questions. Where can the work run? What does that execution guarantee? Under what deployment conditions may it run? A native service can be ineligible because of locality. A local transform may be the application's first choice. Some operations need both. A simulator can exercise a client's contract without being eligible to serve real customers.

Keep a common explanation in human terms. State the requested outcome, chosen route, evidence, remaining runtime checks and remedy. Let each pillar make the decision where it has evidence. An ordinary Rust type, a transaction owner, a bound LinqR plan and a model route need no common capability interpreter.

| Candidate substitution | Equivalent for | Changes the request when |
| --- | --- | --- |
| Shared evaluator over scoped candidates | An exact read under an accepted finite budget | A capacity invariant loses its protected read set, a cursor changes order, or a predicate moves protected data across a boundary |
| Poll an atomic outbox | Delivering the declared transitions of cooperating writers | A subscriber requires every unmanaged write or intermediate occurrence. A current-row poll supplies neither. |
| Validate and repair model output | Returning a value satisfying a declared structural or domain check within cost and attempt limits | The author required provider-constrained generation, a single paid call, factual correctness or permission to invoke tools |
| Substitute local storage, cache or messaging | Contract-specific cases such as bypassing a cache used only for speed | The cache owns a lease, the blob must survive host loss, or mailbox acceptance is being counted as recipient delivery |

A bootstrap notice is useful evidence of an available strategy. It does not predict a runtime wire query, a tenant's eventual routing, the number of candidates, or whether a second store will be reachable. Bind what is fixed, check dynamic choices before their effects, and report what actually happened separately. Use the same distinction for rolling upgrades with old writers still active.

#### The LinqR handoff needs revision

**Do not execute the [targeted prompt](linqr-capability-elevation-and-note-lineage-prompt.md) unchanged.** At `50987378` it points at real gaps. In the inspected checkout substantial overlapping work already exists. Change the assignment to an evidence review and gap analysis first. Preserve the zero-dependency, strict default, value-free template, frontend parity, conformance and mutation requirements. Keep KoR policy vocabulary out of LinqR.

1. **Separate data from interpretation.** Say “no new consumer-specific interpretation.” The schema carries opaque notes but existing [guard contributors](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard.rs#L220) already understand their own namespace. The working tree at review time [retained array notes](https://github.com/sylin-org/LinqR/blob/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95/core/linqr/src/entity/schema.rs#L314) and exposed direct or derived origins on explicit slots. Verify nested wrappers, repeated uses, self-joins, grouped keys, terminal reductions and output-authored notes. Preserve the distinction between slot origin and the wider set of dependencies.
2. **State the execution scope.** The [working planner](https://github.com/sylin-org/LinqR/blob/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95/storage/linqr-store/src/driver/local/split.rs#L186) rejects multiple relations. The existing cross-source facility is separate. Keep sealed predicates native even for zero-result windows. Preserve both error directions, including a late filter that would hide an earlier checked error. Test mixed disjunctions, nullable order, ties, pagination, group boundaries and cancellation against the reference evaluator.
3. **Define the budget by consumption.** A short-circuiting existence query may finish correctly despite a million remaining rows. A full count that needs candidate `n + 1` must fail. Distinguish the extra transfer probe from admitted candidates and results. Check [partial stream delivery](https://github.com/sylin-org/LinqR/blob/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95/adapters/linqr-sqlite/tests/local.rs#L223) separately from an all-or-error page. Rows transferred do not bound remote scans, bytes or local join output.
4. **Prove actual physical decoding.** The [SQLite example](https://github.com/sylin-org/LinqR/blob/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95/adapters/linqr-sqlite/tests/local.rs#L121) restores an integer to an integer. The [decoder](https://github.com/sylin-org/LinqR/blob/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95/storage/linqr-store/src/driver/local/cursor.rs#L60) receives a field and cell. That alone does not establish physical bytes to logical text, availability of trusted row context, or the ability to decode only after admission. Require an end-to-end representation example before promising arbitrary stored transforms. Keep any storage-specific mapping with its owner.
5. **Correct the baseline.** At the pinned revision the matrix also refuses vector distance on plain PostgreSQL and exact decimal division and vector distance on MongoDB. Some “verified” cells mean correct rejection of an invalid value. The [current matrix](https://github.com/sylin-org/LinqR/blob/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95/docs/PROVIDERS.md?plain=1#L481) moved. A green matrix measures the covered cases, without proving native execution, bounded cost or multi-source equivalence.

The working files are evidence of design progress. I did not certify the new paths or run LinqR's verification suite.

### 3. Separate custody, storage, tokens and delivery

The [scoped adapter proposal](kor-meta-framework-capabilities-and-lifecycle.md#scoped-cryptographic-adapters-kor-crypto) gives the host a genuine choice over where keys live. Keep purpose and tenant routing. Defer a mandatory new pillar and a universal cryptographic profile. Storage, cursors and partner exports have different readers, recovery expectations and retirement dates. Share implementations where those responsibilities genuinely coincide.

- **Storage.** A local key can meet a requirement to encrypt data while failing a separate requirement for external custody. Clear storage cannot meet either. The table's “none for storage” is too strong. Missing custody, incompatible physical columns, plaintext secondary copies and unmanaged writers all limit coverage. Name the covered stores, archives, indexes and outbox payloads.
- **Context.** The proposed tuple of scope, entity and field describes the same context for every row in that scope. It does not establish row identity. Where record binding is promised, have the storage owner supply stable, independently known record and field identities, including lifetime where keys can be reused. Renaming a Rust field must not strand records. Associated data is authenticated and visible, so keep confidential content out of it. [RFC 5116, section 2.1](https://www.rfc-editor.org/rfc/rfc5116.html#section-2.1).
- **Envelope and lookup.** Wrapping a data key separately from the data allows some custody changes without rewriting each value. Leave post-quantum hybrid choices to a supported, interoperable provider profile. ML-KEM specifies key establishment. It does not by itself specify a hybrid storage envelope, archive recovery process or fixed per-cell overhead. Drop the byte estimate until measured with the selected format. Keep equality lookup a separate, deliberate disclosure and migration choice. [NIST FIPS 203](https://csrc.nist.gov/pubs/fips/203/final).
- **Wire.** A sealed cursor is still subject to the current caller, tenant, publication, query and expiry. A partner export needs an intended recipient and an agreed delivery protocol. HPKE base mode does not establish sender identity, and HPKE alone does not provide general replay protection. Keep sender assurance and duplicate delivery handling explicit in that protocol. [RFC 9180, section 9](https://www.rfc-editor.org/rfc/rfc9180.html#section-9) and [section 9.7.3](https://www.rfc-editor.org/rfc/rfc9180.html#section-9.7.3).
- **Cutover.** Separate changing the wrapping key from re-encrypting stored content. For the latter, a resumable scan must tolerate a concurrent edit, a retry and a rollback to an older reader. Use current-write checks so a stale maintenance copy never replaces a business edit. A physical rewrite alone should trigger no renewal, answer change or business event. Retire the old reader only when backups, archives, replicas and queued payloads have an explicit recovery or retirement decision.

These are integration requirements for existing providers. The most useful preflight question is whether a deployed reader can still open yesterday's data in the intended environment.

### 4. Bind the relationship once and keep its uses distinct

Keep the [relationship proposal](kor-meta-framework-capabilities-and-lifecycle.md?plain=1#L54) with five qualifications.

1. **Identity.** The [existing identity decision](../../architecture/decisions.md#identity-and-construction) is more precise than the new proposal. `Id<T>` names the declared key. Two explicit string keys still share a Rust type. Capture the target in the written declaration before normalization, use the field as role, and ask for an explicit role only for an ambiguous inverse or obscured target. A [Rust type alias](https://doc.rust-lang.org/reference/items/type-aliases.html) creates another name for an existing type. A historical `resolved_by` needs more than relaxed deletion if agent code BR-7 can be reassigned. Preserve the original attribution or leave it unresolved.
2. **Queries and flat views.** Asking “any open item?” differs from retrieving the items. Admit membership, ordering and projected fields independently. [LinqR currently separates full permits from join inputs](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/restricted.rs#L157). A pair of scoped inputs alone does not govern a caller's joined projection. If the root is visible but the user is hidden, `owner: String` needs an authored value, a guaranteed visible match, or a different contract. An inner join that silently removes the todo changes the question. One-to-many flattening additionally requires an explicit collection, reduction or row multiplicity.
3. **Relatives and publication.** Keep one operation for one root, a set and a stream. Promise bounded batching per edge and chunk, since stores impose parameter limits. Under SEC-0043, make `all` mean all admitted edges of *this publication*. A newly installed payroll module must not widen yesterday's employee endpoint. Apply related admission, row scope and that publication's field defaults uniformly to REST and MCP. Keep visible roots stable and avoid counts, truncation markers or different errors that announce hidden children. A genuine failure to load an authorized edge needs a declared partial-result contract or an error. Treating outages as invisible relationships would fabricate absence.
4. **Live dependencies.** A branch ID supplies a path. A bound selection of `branch.reception` tells us what can change the answer. A parameter of type `&Branch` alone cannot choose between billing and service branches. For declared dependencies wake on a branch edit, reassignment, deletion or permission change. Compare the newly settled answer with the last delivered one. Hidden edits stay silent. Opaque dependencies can still serve one-off reads. Disabling HTTP caching alone cannot give a watch reliable wake-ups.
5. **Deletion.** `Historical` describes the meaning of a link. `Restrict`, `SetNull` and `Cascade` describe an action on live links. Keep them separate. An explicit cascade reaching a child by two paths should yield one final transition. Resolve conflicting outcomes or refuse before effects. A database cascade is acceptable if every required observation and check is available inside the transaction. Mere success of the delete is insufficient. Across independent stores offer an explicit process only when the author accepts intermediate states.

The same graph can support all five uses. It cannot choose their meaning for the application.

### 5. Keep the Behavior Directory small and executable

The [directory](kor-meta-framework-capabilities-and-lifecycle.md?plain=1#L100) is valuable because an operator can ask why a specific route behaved differently today. A generated reference is useful even for a disconnected installation. The risk is creating a second framework that every contributor must learn.

- Start with genuine settings. A cap of 5,000 is a tunable limit **after** the host selects local execution. It grants no permission to transfer rows. A physical impossibility has no setting. A business decision belongs with the application.
- Keep the readable dot key. The proposed environment spelling maps both `data.relatives.max_hops` and `data.relatives_max.hops` to `KOR_DATA_RELATIVES_MAX_HOPS`. Use a reversible spelling or reject conflicting aliases. The example `jobs.on_deploy` already departs from the three-segment rule. Prefer stable names over mandatory depth.
- Explain both scope and precedence. One workable default is an explicit application choice for that binding, then environment, file, posture default and framework default within the same scope. Where the author delegates to deployment configuration, honor that choice. Name conflicts between a hard deployment constraint and an application requirement. Do not settle them by module order. Show explicit pins equal to the default in `kor explain --overrides` and distinguish them from effective differences.
- Use `#[track_caller]` for navigation. Rust specifies the location as a hint. Capture a stable module or binding name too, and withhold paths and secret values from ordinary callers. [Rust Reference on caller tracking](https://doc.rust-lang.org/reference/attributes/codegen.html#the-track_caller-attribute).
- Generate CLI help, an offline reference and optional Wiki pages from the same inventory, labeled by version and features. A public Wiki cannot describe private bindings. Return an actionable, audience-safe reason to callers. Keep deployment details in authorized diagnostics.

#### The development promise worth making

A developer should exercise the same **application decision and failure paths** on day one. The [lifecycle matrix](kor-meta-framework-capabilities-and-lifecycle.md#the-four-tier-lifecycle-matrix-and-zero-compromise-development-floors) overstates what development can establish.

| Situation | What I would promise |
| --- | --- |
| Conservative default | Runs without ceremony. Hop, result, byte and candidate limits protect different resources. Account across a whole request, including nested expansion. |
| Convenience with real backing | A host can deliberately accept a specific custody or operational tradeoff. Never let a global consent switch erase a chosen requirement. Staging with real data needs the actual data guarantees too. |
| Simulator | Elect only when eligible, with no silent substitution for a failed explicit binding. Remove routes, discovery, offers, local credentials and queued simulator effects from deployed operation. Tests may deliberately supply isolated fixtures without enabling development endpoints. |
| Missing requirement | A role check may be backed by an already verified host identity. Count satisfied operations, not installed identity providers. A required operation with no eligible route must fail clearly. |
| Impossible guarantee | No environment setting or operator consent changes the capabilities of a store or service. |

A local login can exercise role checks and issuer handling. It cannot certify an enterprise identity configuration. A mailbox can demonstrate the intended message and outbox retry. It cannot attest receipt. A local AI adapter can exercise validation, route refusal and stale-result handling without matching another model's quality. A SQLite transaction can prove local recovery without establishing multi-host contention behavior.

Have `kor preflight --posture production` distinguish confirmed bindings, missing requirements and facts still awaiting deployment or a live request. Simulate without sending mail, migrating data or contacting partners. Compare the actual deployed graph against the rehearsal, including features, providers and declared versions. Unknown posture should be conservative. A container heuristic is no substitute for explicit configuration.

### 6. Strategic opportunities worth trying to disprove

The [proposed opportunities](kor-meta-framework-capabilities-and-lifecycle.md#emergent-strategic-opportunities) have value at a narrower claim. Measure correct changes before claiming productivity. Start a rehearsal with synthetic fixtures and disabled external effects. Field hints alone cannot establish anonymity. A privacy contributor can inventory known dependencies and uncovered copies. It cannot certify the completeness of erasure across unknown writers and external systems. Brownfield auditing is immediately useful if it names which writers are outside its guarantees.

| Opportunity | What the developer writes or chooses | What KoR owns | What would disprove its value |
| --- | --- | --- | --- |
| Review a change in terms of outstanding commitments | Change only automatic renewal eligibility. Leave manual approval alone. | Show affected queued intentions, protected manual decisions, already-issued effects and unresolved cases in one permission-aware comparison. | A reviewer must still read every worker to know whether an outstanding invoice will be charged twice. |
| Gradual transfer of responsibility from a legacy system | Bind one legacy account table and one authoritative writer for renewals, initially in observation only. | Compare predictions with actual outcomes, distinguish missing history from discrepancies and expose when either system can write. | Differences cannot be attributed to versions, missing inputs or writer ownership, or both systems can send notices. |
| Operate through a regional disconnection | Approve a regional route for customer data and allow aggregate reporting outside it. | Explain which functions remain local, which queue, and which must stop. Recheck authority and reconcile pending work on reconnection. Keep Koi and S² optional. | A local renewal requires an unrelated central service or a retry silently sends data to a different region. |
| Upgrade contributors without expanding access | Install reporting, then select an existing rule, grouping and audience. | Compare published tools, fields, relationship paths, effects and defaults before activation. Expose new possibilities separately from effective access. | Installation alone widens an existing endpoint or changes delivery to current subscribers. |
| Give maintainers a small, trustworthy change review | Ask what would change if a rule moved from seven to eight. | Return one permitted distinguishing case, its affected callers, and the exact opaque boundary where proof stops. Compare human reading time and agent context, repairs and missed regressions. | The output consumes more context than inspection, or claims equivalence when a relevant path was opaque. |

### 7. The next frontier

1. **Business commitments across time and deployment.** Settle what remains binding, what is re-evaluated and how to recover uncertain outcomes.
2. **Evolution of data, outbox payloads and archives.** The first question determines which historical facts must remain readable and when they can expire.
3. **Cross-entity views and live authorization.** Resolve role-specific traversal, optionality, fan-out, consistency and invalidation together.
4. **Business refusals and next actions.** Derive the vocabulary from real cases such as ineligible, awaiting approval, outcome unknown and unavailable to this caller.
5. **A common adapter model.** Revisit only after comparing several real contracts. A shared diagnostic format may be sufficient.

**Design the first frontier next, before freezing Milestone 0.** Use the [renewal change already in the vision](../../../VISION.md#how-much-does-a-change-cost). Ask the author to express just the new business distinction.

```rust
#[entity]
impl Subscription {
    pub fn can_renew_automatically(&self) -> bool {
        self.auto_renew && !self.payment_outstanding
    }
}
```

Now take one customer through four moments. No new workflow annotation is assumed.

| Moment | What must happen |
| --- | --- |
| Thursday, before deployment | A future automatic renewal is queued. The customer also has a separate staff approval path. A due date must wake work even when no row changes. |
| Friday, after the eligibility change | The still-pending automatic request sees the new rule and stops if payment is outstanding. The manual path remains available under its own authority. No historical backfill begins. |
| The provider accepted a payment just before the change, but the reply was lost | Recover or reconcile that attempt under its original identity. A new decision cannot undo an external effect. If the outcome is unknown, expose uncertainty and withhold a second charge. |
| A later worker reads an old payload after a field rename and a permission change | Interpret the recorded intent under its original contract. Check current permission before disclosing anything. If the payload is unreadable, surface the stranded work without guessing or dropping it. |

The developer experience I would aim for is a review a maintainer could read without opening a queue inspector. Here is an illustrative rehearsal using a fixture, not output from a running tool.

```text
Change under review    Automatic renewal requires a clear balance
Example               A subscription with an outstanding payment

Automatic renewal     Previously eligible. Now ineligible.
Queued request        Recheck at execution. Skip if the balance is still outstanding.
Staff renewal         Unchanged in this example. Staff approval still required.
Payment in progress   Outcome unknown. Reconcile the existing attempt before retry.
Coverage              The partner's settlement decision is outside this application.
```

If someone pays the balance between review and execution, the queued request must see that change too. If the business instead guaranteed a price at approval, the worker must preserve that price. A single switch for “always replay” or “always re-evaluate” cannot do both.

A rule answers **who qualifies now**. A commitment records **what the application still owes**. A receipt records **what already happened**. Often the existing entity, command, due job and receipt can represent all three. Ask for a new primitive only when a business distinction remains impossible to express without repeating infrastructure code. That is where I would apply the fifth law next.
