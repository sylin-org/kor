# Historical ADRs and their design context

[KOR-ADR-025 · Configuration is a composable capability](configuration.md) records how an owner can present a capability through a control plane.

[KOR-ADR-024 · Rank an authorized selection by meaning](semantic-search.md) applies these decisions to independent search contributors.

[KOR-ADR-023 · Let contributors express interest in outcomes](observation.md) applies the following decisions to observation and explicit atomicity.

[KOR-ADR-019 · Compose decisions from ordinary Rust](contribution.md), [KOR-ADR-020 · Compose operations before execution](operations.md), [KOR-ADR-021 · Choose execution from the requested guarantees](execution.md) and [KOR-ADR-022 · Make effective decisions understandable and replaceable](understanding.md) govern new work alongside the founding laws. The ledger below preserves the earlier decisions in their original context.

> **Historical record.** The statuses, examples and amendments below describe decisions at the time they were written. For present design guidance use [Who decides?](ownership.md), [the founding laws](../../VISION.md#founding-laws) and [the capability graph](capability-graph.md). An old acceptance case does not authorize a feature.

[Jump to the ADR table](#6-revision-8-decision-ledger)

# KoR · Architectural constitution and decision ledger

**Revision 8 with amendments.** [Irreducible declaration](capability-families.md) applies at every layer. [Developer sovereignty](developer-sovereignty.md) governs defaults and explicit choices. [Demand-driven activation](capability-graph.md) governs when work starts and who keeps it alive. [Make intent executable](../../VISION.md#make-intent-executable-in-practice) governs the words an author has to write. [Open decisions, inherited composition](#7-ninth-law-amendment) governs how independent authors can change a choice and pass the result on. [KOR-ADR-003 is deprecated](developer-sovereignty.md#adr-003-is-deprecated). The Rust examples are proposals. The [Revision 8 findings](../study/2026-12-29-preliminary/kor-revision-8-findings.md) and [Revision 7 record](../study/2026-12-29-preliminary/kor-revision-7-record.md) preserve earlier evidence and decisions.

[Ten laws](#2-ten-founding-laws) · [Three responsibilities](#persisted-queryable-and-permitted-state) · [Read results](#reading-an-entity) · [Saving a value](#saving-a-value) · [Semantic concurrency](#semantic-concurrency-under-review) · [Decisions](#6-revision-8-decision-ledger) · [Acceptance cases](../plans/delivery.md#m0-acceptance-cases)

## 1. What an application author should experience

```rust
let mut ticket = Ticket::require(ticket_id).await?;
ticket.assignee = Some(agent.id);
ticket.stage = Stage::Assigned;
ticket.save().await?;
```

A developer can read that change in one place. The person maintaining the application should be able to change what makes an assignment valid in one place, too. If the assignee is off shift or already at capacity, the same save must fail from an HTTP handler, a background worker or an MCP tool. The author should be able to add any of those delivery mechanisms later.

[Koan](../study/2026-12-29-preliminary/Koan-2.0-design-reference.md) demonstrates the value of Active Record when the data layer owns enforcement. Rust gives us explicit I/O at `.await`, ordinary methods for domain logic, and distinct types for identities and observations. [LinqR](../study/2026-12-29-preliminary/LinqR-0.4.0-design-reference.md) gives us inspectable predicates shared across collections, stores and live sources. [Koi and S²](../study/2026-12-29-preliminary/LinqR-Koi-S2-architecture.md) illustrate how a host can apply its own authority and operational guarantees to shared queries. KoR applications can run independently of both.

Keeping the rule with the model should make it easier to change. Test this with a maintainer or coding agent. Can they find the predicate, its registered consumers and the place that enforces it without reconstructing the rule from handlers?

<a id="2-eight-founding-laws"></a>
<a id="2-nine-founding-laws"></a>
## 2. Ten founding laws
1. **Irreducible declaration.** Application authors and contributors need only state the decisions that Rust types, signatures, active scope and existing capabilities leave open. This applies recursively. Each layer supplies the defaults it can derive so the next author only has to implement what their contribution adds.
2. **Guarantee-driven composition.** The chosen operation states the promise. A transaction asks for one commit. Contributors and adapters supply the mechanisms. Validate fixed commitments at build time and check facts that depend on a call when the request arrives. Refuse unsupported promises before effects.
3. **Path-independent correctness.** Keep a rule with the operation or value it governs. Direct `.save()`, domain methods, `#[command]` calls, HTTP endpoints, MCP tools and background reactions all converge on the same invariant and scope enforcement boundary.
4. **Progressive complexity without graduation ceremony.** The framework never requires introducing an abstraction solely to satisfy framework architecture. Applications grow from field edits and `.save().await?` to domain helpers, synchronous or `async` commands and background submissions without rewriting earlier code.
5. **Architectural sufficiency.** Every responsibility belongs to the smallest layer capable of fulfilling it. Guarantees arise from types, structure, ownership and composition wherever possible. Every additional mechanism must justify the responsibility it introduces.
6. **Developer sovereignty.** Conventions fill the gaps left by developer intent. They never supersede it. The application author decides what the application does. KoR supplies defaults, explains their effects and honors the guarantees the author has chosen.
7. **Demand-driven activation.** Declaration is inexpensive. Consumption creates demand. Demand determines activation. Ownership determines lifetime.
8. **Make intent executable.** Start with the Rust a person or coding agent would write from the purpose alone. Use their vocabulary. Inherit choices they leave open. Each extra word should express a decision, clarify an effect or carry meaning that Rust requires. Apply this test to applications, contributors, families and adapters.
9. **Open decisions, inherited composition.** Give each decision that admits legitimate variation a natural owner, a useful default and a public way for independent contributors to participate. A capability that uses another inherits the choices that apply to that use. With no contributions, the ordinary operation stands on its own.
10. **Operational competence and honest failure.** Make ordinary work succeed under normal operating conditions. Honor the promises of the operation the developer chose. On failure, contain the consequences, explain the cause and distinguish a known outcome from an uncertain one. Require no extra declarations to predict hypothetical failures.

Apply the [first law](../../VISION.md#irreducible-declaration-in-practice) at each handoff. What can the next author omit? What machinery can KoR omit under the fifth law? Whose decision is this under the sixth? Under the [seventh](capability-graph.md), which consumer needs the work and who releases it? Under the [eighth](../../VISION.md#make-intent-executable-in-practice), could a newcomer write the call and predict its effects? Under the [ninth](#7-ninth-law-amendment), who can change the default and which consumers inherit that choice? Under the [tenth](#8-operational-competence-and-honest-failure), what happened and what can the caller safely do next? See the [foundations](../study/2026-12-29-preliminary/Koan-for-Rust-foundations.md?plain=1#L5), [original audit](../study/2026-12-29-preliminary/kor-architectural-sufficiency.md) and [sixth-law audit](developer-sovereignty.md).

### How the eighth law applies to a decision

Write both sides of the contract. The author says “save this edit” with `ticket.save().await?`. The receiver tells us whether the author created a value or loaded one. A detached save creates. A tracked save checks the observation the edit came from. A replacement needs the deliberate verb `upsert`. The same spelling for the first two cases earns its place only if the type, examples and conflict diagnostics let the author anticipate that difference.
Carry the distinction through [every entry point](../plans/delivery.md#what-each-author-should-be-able-to-say). A shorter spelling must preserve authority, recovery, ordering and the scope that owns work. Use the [first-use review](../study/2026-12-31-intent/README.md) to challenge the public language of an existing decision. Its proposed calls remain experiments. The [Revision 8 ledger](#6-revision-8-decision-ledger) still defines the guarantees.

### Persisted, queryable and permitted state

One declaration can answer three different questions. These distinctions constrain behavior. The implementation may share a value, borrow a field or produce a narrower representation wherever that is sufficient.

| Responsibility | Question | Who has the facts? |
| --- | --- | --- |
| Persisted state | What must survive the write, and is the observation still current? | Data and the adapter own the complete durable values, including protected content, plus identity, scope, lifecycle and revision. |
| Queryable state | Which expressions can this plan evaluate? | The domain and LinqR define typed fields and predicates. The provider verifies execution support. Trusted scope filters can also use private storage facts. |
| Permitted state | What may this caller do, see or infer through this operation now? | The active authority, purpose, scope, permit and selected view govern inputs, operations, outputs and diagnostics. Recheck when delivering or applying work. |

These are independent decisions. A field may be usable for a domain invariant and absent from the caller's view. A protected description may be available to an authorized inference operation while remaining inaccessible to general filtering. Being able to filter, sort or aggregate on a field can itself reveal information. Check those operations as well as the returned columns.

**The decisive example.** A worker reads ticket 43 at revision R. An authorized editor changes only its private description. The saved description must survive reload and invalidate R. The ticket still satisfies the same queue predicate, so no new entry job is due. A supervisor's unchanged `AttentionItem` produces no stream delta. The worker's old draft cannot commit. A later priority-only edit must preserve the description.

**One domain declaration.** An ordinary `#[protected]` string remains a string. The hint alone requires no private query schema or storage envelope. Use a named view for a distinct output contract. Introduce private mappings only when a real storage or type constraint requires them. [M0.1](../plans/delivery.md#m01-domain-evidence) verifies the same schema with and without this marker on both SQL adapters. Delivery contributors can use `Entity::is_protected` on a declared path independently of whether the field appears in a query. The [specialist’s SQLite probe](../study/2026-12-29-preliminary/kor-revision-7-review.md#smallest-design-we-would-ship) demonstrates one mapping.

A fourth question concerns time. Which facts must still hold for this operation to commit? Keep the existing observation guarantees while investigating [semantic concurrency](#semantic-concurrency-under-review).

## 3. A business rule as reusable application knowledge

```rust
#[entity]
impl Agent {
    /// An agent cannot exceed its capacity.
    #[must]
    fn within_capacity(&self) -> bool {
        self.tickets().query(|t| t.assigned()).count() <= self.capacity
    }
}
```

Each installed component can consume the same relationship plan. The table describes target capabilities across the roadmap. A simple application pays only for the components it uses.

| Consumer | Derived capability |
|---|---|
| Persistence | Pre-commit validation across every write pathway |
| Relationships | Reverse-dependency index (`Ticket::assignee`, `Ticket::stage`, lifecycle axes, `Agent::capacity`) |
| Concurrency | Shared parent-serialization protocol preventing relational write skew |
| Query provider | Single-query SQL violation audits across existing or imported datasets |
| Optimizer | Skip an exit check only when the invariant proves that leaving cannot violate the bound |
| Simulation (`kor::sim`) | Targeted contention scheduling against invariant boundaries |
| CLI (`kor explain`) | Human- and agent-readable causal dependency reports |
| Agent tooling (`preview`) | Preflight checks and dry-run impact receipts over MCP and HTTP |
| Deployment (`kor diff`) | Pre-deploy data and rule compatibility audits |
| Observability | Structured refusal attribution in traces and Problem responses |

## 4. Application grammar

### Identity and construction

```rust
#[entity]
pub struct Todo {
    pub title: String,
    pub done: bool,
}

#[entity]
pub struct Country {
    #[key]
    pub code: String,
    pub name: String,
}
```

When the author supplies neither an identity field nor an explicit key, `#[entity]` supplies a public `id` field backed by a nominal UUIDv7 type such as `TodoId`. Allocate its value during construction so two new entities can refer to each other before either is saved. A declared key replaces the convention. `Country` has no extra UUID. Honor the declared type and support borrowing non-`Copy` keys.

```rust
// The public spelling for references. The generated primary field uses TodoId directly.
pub type Id<T> = <T as linqr::HasKey>::Key;
```

`Id<Todo>` resolves to `TodoId`. `Id<Country>` resolves to `String`. Two explicit string keys remain interchangeable at the Rust type level. Authors can choose a domain newtype for stronger separation. A field spelled `Id<Country>` already names the relationship target. Record that fact before type normalization. A matching scalar alone implies no relationship, cascade, authority or validation rule. Use a role to distinguish multiple links to one target when needed.

Use `new!` to request a fresh conventional identity. Use an ordinary literal to supply an explicit identity or business key. A domain constructor can encapsulate either operation.

```rust
let todo = new!(Todo { title: "Ship something useful".into(), done: false });
let id = todo.id;
let mut saved = todo.save().await?;
assert_eq!(saved.id, id);
saved.done = true;
saved.save().await?;

let country = Country { code: "BR".into(), name: "Brazil".into() };
country.save().await?;
```

The declarative macro inserts one call to the same replay-aware allocator as the generated ID constructor. Preserve Rust's checks for missing fields. Reject explicit `id` and `..base` in the helper. Authors need no blanket `Default` implementation. The [construction probe](../study/2026-12-29-preliminary/kor-revision-7-findings.md#construction) tests the spelling. Replay remains an acceptance case.

### Domain roles and rules

`#[entity]`, `#[value]`, `#[view]`, `#[prompt]`, `#[event]` and `#[command]` describe roles. Generate only capabilities the role and field types support. Use ordinary Rust methods for local behavior. A model opts into inspectable predicates through its annotated implementation. `#[must]` blocks invalid writes and `#[should]` supplies diagnostics.

```rust
use kor::prelude::*;

#[value]
pub enum Stage {
    Triage,
    Assigned,
    Resolved,
}

#[entity]
pub struct Agent {
    pub name: String,
    pub on_shift: bool,
    pub capacity: u64,
}

#[prompt("Draft a reply using only the supplied description.")]
pub struct DraftReply {
    pub summary: String,
    pub response: String,
}

#[entity]
pub struct Ticket {
    pub subject: String,
    #[protected]
    pub description: String,
    pub priority: u8,
    pub stage: Stage,
    pub assignee: Option<Id<Agent>>,
    #[protected]
    pub draft: Option<DraftReply>,
}

#[entity]
impl Ticket {
    pub fn assigned(&self) -> bool {
        self.stage == Stage::Assigned
    }

    pub fn needs_attention(&self) -> bool {
        self.stage == Stage::Triage && self.priority >= 8
    }

    /// An assigned ticket must name an owner.
    #[must]
    fn assigned_has_owner(&self) -> bool {
        !self.assigned() || self.assignee.is_some()
    }
}

#[view(Ticket)]
pub struct AttentionItem {
    pub id: Id<Ticket>,
    pub subject: String,
    pub priority: u8,
}

pub fn support(module: &mut DomainModule) {
    module.entities::<(Agent, Ticket)>()
        .read(Ticket::rule(|t| t.needs_attention()))
        .allow_role(Role::Supervisor)
        .select::<AttentionItem>()
        .http()
        .mcp("Tickets awaiting supervisor triage")
        .stream(AllOrError { max_rows: 500 });
}
```

The publication calls above sketch one possible API. The [EntityController test](../plans/delivery.md#the-entitycontroller-test) specifies the author experience and keeps exposure independent of local management.

The same predicate is available on the instance and the query proxy. No generated extension trait is needed to call the predicate from a consuming crate.

```rust
let urgent = ticket.needs_attention();
let count = Ticket::query(|t| t.needs_attention()).count().await?;
let attention = Ticket::watch(|t| t.needs_attention());
attention.when(notify_supervisor);
```

The current scope owns the handler. An installation owns its standing reactions. A request owns its temporary ones. [The first listener](capability-graph.md#from-a-declaration-to-a-live-answer) creates demand. Publishing the supervisor queue is a separate choice. That subscriber sees `AttentionItem` and the changes to that answer, including any deliberate representation the application supplies for it.

### Reading an entity

```rust
for mut todo in Todo::query(|t| !t.done).all().await? {
    todo.done = true;
    todo.save().await?;
}
```

Each iteration is an independent guarded save. An indivisible operation covering the whole set requires its own managed transaction. A read supplies an observation, never automatic write permission.

| Managed operation | Successful result |
| --- | --- |
| `T::require(key)` | `Tracked<T>` |
| `T::find(key)` or an entity query's `.first()` | `Option<Tracked<T>>` |
| Identity-preserving entity `.all()` | `Vec<Tracked<T>>` |
| A supported page of complete entities | Tracked items and a cursor |
| `.select(...)`, aggregates, projected pages and exposed views | Plain output values without a stamp |
| A watch over an authorized view | Membership and value changes visible to that subscriber |

A managed reader must obtain the complete authorized entity and its stamp from the same consistent observation. Never attach a newer stamp after a second unguarded read. A restricted caller can request an allowed projection. Refuse a full-entity request that cannot preserve private values or respect authority. Missing fields cannot become defaults in an editable entity.

Tracking requires proof of source identity and completeness. For managed entity reads, refuse a projected terminal that would return an untracked entity. Reject `Todo::query(...).distinct().all()` at compile time. The author can request distinct values explicitly with `.select(|t| t.priority).distinct().all()` on Ticket. Scalars, supported tuples and declared views stay plain. Apply the same restriction to first, collect, saved questions, pages and watch decoders. Plain in-memory LinqR collections keep their existing behavior.

[`.distinct()`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/query/source.rs#L511) preserves the output type but changes the mode. The [managed query](../../pillars/kor-data/src/query.rs) requires `kor::Projection` for that mode. It covers scalar columns and named views. Whole entities have no automatic opt-in. Prove that bypassing a convenience terminal cannot manufacture an editable value or partial entity. Keep managed pagination unavailable until composition, cursor decoding and hydration preserve this distinction.

### How the declarations bind

- **Domain composition.** Register domain declarations and contributions independently of HTTP, MCP and other exposures. Headless saves must enforce the same checks. Refuse writes through unbound entity types. An exposed operation alone cannot establish the complete set of invariants.
- **Local validation.** [M0.2](../plans/delivery.md#m02-expression-evidence) resolves local rules on the concrete entity. Keep invariants in one annotated implementation per model. A plain entity needs no block. Data assembles `T::model_policy()?` with explicit module contributions via `Policy::and`. A capture error or conflict must survive composition. Use `rules::<T>()?` for the running host’s checks. The concrete binding uses LinqR 0.4.2’s fallible `DeclaredPolicy` when present. An entity without declarations contributes no model checks.
- **Relationships.** The parent supplies a typed key accessor on its proxy, such as `KorEntity::proxy_key`. A child crate can generate inverse navigation without assuming the parent's field is named `id`. Preserve target syntax such as `Id<Owner>` when `Owner` aliases an entity. Where an alias hides the entire reference, require explicit relationship intent to establish the link. Diagnose declared inverses with unresolved targets and disambiguate roles when required. A macro cannot recognize every unmarked scalar alias as a reference.
- **Relational validation.** Combine [field usage](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/ir/plan.rs#L1111), relationship roles, scope and lifecycle changes to find affected parents. Recheck grouped capacity counts against authoritative state. The [review](../study/2026-12-29-preliminary/kor-revision-6-review.md#2-one-key-spelling-and-cross-crate-inverse-joins-kor-adr-007-kor-adr-008) reports the required optional-reference joins on vectors and SQLite. Keep provider-specific checks for other plans.
- **Execution.** Keep native LinqR rules, plans and questions. Use a host-specific [execution family](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec.rs#L213) with separate bindings for ordinary and reporting delivery. The [dispatch probe](../study/2026-12-29-preliminary/kor-revision-8-findings.md#native-execution) exercised both on synthetic rows. An overlapping blanket `AsyncFamily` implementation is unnecessary. Verify actual store hydration, saved-question composition and watch refreshes independently.
- **Projection.** Resolve named fields and optional paths against the typed proxy. Check caller-supplied filters, sorts and selections under the effective permit. Apply mandatory row scope before ordering, limiting or aggregation. A [column check](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/permit.rs#L318) alone leaves out the [sealed row filter](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/restricted.rs#L157). A mask in the response grants no right to query the original.

### Sensitive inputs and outputs

[KOR-ADR-003 is deprecated](developer-sovereignty.md#adr-003-is-deprecated). `#[protected]` describes a field to interested contributors. It does not change the Rust type, available methods, storage representation or application’s right to read, assign, query and save it. The framework can explain the classification. Each entry point owns its automatic behavior.

For an admitted resource with a published phone field, generated REST output shows the value to a caller with field access and masks it otherwise. A field absent from the contract stays absent. A developer can supply a custom mask, a replacement, an omission or the original number intentionally. Use that answer exactly for the chosen audience. Leave defaults in place for untouched fields. A caller’s payload, a Rust `pub` field or automatic name matching cannot select an author override.

Resolve the choice where the application supplies the representation. The final encoder has no second masking decision. Never guess from the bytes, infer disclosure from assigning a stored value or persist a presentation mask on round-trip. Authoring the partner response changes neither the MCP tool nor the application’s logging policy unless the author deliberately shares that answer. Two incompatible explicit requirements warrant an explanation, never a silent rewrite.

A team may separately choose tenant isolation, encryption, a limited supervisor view or an approved inference route. Honor each commitment where it applies. The example worker uses an approved description and stores the draft the team requested. Its stale-input check follows from the reaction’s observation contract. No general clearance, origin tracking or mandatory restricted scalar type follows from the hint.

## 5. Execution, concurrency, reconciliation, and shared storage

```mermaid
flowchart TD
    Save["save, upsert, restore or managed command"] --> Bind["Check authority, scope and one transaction route"]
    Bind --> Begin["Protect decision reads inside one transaction on the selected store"]
    Begin --> Diff["Read original state and prepare final values"]
    Diff --> Deps["Identify affected invariants and scoped parents"]
    Deps --> Check["Serialize, recheck revisions and validate the final proposal"]
    Check -->|Refusal or preview| Abort["Rollback without publishing stamps or effects"]
    Check -->|Apply| Recon["Write accepted values and any required outbox entries, explicit events and receipt"]
    Recon --> Commit["Commit and publish observed revisions"]
    Commit -->|If watched| Stream["Recheck authority and compare each permitted projection"]
```

### Saving a value

**A save must never silently overwrite another version the caller did not observe.** The ID identifies a record. The stamp identifies the observation. Neither grants authority. One guarded commit path serves every write, including direct edits and reactions.

| Call | Atomic condition | Result |
| --- | --- | --- |
| `value.save().await?` on plain `T` | Identity absent in the authorized route and scope | Create and return `Tracked<T>`. On a known collision return a conflict and return the proposed value to the caller. Prelude exposes it as [`Refused<T>.proposal`](../../pillars/kor-data/src/record.rs#L385-L388). |
| `tracked.save().await?` on `Tracked<T>` | Same identity, route and scope, live record, matching observed revision | Commit the edit and advance the caller's stamp. Refuse stale, moved, missing or deleted records. |
| `value.upsert().await?` on plain `T` | Caller explicitly requests creation or replacement without an observation and has authority for the actual operation | Create or replace an active row. Check the stored pre-image and final proposal under the same guards. Return a tracked result. |

All three refuse a tombstone. [Deleting a tracked record](../../pillars/kor-data/README.md#delete-the-record-i-read) applies the installed retention decision. A refusal can never authorize permanent deletion. Restoring a record is a separate authorized transition. Do not infer the verb from an ID's presence, value or origin. Omit redundant `.insert()` and `.update()` aliases. Return only conflict details the caller may see.

`Tracked<T>` carries a private stamp with identity, revision, route and scope. Only a committed observation can escape. Discard provisional state on rollback. Adapters must prevent a stale stamp from ever matching a later version, including after hard deletion and reuse of the key. A store sequence is one possible implementation. Its allocation order does not define stream commit order.

[M0.4b](../plans/delivery.md#m04b-evidence) separates the refusal from the reader's next question. `save` leaves the proposed edit intact. [Compare](../../pillars/kor-data/README.md#compare-an-edit) asks for the same permitted projection of the proposal and the current occupant of its original address. A later occupant can have the same key. The old observation stays stale. The caller decides whether to start another edit.

After a stale write, evaluate the caller's current read permission before returning any details. When the row is missing, inaccessible, deleted or outside the authorized scope, return the same `Conflict::Unavailable` without existence hints, revisions or field names. Only compare permitted fields. A filtered view carries no raw storage revision by default. Even an opaque token that changes on a private edit, or a stale response to a conditional write, can reveal activity. Require authority to learn that fact before offering such a contract. Claiming what changed since load requires a baseline or history. After an uncertain commit, a duplicate key or stale stamp cannot establish who committed. Where outcome recovery is promised, persist a durable operation receipt atomically with the write.

### Scoped relationships

A live enforced reference must resolve to a live parent in the target's declared business scope at commit. This applies to creation, reassignment, upsert and restore. Independent saves require the parent to exist first. One indivisible operation can create both when its final state is valid. Serialize against competing parent deletion. Use the same rules on every writer.

Default to `Restrict` for soft or hard deletion while live enforced references would remain. Do not infer a cascade. A resolved ticket can still hold a live reference while using no capacity. A historical attribution that must survive removal of the referenced record needs explicit semantics. A tenant-scoped department and a shared country catalog have different scope bindings. Never search another tenant as a fallback.

[M0.4c](../plans/delivery.md#m04c-evidence) binds the relationship once on both SQL writers. [A required reference](../../pillars/kor-data/README.md#refer-to-a-shared-catalogue) needs no numeric limit. A count rule also checks the referenced parent even when a child no longer counts. The current trial matches scope keys by default. The [target architecture](scope-and-destinations.md) retires the Core key mechanism while preserving the relationship's integrity. A contributor can choose one unscoped parent shared by every child scope on that transaction owner. This choice changes the requirements installed on both writers. It does not change where the child is stored.

A transaction takes its owner from the first managed operation. It checks later bindings against that owner before using them. It captures the affected parents before each statement and checks their live membership and counts against the combined result before commit. A failed relationship check leaves every proposal with its author. Database constraints that run at each statement still apply.

A writer registering only `Agent` cannot conclude there are no tickets. Prefer store constraints for the guarantees they actually enforce. A physical foreign key alone cannot protect capacity or a soft deletion. Cooperating writers must establish compatibility with the active version of every applicable contract inside the protected write or through a migration barrier that excludes stale writers. A session-level check can expire. Matching names can hide different predicates. Refuse a write when compatibility cannot be established. A particular catalog layout remains an adapter choice. Only storage-enforced guarantees apply to an arbitrary writer outside KoR.

### State and transition guarantees

Capacity constrains the resulting state. Shift eligibility constrains the act of taking on a ticket. Define the effective owner as the scoped assignee of a live, assigned ticket, otherwise absent. Compare the original committed owner with the final owner once.

```rust
// Internal comparison, with both owners normalized for scope and lifecycle.
if let Some(owner) = new_owner && old_owner != new_owner {
    require_on_shift(owner)?;
}
```

Assignment, reassignment, reopening and restoration can each introduce a new active owner. Editing an unrelated field or clocking out later introduces none. Keep the actual pre-image for authorization and restore checks. A change from Sam to Jo is `Modified` on the owner value, and an exit for Sam plus an entry for Jo when membership is keyed by agent and ticket.

Serialize checks against the affected parents in the same transaction. Count the full business population even when the caller can see only part of it. Revalidate after contention. The adapter can use SQLite `BEGIN IMMEDIATE`, deterministic parent locking, a conditional guard revision or a serializable transaction as appropriate. A population read that can affect a decision, including an empty result, also needs protection. Locking returned rows alone cannot cover an empty result.

### Semantic concurrency under review

**Adopted baseline.** A tracked save matches its complete observation. A reaction committing an AI result checks the full source revision, eligibility and authority again. A managed command executes against current authoritative inputs within its transaction. A projected view has no implicit right to write or receive a storage revision. These contracts remain in force.

**Open question.** A supervisor sees ticket 43 in triage at priority 9. A customer corrects the protected description. May the supervisor still raise the priority to 10? Compare the following requirements.

| Intent | Evidence it would take |
| --- | --- |
| Apply my edit only to the complete version I read | Matching non-reused stamp, identity, route and scope. |
| Raise priority if it is 9 now and the same ticket is still eligible | Same record lifetime, current predicate and authorization checked atomically with a priority-only change. A [command using a reusable key alone](../study/2026-12-29-preliminary/kor-revision-8-findings.md#the-command-to-try-first) cannot establish the lifetime. |
| Raise priority only if nobody changed it since I looked | Evidence of intervening changes. Equal current values alone cannot distinguish 9 → 8 → 9. |

Investigate whether the second case already fits an ordinary managed command with a LinqR rule. A condition supplied by a caller cannot substitute for authorization, transition guards or final-state invariants. Apply any narrow change to authoritative current state and preserve unrelated fields. Protect population decisions, including absence, through commit. Reject unsupported guarantees. A rule's referenced fields do not establish which facts an arbitrary command relied on.

The [review brief](../study/2026-12-29-preliminary/kor-revision-8-review-prompt.md) asks whether any new surface is justified. No partial-save API, `Observed<View>`, per-field version scheme or automatic relaxation of concurrency is adopted.

### Commands and consequences

```rust
approve(&mut order, &customer, &policy)?;
approve::call(order_id, customer_id, policy_id).await?;
approve::preview(order_id, customer_id, policy_id).await?;
approve::submit(order_id, customer_id, policy_id).await?;
```

These are alternative calls. A free function works on borrowed values in memory. Managed execution owns the transaction, protects decision reads and checks the same invariants as a direct save. This example assumes a command whose effects can be rehearsed and a host with durable jobs. Preview discards the proposal. Submission records the request for later execution. Revalidate on apply. A method signature alone promises neither feature and publishes nothing.

Use the committed pre-image and final state for each decision. The store owns the revision of a changed record. [`Delta::matching`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/ir/plan.rs#L177) can compare queryable membership. Check the currently authorized selection for subscriber changes. A private edit can advance the revision even when both of those comparisons are silent. Keep explicit events separate from net membership changes.

**Watch revocation.** Check authority before refresh and again at delivery. Include authority changes among refresh signals. If a grant is revoked during a pending read, discard the pending result. On total loss of access terminate with an access refusal, without emitting synthetic row exits or reusing a cached private payload. On narrowing, deliver only a newly authorized result or reset the subscription safely. Checks belong on the execution and delivery paths, including paths that call `ExecAsync` directly.

Pin clocks and ID generation inside replayable frames. Double execution in tests can reveal divergence. Matching row diffs alone cannot prove that external effects are safe to repeat. A durable reaction snapshots an eligible row, releases locks for external work, then rechecks eligibility and revision before committing its result. Provider idempotency or reconciliation is required for claims about single external effects.

Data owns the required observations, guards and durable consequences. The [relational family](capability-families.md#what-counts-as-swappable) maps those requirements to one transaction-bound operation. The selected KoR adapter owns the connection and executes the operation, including the outbox writes. SQLite and PostgreSQL must each pass the [same cases](../plans/delivery.md#m0-acceptance-cases). No LinqR database adapter participates.

### Index advice

Use [LinqR's index advisor](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/storage/linqr-store/src/sql/advisor.rs#L369) on the bound workload, including scope and lifecycle predicates. Compare candidates against the SQL actually emitted and the provider's query plan. `kor explain` may distinguish suggested indexes from observed use. Advice grants no permission to change a schema. Keep automatic DDL out of this decision.

## 6. Revision 8 decision ledger

This ledger supersedes the [Revision 7 choices](../study/2026-12-29-preliminary/kor-revision-7-record.md#6-revision-7-decision-ledger). The [sixth-law assessment](developer-sovereignty.md#all-18-decisions) covers every ID. Seventeen remain active. KOR-ADR-003 is retained only for history. The [findings](../study/2026-12-29-preliminary/kor-revision-8-findings.md) describe earlier evidence. [Semantic concurrency](#semantic-concurrency-under-review) remains a research question under ADRs 004, 010, 011, 015 and 016. See [M0 acceptance cases](../plans/delivery.md#m0-acceptance-cases) and [provider verification](../plans/delivery.md#case-26-index-advice).

| ID | Decision | Contract | Failure to prevent |
| --- | --- | --- | --- |
| `KOR-ADR-001` | Irreducible declaration at every layer | Ordinary Rust and direct saves require no framework plumbing. Give contributors the same freedom. A [family](capability-families.md) supplies reusable behavior and tests. Its adapters implement the missing primitives and may replace defaults. Honor explicit constructors, helpers and collaborators. | Every adapter rebuilding shared machinery, a privileged first-party path or a convention displacing an authored choice. |
| `KOR-ADR-002` | Observation and entity | Maintain one domain entity. Keep [persistence, query capability and permitted answers](#persisted-queryable-and-permitted-state) distinct. A classification hint alone creates no separate type, schema or edit restriction. | Three maintained schemas, accidental publication or a display mask replacing stored data. |
| `KOR-ADR-003` | **Deprecated · Protected values and release** | [Retired under law six](developer-sovereignty.md#adr-003-is-deprecated). The former mandatory `Pii<T>` wrapper, purpose-bound release and transfer controls are no longer KoR requirements. This ID stays reserved. | Historical rationale in the [Revision 8 findings](../study/2026-12-29-preliminary/kor-revision-8-findings.md). No replacement enforcement mechanism. |
| `KOR-ADR-004` | Persistence and provenance | [Plain saves create, tracked saves match full observations, explicit upserts may replace](#saving-a-value). Read complete values and stamps together. Publish stamps at commit. Prevent reuse across lifetimes. | A torn read permitting an overwrite, a queried edit becoming an insert or an old handle overwriting a recreated record. |
| `KOR-ADR-005` | Query results | Keep LinqR questions and result dispatch. Its execution family describes answer types. KoR families map those questions to stores through [KoR-owned adapters](capability-families.md#the-linqr-boundary). Keep [complete entity reads](#reading-an-entity) tracked. Refuse projected entities and whole-entity `distinct` at compile time. Require mode-safe page decoding. | Untracked entities, implicit partial hydration or a second query algebra. |
| `KOR-ADR-006` | Execution scope | [`App` is the host and establishes one root scope](capability-graph.md#app-establishes-the-root-scope). Definitions have no app scope. Installations inherit the enclosing scope by default. Bind authority at execution. A hint cannot create a grant or a veto. The registration owner retains the listener. Share compatible observation work only. Reauthorize before refresh and delivery, hold no transaction between them, discard pending results and stop on total revocation. | Implicit root switches, scope leaks between installations, leaked registrations, late disclosure or fabricated exits. |
| `KOR-ADR-007` | Identity and construction | Synthesize a transparent nominal UUIDv7 key by default. `Id<T>` names the actual declared key. Use [`new!`](#identity-and-construction) for fresh generated IDs and ordinary literals for explicit keys. | Repeated ID plumbing, swapped generated IDs or implicit copying of an existing identity. |
| `KOR-ADR-008` | Relationships | Bind target and role once. The application decides which links require [scoped integrity](#scoped-relationships). Default live enforced links to restricted deletion. Honor explicit lifecycle choices consistently across writers with current contracts. | Inferring a cascade or a historical lifetime from the key type, incomplete checks or cross-scope links. |
| `KOR-ADR-009` | Invariant binding | [Bind concrete model rules](../plans/delivery.md#m02-expression-evidence) and host contributions independently of publication. Keep `#[must]` binding and `#[should]` advisory. A hint never creates a new invariant. Reject unbound writes. Only an absent declaration or an intentionally empty policy supplies zero local checks. | Dropping a required rule or upgrading advice into a veto. |
| `KOR-ADR-010` | Concurrency and invariant scope | Serialize affected parents and final-state checks in full business scope. Protect decision reads, including absence. Preserve complete observation checks. Investigate narrower conditions separately. | Overbooking, deletion races or confusing a true predicate now with an unchanged history. |
| `KOR-ADR-011` | Commands | Keep the plain function. Managed `call` protects decision reads and execution under current authority with serializable semantics. Offer `preview` and `submit` when selected and supportable. Revalidate intent and invariants on apply. | Turning a method into a published verb, replaying external effects or acting on stale previews by convention. |
| `KOR-ADR-012` | Replay | Use the same managed clock and ID sequence for `new!` and generated constructors. Retry repeatable work only and persist receipts when outcome recovery is promised. | Different IDs on replay or duplicate irreversible effects despite identical row diffs. |
| `KOR-ADR-013` | Atomicity | Require one actual transaction owner for indivisible work. Separate adapters may share a client. Verify participation in the same transaction before relying on atomicity. Reject incompatible fixed routes at startup and dynamic ones before writes. Use explicit workflows across stores. | Inferring atomicity from a provider name, pool or shared database. |
| `KOR-ADR-014` | Transition reconciliation | Derive [owner changes](#state-and-transition-guarantees) and job membership from original and final state even with zero listeners. Compare each active subscriber's actual answer, including any authored representation. Keep baselines separate from entries. Preserve every explicit event occurrence. | Treating storage equality, query membership and delivered equality as interchangeable, or losing a durable job when nobody is listening. |
| `KOR-ADR-015` | Reactions | Run external work outside locks. Revalidate the full observation, eligibility and authority on commit. Default deployment to future transitions. Historical processing requires an explicit request. | Committing a stale result or starting an unrequested backfill. |
| `KOR-ADR-016` | Views and conflict reporting | Return plain projections. Apply [defaults only where the author left a choice open](#sensitive-inputs-and-outputs). Keep storage revisions and hidden activity out of limited answers. Check current authority for details and return `Conflict::Unavailable` for undisclosable rows. | Re-masking an authored value, granting unrelated access or revealing private edits through tokens and errors. |
| `KOR-ADR-017` | Capability checks | Validate fixed choices during composition. Activate on [demand](capability-graph.md), including explicit startup requirements. Check dynamic facts on the actual binding. Explain the selected path. Family defaults and native overrides must meet the same contract. Refuse unmet guarantees or incomplete editable reads before effects. Keep [index advice](#index-advice) advisory. | Starting every declared source, confusing selection with readiness or permission, weakening semantics or turning advice into a veto. |
| `KOR-ADR-018` | Interchangeable relational adapters | The host selects KoR's SQLite or PostgreSQL adapter. Each binds the operation to one transaction, applies scope in SQL and reads the value and private revision together. Run the [same suite](../plans/prototype.md#p1b--swap-sqlite-and-postgresql) on both. Moving data requires an explicit verified handoff. | Provider branches in the domain, a stale value paired with a fresh stamp or an observation valid on the wrong store. |

## 7. Ninth-law amendment

This amendment applies the [founding laws](../../VISION.md#founding-laws) to the active ledger. It adopts the [open decisions contract](open-decisions.md). The [review before M0.4](../plans/delivery.md#review-before-m04) separates the requirements below from the behavior demonstrated through M0.3c. ADR-003 stays retired.

| Decisions | What the next author inherits |
| --- | --- |
| 001, 005, 017, 018 | Each owner supplies a working default. A third party can contribute a provider, a selection rule or a family implementation through the same public path. The next consumer uses the resolved capability without repeating discovery, configuration or selection. An ordinary Rust function can suffice. |
| 004, 006, 007, 013 | Presence makes an offer available. Configuration identifies usable destinations. Scope supplies the facts for this operation. Demand starts the work. A running host can learn about a new named destination without rebuilding the graph. Preserve the observed binding and transaction owner. Changing a default never moves existing records. |
| 008, 009, 010, 011, 012 | [Scope carries context](scope-and-destinations.md). Retire `ScopeKey<T>` and per-model enrollment. Contributors decide isolation and placement. A business attribute belongs on the model. Data owns partitioning. An observation protects its source revision. A [save to another partition](scope-and-destinations.md#where-the-ticket-came-from-and-where-it-goes) uses the destination's own rules. Preserve ownership and business guarantees across writers and retries. |
| 002, 014, 015, 016 | A view, watch or reaction inherits the applicable scope and membership rules. Each still has its own audience, authority and lifetime. Keep optional vocabulary with its contributor and preserve obligations the host accepted even with zero listeners. |

[Any contributor may supply scoped settings](open-decisions.md#supply-an-ordinary-setting-in-scope). A contributor that supplies none has no extra work. The consuming capability owns the meaning and default. It reads the same setting whether the value came from deployment, a session or the current operation. [Ordinary logs explain the source](open-decisions.md#where-did-this-setting-come-from) at bootstrap or when a scoped value takes effect. Keep setting provenance out of the application API.

The [adapter example](capability-families.md#who-chooses-the-destination) tests provider discovery without registration code. [Tenancy belongs to the solution](tenancy.md). Its contributor resolves the owner's control-plane data into session choices. Adding or removing it must leave the entire baseline application unchanged. Fresh standalone stores have no tenant field or implicit tenant. Existing stores retain their contracts until an explicit handoff.

## 8. Operational competence and honest failure

[Work, outcomes and cleanup](work-and-outcomes.md) applies the tenth law to the ledger. Each operation carries its own meaning. Retire `writes` and `requires_writer` as parallel application declarations. Keep real invariants at the writer and explicit readiness checks with the host. Report the limits of graph inspection.

A [temporary environment](work-and-outcomes.md#a-scope-can-finish-work) restores itself on exit. Only the transaction has outcome handlers and `finally`. A [handled error](work-and-outcomes.md#a-handled-error-belongs-to-the-application) leaves a viable transaction free to continue. Only a failure that escapes the work or prevents settlement belongs to the transaction. Preserve explicit rollback as a normal decision. Distinguish a failed callback from a failed transaction. An unknown commit stays unknown until reconciled.

[One way to ask for one commit](work-and-outcomes.md#one-way-to-ask-for-one-commit) applies to new and observed records alike. The caller owns the drafts. Data captures each proposal and the transaction decides when its revision becomes usable. A scoped edit that rolls back retains the caller’s changes and its last confirmed binding. An upfront list of future writes adds no business decision. The SQL family can still prepare both sides of an atomic partition move internally.

[Inspect the installed stack](work-and-outcomes.md#ask-the-running-application) from the existing graph. Every installation can report its health. Authors without evidence need supply nothing. Keep active checks and overall service health with contributors that understand their meaning.
