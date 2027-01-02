# KoR's vision

**The deliverable is the meta-framework.** If we delete the application that inspired a capability, what can another author still build with it? Keep the fewest moving parts that let them do that work. Each part should own a decision that would otherwise fall to every author who uses it.

## What should still be easy in three years?

KoR is a general-purpose Rust meta-framework for building applications and frameworks. A bot, an AT Protocol service and an ETL pipeline can all use a rule that recognizes a new post. The author who wrote the rule shouldn't have to anticipate any of those uses.

We want a team to be able to change a domain decision in one place. We also want someone outside that team to be able to build a useful new capability around the decision, years after the original authors have moved on.

A team can explain its renewal policy in a few sentences. Six months later, changing that policy may require tracing a customer screen, a nightly job, a partner API, a reporting query and an assistant's instructions. A coding agent can write each of those pieces quickly. The next person still has to discover which copies of the policy exist, why they differ and which ones to change.

In KoR, a method on a subscription can say who qualifies for renewal. As the application grows, the team should be able to find that method, see which jobs and screens use it and tell where the tools have gaps in their coverage.

## Five promises to application authors

1. **Start remarkably small.** Save a value, ask a question and test a rule with ordinary Rust. A local tool can stay a local tool.
2. **Grow without starting over.** Add a live feed, a second tenant or a remote worker when the business needs one. Keep the earlier domain code wherever the business meaning is unchanged.
3. **Express domain knowledge once.** Give a decision a name. Use it wherever that same decision applies. Give different promises different names, even when today's answers happen to agree.
4. **Inherit rigorous engineering.** Honor the operation the author chose. If it fails, explain which work failed, why and what is known about its outcome.
5. **Understand what you built.** A human or coding agent should be able to explain what will happen, what changed, who can observe it and where the evidence ends.

These are product promises. The [eleven founding laws](#founding-laws) guide how we design for them. The [application experience study](docs/guides/application-experience.md) proposes ways to tell whether we are succeeding.

## Why a meta-framework?

KoR has two audiences. An application author wants to express what their program does. A framework author wants to make something useful to applications they have never seen. The same person will often do both in a single afternoon.

A team can use the same accounting module in a standalone tool and inside an ERP. Each [`App` hosts its own root scope](docs/architecture/capability-graph.md#app-establishes-the-root-scope). The module definition can exist before either app. Once installed, it inherits its surroundings. Grouping modules adds structure without creating a new scope or starting any work.

A support team writes `needs_attention` once. A year later someone adds a reporting capability. That contributor has never heard of this team. The team has never written a report adapter. They should be able to select the existing rule, choose a grouping and authorize the result. Changing the rule later should identify the report among the affected consumers.

Now the reporting author wants to offer that grouped result to a scheduling contributor. The scheduler needs counts by branch. It shouldn't have to scrape a chart, rebuild the query or know how a support ticket works. A useful result from one framework can become an ordinary input to another.

The same principle works in reverse. A team that adds a rule to an application with live views, jobs and tools should be able to use it wherever it fits. Publishing a tool, contacting a customer or giving a model access to private data remains a deliberate choice. **Availability, activation and permission are separate decisions.**

The [.NET Koan experience](docs/study/2026-12-29-preliminary/Koan-2.0-design-reference.md) shows the value of Active Record backed by composable services. [LinqR](docs/study/2026-12-29-preliminary/LinqR-0.4.0-design-reference.md) lets a supported predicate keep its meaning across different sources and makes its structure available to other consumers. Rust brings ordinary functions, ownership, type checking and explicit asynchronous work. KoR should use each where it fits. A command can contain ordinary Rust that remains opaque to static analysis. Tools must report that limit.

## What a contributor should be able to do

A contributor can be an application author too. For example, a solution owner can administer membership through a small KoR application before the first customer signs in. Tenancy uses ordinary Data for its registry and supplies the resulting settings to another application. That application still calls `todo.save().await?`. [Recursive composition](docs/architecture/capability-graph.md#when-a-contributor-hosts-an-application) keeps these responsibilities separate even when both applications share a process.

[KOR-ADR-019](docs/architecture/contribution.md) applies these promises to contribution. Start with an ordinary value or function. Give independent authors a public way to supply their part of a decision, then let the receiving capability interpret it.

Imagine an image that arrives in a request, comes from a model or was saved yesterday. The author of a resize operation needs an image. They should be able to use the same operation in all three cases. A caller can take the smaller copy, keep it in a library, send it to an approved model or return it immediately.

That gives us four tests for a public capability.

1. **Use it alone.** Can a local program resize an image without starting a host, opening a database or choosing a model?
2. **Keep the result.** Can a caller inspect it, replace one step and continue? Can a second contributor use its dimensions and format without guessing or decoding it again?
3. **Build another framework.** Can an outside team combine Media, AI and Storage into Poster and offer it to Marketing using only the public operations our own crates use?
4. **Change one piece.** Can an application choose an existing image or a different library without rewriting Marketing? What still works when Poster is removed?

The [prototype epic](docs/plans/prototype.md) asks these questions before we commit to shared machinery. An ordinary Rust value may already connect two independently written crates. Sometimes a small public operation is missing. The contributor who understands that operation should own it. Moving it into KoR core needs a reason another contributor can demonstrate.

Consider someone adding sound recordings. If they can query duration and choose where the bytes live without adding audio support to KoR itself, we have a useful boundary. [Identity, ownership and placement](docs/study/value-placement.md) are different choices even when the author writes a single `.save()`.

## How much does a change cost?

Consider a late request.

> Customers with an outstanding payment must stop renewing automatically. Staff must still be able to renew them manually.

A maintainer should find the automatic renewal rule, see its consumers, change the eligibility condition and demonstrate that manual renewal still works. In this example the team wants the new rule applied even to automatic requests already queued. A human reviewer should be able to tell what happens to work already in progress.

This is our test of **context efficiency**. Measure how much knowledge a person or coding agent has to recover to make a correct change. Include the project files, prompts, generated artifacts, diagnostics, tool results and repair attempts they actually need. Track separately what an agent using the running application needs to discover and perform an authorized action.

A small diff that silently disables manual renewal fails. A convenient macro that requires reading its expansion for every routine change moves the burden elsewhere. For a contributor, count upstream edits, duplicated facts and private hooks needed to ship a new combination. The [delivery plan](docs/plans/delivery.md#milestone-6--measure-the-cost-of-change-and-assess-10-readiness) proposes a benchmark. We have no measured productivity claim yet.

<a id="eight-founding-laws"></a>
<a id="nine-founding-laws"></a>
<a id="ten-founding-laws"></a>

## Founding laws

1. **Irreducible declaration.** Application authors and contributors need only state the decisions that Rust types, signatures, active scope and existing capabilities leave open. This applies recursively. Each layer supplies the defaults it can derive so the next author only has to implement what their contribution adds.
2. **Guarantee-driven composition.** The chosen operation states the promise. A transaction asks for one commit. Contributors and adapters supply the mechanisms. Check each requirement where its owner has the facts. If a participant cannot join a transaction, explain why and roll back the unfinished work.
3. **Path-independent correctness.** Keep a rule with the operation or value it governs. For example, a persisted model's invariants apply equally to direct edits followed by `.save().await?`, domain methods, commands, HTTP endpoints, MCP tools and background reactions.
4. **Progressive complexity without graduation ceremony.** Applications never introduce an abstraction solely to satisfy framework architecture. A project can begin with plain structs and `.save().await?`, then add cross-entity invariants, commands, views, multi-tenancy, polyglot databases, and AI reactions without rewriting earlier domain code.
5. **Architectural sufficiency.** Every responsibility belongs to the smallest layer capable of fulfilling it. Guarantees arise from types, structure, ownership and composition wherever possible. Every additional mechanism must justify the responsibility it introduces.
6. **Developer sovereignty.** Conventions fill the gaps left by developer intent. They never supersede it. The application author decides what the application does. KoR supplies defaults, explains their effects and honors the guarantees the author has chosen.
7. **Demand-driven activation.** Declaration is inexpensive. Consumption creates demand. Demand determines activation. Ownership determines lifetime.
8. **Make intent executable.** Start with the Rust a person or coding agent would write from the purpose alone. Use their vocabulary. Inherit choices they leave open. Each extra word should express a decision, clarify an effect or carry meaning that Rust requires. Apply this test to applications, contributors, families and adapters.
9. **Open decisions, inherited composition.** Give each decision that admits legitimate variation a natural owner, a useful default and a public way for independent contributors to participate. A capability that uses another inherits the choices that apply to that use. With no contributions, the ordinary operation stands on its own.
10. **Operational competence and honest failure.** Make ordinary work succeed under normal operating conditions. Honor the promises of the operation the developer chose. On failure, contain the consequences, explain the cause and distinguish a known outcome from an uncertain one. Require no extra declarations to predict hypothetical failures.
11. **Minimize the distance between intent and effect.** Low cognitive load is the golden rule. A person or coding agent should be able to predict what an operation does and use what they learned in one capability to work with another. Prefer the fewest independent concepts that preserve correctness, authority and honest failure. Every extra guarantee must serve an identifiable interest. Apply this to the implementation and to every author who builds on it.

### Low cognitive load in practice

Law eight asks what the author would write. Law eleven asks what they must know to predict the result, change one decision and recover when it fails. A short call can still conceal surprising work. A longer call can be easier to understand when an extra word expresses a choice the author cares about.

For example, `.take(10)` means up to ten. If a search result becomes private, the author expects it to stay private. They have given no instruction to keep searching until ten results survive, or to fail because a record outside the top ten changed.

For each proposed mechanism, ask who asked for its effect, whose interest it protects and what would surprise that person if it disappeared. Try existing capabilities. Count the new concepts, repeated decisions and exceptional cases each author must learn. Make the common path predictable and give stronger guarantees to the owner who needs them.

### Operational competence and honest failure in practice

A shop can render a proof without opening a catalog. When someone asks to save the original, the operation either saves it or tells them what went wrong. The author writes no second declaration predicting the write. When two saves belong in a transaction, an error escaping the body calls for rollback of their database effects. A lost commit reply must never be reported as a confirmed rollback.

[Work, outcomes and cleanup](docs/architecture/work-and-outcomes.md) applies this law to contributor health, optional handlers and finalization across scopes.

### Open decisions in practice

A developer writes `todo.save().await?`. A database contributor can supply the default destination. Partitioning can change the collection name. A solution owner can [offer that application to several customers](docs/architecture/tenancy.md) with shared or dedicated resources. The Tenancy contributor connects the owner's control plane to each session. The entire application stays unchanged, from its Cargo manifest and startup to its entities, endpoints and jobs.

A [control plane](docs/architecture/configuration.md) can present an orthogonal view of a capability’s configuration. The owner sees a subscription plan. Data sees a store. The same store can come from deployment settings or the scope of a job. Remove the contributor and the original settings are still there. No records move.

[Any contributor can supply a setting](docs/architecture/open-decisions.md#supply-an-ordinary-setting-in-scope) for the work it handles. Most never need to. Even in a single-user application, a CQRS contributor can select a read model for a query and a load balancer can choose one of its endpoints. Data reads the resulting connection setting. The query stays the same.

[Scope carries context](docs/architecture/scope-and-destinations.md). A team can filter tickets by the signed-in user's branch. A solution can isolate customers through a contributor. The first is an ordinary domain query. The second requires no application changes. Neither requires the author to register a scope key for a model.

A developer who wants to move a ticket to the archive should be able to ask for a move. The framework author can compose it from destination selection, save and removal. Both the short expression and the ability to build it matter.

Now History wants to keep the previous version. Its author should be able to choose an archive partition and inherit the same customer's placement and restrictions. If History has to recognize MongoDB, look up a tenant or copy the naming rules, the framework has left a decision in the wrong hands.

Try the reverse. Remove History and its work disappears. Remove Tenancy from a fresh application and there is no tenant field, lookup or synthetic tenant. The [requirements for contributors](docs/architecture/open-decisions.md) describe how to test this, including what must happen to data that already exists. The [review through M0.3c](docs/plans/delivery.md#review-before-m04) records where Prelude still falls short.

### Make intent executable in practice

> Keep the artwork. I still want to try another headline.

Given a mutable [poster](poc/0/poster/README.md) and a running application with an artwork catalog, a caller can write this today.

```rust
let work = poster.artwork.save().await?;
poster.title = "Night Market".into();
let print = poster.render().await?;
```

Read it back. Which thing now has a catalog entry? Can I still use the poster? A new artwork has its own identity. The poster remains editable in memory. Keeping the composition would be a separate decision, `poster.save().await?`. A short call that leads a reader to predict the wrong write fails this test.

The first law asks what the author can leave out. The fifth asks what KoR can leave out. **The eighth asks whether the words left on the page say what the author meant.** A Rust function like `thumbnail(&image, 320)?` can already be the right answer. Keep ownership, asynchronous work and recoverable errors legible. Spend a word on a different promise, such as refusing a duplicate or keeping every occurrence.

Before showing an API, ask a newcomer to write the Rust they expect. Give a coding agent the same request. Then give each the working call and ask what it reads, writes or starts, who owns the result and what survives failure. Compare their answers with a public example. Repeat with one changed decision and with the next contributor as the caller. See the [first-use review](docs/study/2026-12-31-intent/README.md) and [development sequence](docs/plans/prototype.md#p71-write-the-first-attempt).

### Demand-driven activation in practice

A team can offer several ways to watch a feed without opening it. With [KoR's `watch` feature](core/kor/README.md#watch-a-changing-answer), a bot can listen for posts that first appear among mentions from people it follows.

```rust
let mentions = posts.watch(|p| p.mentions_me);
let familiar = mentions.watch(|p| p.author_followed);

familiar.when(notify_me);
```

The watches describe a question. `when` describes a reaction. The [scope that declares the reaction](core/kor/README.md#who-owns-the-reaction) owns it, even when a different module supplies the question. A reaction can add `.otherwise(remove_notification)` to withdraw the last matching value when a post leaves the answer. KoR buffers changes during assembly. A second reaction can share compatible work. When the last owner leaves, KoR releases the resources held solely for that observation.

**The running scope is the natural owner of work.** A helper can return while its reaction stays active. The surrounding call, task or installation determines when it ends. A captured scope can pass along facts without extending anyone's lifetime. A contributor can give a synchronous guard to that same owner with [`Scope::keep`](core/kor/README.md#let-the-scope-keep-a-guard). Explicit handles remain available when the author needs a different lifetime.

The same law applies to a file, a connection or a background task. An explicit instruction to start at boot creates demand. A durable reaction has an owner even while every worker is offline. See the [capability graph](docs/architecture/capability-graph.md) for how this works across modules.

### Irreducible declaration in practice

**Design the public API around the author's intent.** Write down what the author wants to do or learn. Write the Rust expression that says it. Then choose the smallest mechanism that can honor it. Apply this test to applications, contributors and KoR's own diagnostics.

Ask what a developer changes when adding a capability. If they have already chosen a contributor in Cargo, what new decision would another line in `main.rs` express? The [launcher](core/kor/README.md#start-an-application) lets an application opt into that convention once. A host can also choose its modules directly. In either case, the author can see what loaded and why.

Apply the same test to the contributor. An ordinary function can offer a capability. A single type can supply several roles that share state. A name and description are optional data. The author who has nothing to say about health or startup should have nothing to implement for either.

An author who asks “who needs a ledger?” can write `app.of::<Ledger>().consumers()`. An author considering a change can ask `app.if_removed("storage")?.viable()`. Neither question requires reconstructing a dependency graph. The answers remain available for more precise questions through LinqR.

One decision can cover several declarations. In `Module::new().locals([media(), storage(), ai()])` the author chooses the same visibility for three modules. Grouping them adds no installation, scope or lifetime.

An application author asks for a unique customer email. Data knows what counts as a duplicate in that application. The relational family can map the field to a column, contribute a default index name and plan the constraint. The adapter uses the name resolved by the framework. The authors of the SQLite and PostgreSQL adapters inherit the same defaults and tests. The shop can choose either database without changing what counts as a duplicate.

That family has the same right to reuse Data as the adapter has to reuse the family. A team introducing a new family can use the public contracts we use. At each step, the author can replace a convention while preserving the commitments of the operation.

**The cognitive burden of contributing to KoR should be proportional to the novelty of the contribution.** The [prototype](docs/plans/prototype.md) tests this by recording what the next author has to learn, repeat or change upstream.

### Architectural sufficiency in practice

The first law asks what each author can omit. The fifth asks what KoR itself can omit. Before proposing another mechanism, name the concrete failure it prevents. Look for the type, component or existing combination that already has the facts to prevent it.

A text editor might ask to save only if the document still has the author's expected last-edit ID. A counter might ask to increment the value in the database. A personal notebook might simply save the current page. Each request has a different meaning. [Start with the choice the author made](docs/architecture/ownership.md), then find the smallest operation that honors it.

Keep the core small enough that a new storage engine, delivery surface or contributor can be added without teaching it the business of that component. Count application repetition, generated code and the burden on future contributors alongside the size of the core.

### Developer sovereignty in practice

A developer marks a customer's phone number as sensitive. They still own an ordinary Rust value.

```rust
#[entity]
pub struct Customer {
    pub name: String,
    #[protected]
    pub phone: String,
}
```

In a generated REST response, a caller entitled to see the number gets it. A caller allowed to read the resource but lacking phone access gets a mask by default. For a partner directory, the developer wants something more helpful.

```rust
answer.phone = "Call the branch office".into();
```

That is the final value for this field in this answer. The author can also supply a custom mask or deliberately show the number in a customer profile. No exemption attribute is needed. A later serializer leaves the choice intact. Other fields and other audiences keep their own conventions.

`#[protected]` gives a hint to contributors such as REST, MCP and logging. It leaves the author free to normalize, assign and save the field. A remote caller cannot make an application decision by sending a payload. The application can separately allow a caller to replace a number without seeing its old value.

The distinction applies throughout KoR. An explicit key wins over generated identity. An explicit transaction guarantee still binds every participating writer. If two actual commitments conflict, explain the conflict where it occurs and let the author decide. Never make a developer opt out of a restriction that KoR inferred from a hint.

The first law asks what the author can omit. The fifth asks what the framework can omit. **The sixth asks who gets to decide.** See the [review of all 18 architectural decisions](docs/architecture/developer-sovereignty.md).

## One declaration, distinct owners

| Responsibility | Where it belongs |
| --- | --- |
| What a customer qualifies for, which changes are legal and what should follow | Application authors express domain facts, methods, invariants, commands and intended consequences. |
| Which operations a type supports and who can own or borrow a value | Rust. Preserve ordinary compiler diagnostics and testable functions. |
| What a supported question means | LinqR provides typed expressions, plans, evaluation and bounded verification. |
| How declarations and contributions meet | KoR supplies composition. Each `App` establishes a root scope. An installation inherits the enclosing scope unless a narrower one is chosen. |
| What persistence, jobs, streaming, web delivery or AI mean | Each pillar owns its operations and the guarantees they require. |
| How tenancy, identity or classification applies across capabilities | Contributors supply facts. Each affected pillar applies its own defaults where the author left a choice open and honors the application's explicit commitments. |
| What implementations of one kind can share | A [capability family](docs/architecture/capability-families.md) supplies conventions, reusable behavior and conformance tests for its members. |
| What depends on a particular provider | An adapter supplies the remaining operations and any native overrides. One provider can have independent adapters for different families. |
| Which capabilities are active here, for this caller and purpose | The host assembles modules and providers. Operations and delivery boundaries check current authority. |

[Who decides?](docs/architecture/ownership.md) applies these boundaries to a save, an index, an image and a subscription. The [capability graph](docs/architecture/capability-graph.md) follows the decisions across modules.

## What belongs to the wider Sylin stack?

A small installation should be able to run with a local store and no dependency on Koi or S². Where a deployment chooses to participate in the wider Sylin ecosystem, the same business decisions can travel with it.

- **LinqR** expresses and compares rules, routes matching events and tracks changes to answers. KoR can use it to inspect its own capabilities before an application adds Data.
- **Koi** supplies discovery and identity. A host can discover a service offering a capability.
- **S²** supplies host observations and operational actions. Running processes and reachable services are different facts.
- **KoR** composes modules and binds operations to the capabilities the application has chosen and is allowed to use.

For example, discovering a local inference service can give a deployment another place to draft replies. The application still controls which data may leave the process, which provider may receive it and who may see the result. If the service disappears, ordinary ticket handling should continue. Work that requires an approved model must report its actual status.

KoR can know about LinqR. LinqR should never need to know what a KoR ticket is. The same dependency direction applies to optional integrations. See [the sibling study](docs/study/2026-12-29-preliminary/LinqR-Koi-S2-architecture.md) and the [planned integration](docs/plans/delivery.md#milestone-5--add-identity-storage-and-optional-integrations).

## Prelude

`KoR:Prelude` is the pre-1.0 design and engineering period. The [foundation epic](docs/plans/foundation.md) begins with [one definition in two independent hosts](docs/plans/f0-root-scope.md). Use KoR's own capabilities to exercise composition, observation and lifetime before introducing any pillar. [PoC 0](docs/plans/prototype.md) then challenges those choices with independent frameworks. [Milestone 0](docs/plans/delivery.md#m0-acceptance-cases) includes the last assignment slot in the same support application on SQLite and PostgreSQL. The [roadmap](docs/plans/delivery.md) extends through Milestone 6 and the proposed 1.0 release.

During Prelude we can replace a flawed design across the workspace and remove the old path in the same change. Every pillar and adapter must have conformance tests that detect a deliberately broken implementation. Documentation must distinguish a proposal, a verified experiment and a shipped capability.

## Non-goals

- A second language for ordinary business logic. Keep Rust usable directly. Keep raw SQL and untyped escape hatches out of inspectable domain rules.
- Silent changes of meaning. Refuse unsupported execution, including a query that would require an undeclared client-side fallback.
- Implied atomicity across independent stores. Use a single transaction owner for indivisible work and explicit workflows across stores.
- Hidden registration or implicit publication. Let the host choose direct dependencies by convention or compose modules explicitly. Keep `#![forbid(unsafe_code)]` across framework crates and avoid global constructors. Loading a module grants no access to its operations.
