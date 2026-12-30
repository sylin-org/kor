# Koan for Rust · Founding philosophy

*29 December 2026 · Design direction for discussion · [Independent review brief](Koan-for-Rust-specialist-prompt.md)*

> **The application declares what the framework cannot legitimately deduce. The framework assumes responsibility for everything it can.**

A developer should be able to say `ticket.save().await?` and `Ticket::needs_attention().watch().await?`. The hard part is making those statements mean exactly what the author intended, even after the application gains tenants, more providers, background workers and agents.

**The work required to change a business rule should scale with the business decision.** That includes how much code a person or agent must read, how many unrelated choices they must reconstruct and how much they must edit. A contributor may have to solve a difficult problem once so that thousands of callers can stop solving it.

| Concept | Question it answers | Example |
|---|---|---|
| Entity | What has an identity in this domain? | A support ticket |
| Rule | What qualifies? | Open, unassigned and high priority |
| Operation | What should happen? | Prepare a reply when a ticket enters the queue |
| Contribution | What behavior or constraint can other operations inherit? | Restrict every participating operation to the current tenant |

This is the proposed foundation. The Rust snippets describe the experience we want to evaluate. They have not been compiled as a framework. The design leaves room to change any spelling, macro or runtime mechanism that fails to preserve the meaning below.

## 1. What belongs in the application?

Imagine a supervisor asking for a live queue of open, unassigned tickets of priority eight or higher. Months later, the supervisor lowers the threshold to seven.

Ideally, the developer finds one named rule, changes one number, and checks who would enter the queue. A coding agent should be able to do that with the domain type, the rule, its tests and an explanation of its consumers. A tour of the database adapter, SSE hub, MCP handlers and worker registry should be unnecessary.

Now suppose the supervisor wants every newly eligible ticket to receive a draft reply. **That is a new business decision.** The application must say when the work starts and what it should produce. Turning on AI support alone gives no permission to send customer text to a model.

Use four questions to review every parameter, annotation, registration and configuration key.

1. Can the type system already establish this fact?
2. Has the author already expressed it in the operation or its result?
3. Has the host or current execution scope already decided it unambiguously?
4. Could two reasonable applications agree on everything above and still require different outcomes here?

If the last answer is yes, find the owner of that choice. It may belong to the business, an operator, a provider or a caller. Express it once at that boundary. If the answer is already known, remove the repetition.

**Terseness is a consequence.** A shorter call that hides a second possible meaning has increased the reader's work.

## 2. The application developer's experience

### One type, one rule

```rust
use koan::prelude::*;

#[derive(Entity)]
struct Ticket {
    id: i64,
    subject: String,
    description: String,
    priority: u8,
    assignee: Option<String>,
    open: bool,
}

impl Ticket {
    fn needs_attention() -> Rule<Self> {
        Self::rule(|t| t.open && t.assignee.is_none() && t.priority >= 8)
    }
}
```

The proposed `Entity` derive supplies identity and LinqR query participation. Use `id` by convention when unambiguous. Support an explicit key when needed. **Every Entity is Queryable.** A CPU reading, inventory observation or packet header can derive `Queryable` alone. Queryability grants no storage, mutation, network exposure or authority.

The predicate uses [existing LinqR syntax](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/examples/tickets/examples/rule_change.rs#L16). Evaluating `Ticket::needs_attention().matches(&ticket)?` should require no Koan host. Capture pure business conditions here. Resolve time, current authority and other changing inputs at an appropriate boundary. Never hide a mutation or model call in a predicate that can be replayed.

### Put the verb where the developer looks for it

```rust
let mut ticket = Ticket::require(42).await?;
ticket.priority = 10;
ticket.save().await?;

let changes = Ticket::needs_attention().watch().await?;
```

Keep the Active Record experience. **The entity is the subject of the sentence. The Data pillar owns execution.** It resolves the store, applies mandatory scope, validates the write, enforces declared concurrency requirements and coordinates lifecycle and change delivery. A provider owns the physical mechanics. A business method can still enforce what it means to escalate a ticket.

This separation does not make persistence free of side effects. Two consecutive saves do not establish a transaction. The application should express atomicity when the outcome depends on it.

### Context is inherited. Intent is declared. Exceptions are explicit.

Ordinary business methods should have no `cx` parameter to forward. The host establishes the appropriate scope for each request, job, tool invocation, event handler and test. A deliberate change of scope deserves visible syntax.

```rust
Data::transaction(async {
    order.save().await?;
    inventory.save().await?;
    Ok(())
}).await?;
```

This asks for one atomic operation. With a single transactional store, both saves must commit together or roll back. If the framework needs to know the participants up front to make that promise, let the caller name them. An arbitrary async block may discover a second resource too late. Never silently turn the request into two independent commits. Cross-tenant work likewise requires an authorized change of scope. Naming another tenant conveys no authority.

A rule remains reusable outside the host. An operation requiring a host should return a useful error if there is no valid scope. An explicit binding path should remain available to embedders, tests and applications using several hosts.

### Let the type, the prompt and the trigger each say one thing

```rust
#[prompt("Draft an empathetic reply. Ask for missing facts rather than inventing them.")]
struct DraftReply {
    summary: String,
    response: String,
}

#[job(on_enter = Ticket::needs_attention)]
async fn prepare_reply(ticket: &Ticket) -> Result<DraftReply> {
    ticket.description.understand().await
}
```

The prompt describes the task. The struct describes the answer. The return type can guide inference. The function chooses the text to share. The job declaration states when to prepare a draft. The host still needs an approved model route and permission to process that field. A draft remains a draft until a separate action authorizes sending it.

Two ways to use those capabilities independently might read as follows.

```rust
let draft: DraftReply = ticket.description.understand().await?;
let receipt = prepare_reply::submit(&ticket).await?;
```

The first asks for a result now. The second requests background execution. A receipt records acceptance under a stated guarantee. It cannot promise that a worker has finished. Manual submission needs its own authorization and eligibility contract.

A borrowed `&Ticket` describes the execution-time input. A durable queue must own its payload. For this workflow, propose a ticket identity, scope, trigger identity and version evidence. The worker reloads the ticket and checks authority and eligibility before inference. A workflow that must reproduce historical input would instead request a versioned snapshot.

### Reuse the rule across interfaces

```rust
app.read(Ticket::needs_attention())
    .allow("supervisor")
    .select(|t| (t.id, t.subject, t.priority))
    .http("/tickets/attention")
    .mcp("tickets_needing_attention")
    .stream();
```

This is a proposed declaration of audience, presented fields and delivery surfaces. HTTP, MCP and live delivery should reuse admission and projection decisions. A field hidden from a caller must also be considered when admitting filters, sorts, snippets and cursors. An authorized worker may have a different view. Consumer connections never create business triggers.

The common path should have one obvious spelling. A job declaration should supply its descriptor. A prompt should supply its typed inference contract. A resource declaration should tell the framework what it may expose. Authors should not have to register each of those facts again.

## 3. What exactly changes over time?

The rule tells us who qualifies. It cannot tell us what a consumer means by change. Suppose ticket 41 is assigned as ticket 42 becomes unassigned in the same revision. Both otherwise qualify.

| Consumer | Correct observation |
|---|---|
| Count dashboard | The count stays at one. No new value is needed. |
| Supervisor's queue | Ticket 41 leaves and ticket 42 enters, subject to what that supervisor may see. |
| Drafting worker | Ticket 42 may start work under the workflow's own authority. |
| Audit subscriber | Every recorded occurrence may matter, including repeats or transitions that cancel out between reads. |

For a keyed `watch()`, propose a complete authorized baseline followed by changes to visible values. A hidden edit can advance a revision silently. A lost revision requires recovery. An unavailable source cannot establish an empty queue. A change in authority requires a fresh binding and protection against stale deliveries already in flight.

For this example, `on_enter` means a transition into the **business population** after initialization. Starting a host, connecting a viewer or regaining access must not redraft the backlog. Backfill is a separate choice. A rule deployment also needs a decision about newly qualifying existing tickets. LinqR can help preview the difference between two predicates before anyone enables effects.

A refresh can recover current membership after a gap. It cannot reconstruct every intermediate entry. If the business requires an effect for every entry, demand adequate history, checkpointing and a retry strategy with stable identities. Refuse that guarantee on a snapshot-only source. Specify how duplicate attempts and concurrent edits are handled before promising delivery.

[Why these distinctions matter in LinqR](LinqR-0.4.0-design-reference.md#6-what-it-means-to-follow-an-answer) · [Review queue and revocation example](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/examples/review_queue/README.md)

## 4. The framework contributor's responsibility

Before adding public vocabulary, ask **which existing application expressions could acquire this capability through composition?** If a new provider can realize a previously declared guarantee, the ideal application diff may be empty.

| Owner | Decision it owns |
|---|---|
| Application | What qualifies, what work means, who may ask for it and which outcomes matter. |
| Host and Core | Which modules activate, how contributions combine, where scopes begin and end, and how to explain a decision. |
| Pillar | The semantics and enforcement points for Data, Jobs, AI, Storage, Cache or another capability. |
| Contributor | One independently authored capability or policy expressed through a typed contract. |
| Adapter | What a particular backend supports, how it realizes a plan and what evidence it can return. |
| LinqR | The meaning of a predicate, ordered plan, question or observation within its supported contracts. |

A package can introduce a verb, enhance an existing operation, constrain several operations or make an existing capability accessible through a new interface. An extension should be able to use the same public contribution contracts as a built-in module.

Consider a job moving from an in-memory ledger to a durable store. Its submission call can stay the same. A communication connector can then wake remote workers while the ledger remains authoritative. If the application explicitly requires restart survival, losing the durable provider must prevent activation of that workflow. A fallback is valid only within the declared contract. [Koan Jobs infrastructure choices](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Jobs/README.md?plain=1#L79)

### Example of a scope contributor

A company wants branch isolation within each tenant. The following sketch gives that decision one owner.

```rust
impl Contribute<Scopes> for Branches {
    fn contribute(&self, scopes: &mut Scopes) {
        scopes.require::<BranchId>()
            .for_entity::<Ticket>()
            .resolve(active_membership_branch);
    }
}
```

The contributor declares a required dimension, its applicability and its trusted source. Participating pillars independently implement it.

| Participant | Responsibility under the new scope |
|---|---|
| Data | Constrain reads before user ordering, paging and aggregation. Bind writes and reject cross-scope identity reuse. |
| Cache and Storage | Qualify keys, invalidation tags, object paths and listing prefixes consistently. |
| Jobs and Communication | Carry approved context across a hop and restore or revalidate it before using the payload. |
| HTTP, MCP and streams | Admit the caller, apply row and field decisions and stop stale delivery after revocation. |
| Core | Detect missing required participation and explain which operation or adapter cannot honor the scope. |

A required scope should never silently disappear because a provider lacks support. A trait can require that an adapter receive the scope. The contributor must also supply evidence that the adapter honors it.

The best regression case comes from [.NET Koan's tenancy and soft-delete specification](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Tenancy/Koan.Tenancy.Tests/TenantSoftDeleteSpec.cs#L31). Opening the recycle bin relaxes deletion visibility only. A user in a different tenant or branch still cannot read or permanently delete the row. **An exception to one rule must preserve every independent rule.**

### Compose capabilities once and explain each decision

A small host declaration might read like this. A bundle could absorb choices shared by a family of applications.

```rust
koan::app()
    .with(support)
    .with(sqlite::file("support.db"))
    .with(tenancy::required())
    .with(jobs::durable())
    .with(ai::local())
    .run().await
```

This illustrates intent. It leaves the binding mechanism, connector selection and full deployment configuration open. Separate five questions when designing composition.

1. **Available** — Which implementations are in the binary?
2. **Active** — What did this application ask the host to compose?
3. **Selected** — Which implementation won for each capability, and why?
4. **Ready** — Are the required dependencies serving?
5. **Authorized** — May this caller perform this operation on this resource now?

Compile stable contributions into reusable plans. Bind changing facts at the operation boundary. A direct dependency may signal intent, but transitive feature activation alone must never expose endpoints or broaden authority. Cargo can unify features requested by different dependencies. [Cargo feature unification](https://doc.rust-lang.org/cargo/reference/features.html#feature-unification)

Require each contributor to explain the result in terms a human and an agent can inspect. A read-only explanation for `Ticket::needs_attention` should name its consumers, source, scope requirements, exposed fields, change model, selected providers and unsupported guarantees. Explain decisions without disclosing credentials or hidden data. A developer changing the threshold should be able to discover the job that could fire as a consequence.

## 5. Let Rust shape the implementation

These are engineering questions to resolve before promising a public API.

- **Derivation.** A `Queryable` supertrait requires an implementation. The proposed `Entity` derive must arrange one, share LinqR's expansion machinery or use another coherent mechanism. Avoid duplicate implementations and retain a path for existing queryable types. [Rust derive macros](https://doc.rust-lang.org/reference/procedural-macros.html#derive-macros)
- **Query vocabulary.** LinqR's [`Rule<T>`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/ir/plan.rs#L146) is a plan. [`.all()`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec/terminals.rs#L108) and [`.count()`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/question.rs#L383) already build detached questions. The earlier sketch `rule.count().await?` therefore needs a design decision. Try a Koan execution verb such as `rule.count().run().await?` or an explicit host binding. Preserve detached questions, synchronous sources and existing LinqR clients. Check Rust's [method lookup](https://doc.rust-lang.org/reference/expressions/method-call-expr.html) and [coherence rules](https://doc.rust-lang.org/reference/items/implementations.html#orphan-rules).
- **Execution scope.** A scoped future is one candidate for the ordinary path. Define what binds when a future is created, polled, moved, spawned or cancelled. A subscription can outlive a request. A job can outlive the process. Prevent missing context from falling back to a privileged global host. Check parallel tests, nested transactions and multiple hosts. [Tokio task-local scope](https://docs.rs/tokio/latest/tokio/task/struct.LocalKey.html)
- **Effects.** Keep LinqR usable independently. The host and its pillars own acquisition, writes, transactions, dispatch, retries, AI egress, cancellation and receipts. Preserve the full question or explain why an execution route cannot serve it. A checked selection alone grants no permission to act.
- **Discoverability.** Prefer normal Rust types, methods, traits, `Option`, `Result` and `await`. A macro earns its place by eliminating repeated facts while preserving useful diagnostics, navigation and a way to inspect what it generated. Resist requiring a second language to understand ordinary Rust.

## 6. What the existing projects teach us

| Evidence | Lesson for this proposal |
|---|---|
| [LinqR design reference](LinqR-0.4.0-design-reference.md) and [eligibility example](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/examples/eligibility/README.md) | One policy can serve intake, a live feed and a database backfill. The binding and execution still depend on the source. |
| [Koi's standing rules](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/query.rs#L533) | A rule can decide which probes and publications should exist even when no human is querying the system. The host owns evidence freshness and coverage. |
| [S² inventory and actions](LinqR-Koi-S2-architecture.md) | Share sampling, keep each caller's visible state separate, and recheck the relevant facts before an effect. Some resources have actions without a row schema. |
| [.NET Koan design reference](Koan-2.0-design-reference.md) and [GardenCoop](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/GardenCoop/README.md) | Preserve the business vocabulary as modules add capabilities. Centralize integration and give each participating subsystem a place to enforce policy. |

One correction matters to the argument. .NET supports [asynchronous LINQ](https://learn.microsoft.com/en-us/dotnet/core/compatibility/core-libraries/10.0/asyncenumerable), [reactive queries](https://github.com/dotnet/reactive) and [maintained collections](https://github.com/reactivemarbles/DynamicData). The opportunity is to share inspectable meaning across rules, storage, live answers, authorized projections and work, while preserving their differences.

## 7. How we will judge the idea

The strategic hypothesis is that humans and coding agents spend less effort reconstructing infrastructure choices when business decisions have one discoverable home. AI-driven growth in Rust adoption is a hypothesis too. The value of this design should be measurable even if that market premise is wrong.

Compare a small conventional Rust application with the proposed surface under the same requirements. Start with a queue, add a second tenant, add a governed live view, introduce a drafting worker, then change the eligibility rule after all those consumers exist. Also try one Koi fact table and one S² inventory to expose assumptions peculiar to database-backed applications.

Measure files and context read, unrelated edits, time to a correct change, compiler repair cycles, diagnostic quality, build cost and behavior under failure. Include work hidden in macros, configuration and documentation. Give equal weight to the twentieth change and the first successful run. Treat a cross-tenant leak, silent loss of required events or duplicate external effect as a failed outcome regardless of code size.

Three tests should guide further design.

- **For an application developer**, can I express a new business decision once and discover every consequence of changing it?
- **For a contributor**, can my capability benefit existing operations while preserving their independent guarantees?
- **For a reviewer**, can I trace a terse expression to the rule, authority, provider, effects and evidence that justify its result?

The foundation is the commitment to those outcomes. Crate layout, runtime, registration, macro design and exact spellings remain open to review.
