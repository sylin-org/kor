# KoR's vision

## What should still be easy in three years?

KoR is a Rust-native meta-framework for business applications. We want a team to be able to change one business decision in one place. We also want someone outside that team to be able to build a useful new capability around the decision, years after the original authors have moved on.

A team can explain its renewal policy in a few sentences. Six months later, changing that policy may require tracing a customer screen, a nightly job, a partner API, a reporting query and an assistant's instructions. A coding agent can write each of those pieces quickly. The next person still has to discover which copies of the policy exist, why they differ and which ones to change.

In KoR, a method on a subscription can say who qualifies for renewal. As the application grows, the team should be able to find that method, see which jobs and screens use it and tell where the tools have gaps in their coverage.

## Five promises to application authors

1. **Start remarkably small.** Save a value, ask a question and test a rule with ordinary Rust. A local tool can stay a local tool.
2. **Grow without starting over.** Add a live feed, a second tenant or a remote worker when the business needs one. Keep the earlier domain code wherever the business meaning is unchanged.
3. **Express business knowledge once.** Give a decision a name. Use it wherever that same decision applies. Give different promises different names, even when today's answers happen to agree.
4. **Inherit rigorous engineering.** A simple call should carry the guarantees the application depends on. If the chosen environment cannot deliver one, learn which operation is affected and how to resolve it before the effect occurs.
5. **Understand what you built.** A human or coding agent should be able to explain what will happen, what changed, who can observe it and where the evidence ends.

These are product promises. The [six founding laws](#six-founding-laws) guide how we design for them. The [application experience study](docs/guides/application-experience.md) proposes ways to tell whether we are succeeding.

## Why a meta-framework?

KoR has two audiences. An application author wants to express what the business does. A framework author wants to make something useful to applications they have never seen. The same person will often do both in a single afternoon.

A support team writes `needs_attention` once. A year later someone adds a reporting capability. That contributor has never heard of this team. The team has never written a report adapter. They should be able to select the existing rule, choose a grouping and authorize the result. Changing the rule later should identify the report among the affected consumers.

Now the reporting author wants to offer that grouped result to a scheduling contributor. The scheduler needs counts by branch. It shouldn't have to scrape a chart, rebuild the query or know how a support ticket works. A useful result from one framework can become an ordinary input to another.

The same principle works in reverse. A team that adds a rule to an application with live views, jobs and tools should be able to use it wherever it fits. Publishing a tool, contacting a customer or giving a model access to private data remains a deliberate choice. **Availability, activation and permission are separate decisions.**

The [.NET Koan experience](docs/study/2026-12-29-preliminary/Koan-2.0-design-reference.md) shows the value of Active Record backed by composable services. [LinqR](docs/study/2026-12-29-preliminary/LinqR-0.4.0-design-reference.md) lets a supported predicate keep its meaning across different sources and makes its structure available to other consumers. Rust brings ordinary functions, ownership, type checking and explicit asynchronous work. KoR should use each where it fits. A command can contain ordinary Rust that remains opaque to static analysis. Tools must report that limit.

## What a contributor should be able to do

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

A maintainer should find the automatic renewal rule, see its consumers, change the eligibility condition and demonstrate that manual renewal still works. A queued automatic request must honor the new decision when it runs. A human reviewer should be able to tell what happens to work already in progress.

This is our test of **context efficiency**. Measure how much knowledge a person or coding agent has to recover to make a correct change. Include the project files, prompts, generated artifacts, diagnostics, tool results and repair attempts they actually need. Track separately what an agent using the running application needs to discover and perform an authorized action.

A small diff that silently disables manual renewal fails. A convenient macro that requires reading its expansion for every routine change moves the burden elsewhere. For a contributor, count upstream edits, duplicated facts and private hooks needed to ship a new combination. The [delivery plan](docs/plans/delivery.md#milestone-6--measure-the-cost-of-change-and-assess-10-readiness) proposes a benchmark. We have no measured productivity claim yet.

## Six founding laws

1. **Irreducible declaration.** Application authors need only state the decisions that Rust types, method signatures and active scope leave open. KoR supplies the derivable details wherever the author leaves them to convention.
2. **Guarantee-driven composition.** Developers declare business guarantees (indivisibility, cross-entity invariant preservation, tenant isolation, durable reactions, PII locality). Contributors and adapters supply mechanisms. Check known requirements at `app.build()`. Check facts that depend on a particular call when they become available. Refuse an unsupported operation before it can take effect and explain the remedy.
3. **Path-independent correctness.** Domain invariants belong to the persisted model itself. Direct field assignment followed by `.save().await?`, domain helper methods, `#[command]` invocations, HTTP endpoints, MCP tools, and background reactions all converge on the same invariant, scope, and serialization pipeline.
4. **Progressive complexity without graduation ceremony.** Applications never introduce an abstraction solely to satisfy framework architecture. A project can begin with plain structs and `.save().await?`, then add cross-entity invariants, commands, views, multi-tenancy, polyglot databases, and AI reactions without rewriting earlier domain code.
5. **Architectural sufficiency.** Every responsibility belongs to the smallest layer capable of fulfilling it. Guarantees arise from types, structure, ownership and composition wherever possible. Every additional mechanism must justify the responsibility it introduces.
6. **Developer sovereignty.** Conventions fill the gaps left by developer intent. They never supersede it. The application author decides what the application does. KoR supplies defaults, explains their effects and honors the guarantees the author has chosen.

### Architectural sufficiency in practice

The first law asks what an application author can omit. The fifth asks what KoR itself can omit. Before proposing another mechanism, name the concrete failure it prevents. Look for the type, component or existing combination that already has the facts to prevent it.

For example, a tracked save means “apply my edit to the version I read.” A command can mean “raise the priority if this ticket still needs attention.” A worker saving a draft depends on the private description it actually read. These operations can require different evidence even on the same ticket. [The support walkthrough](docs/guides/support.md#what-if-only-the-protected-description-changes) and [independent review](docs/study/2026-12-29-preliminary/kor-revision-8-review.md) explore the distinctions.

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
| How declarations and contributions meet | KoR core supplies common contracts, module composition and execution boundaries. |
| What persistence, jobs, streaming, web delivery or AI mean | Each pillar owns its operations and the guarantees they require. |
| How tenancy, identity or classification applies across capabilities | Contributors supply facts. Each affected pillar applies its own defaults where the author left a choice open and honors the application's explicit commitments. |
| What a particular store, model or delivery provider can actually guarantee | Adapters implement and test the contract, including how to refuse unsupported work. |
| Which capabilities are active here, for this caller and purpose | The host assembles modules and providers. Operations and delivery boundaries check current authority. |

The [Revision 8 ledger](docs/architecture/decisions.md#6-revision-8-decision-ledger) applies these boundaries to the first data and execution decisions. The [capability study](docs/study/2026-12-29-preliminary/kor-capability-study.md) looks across the wider product.

## What belongs to the wider Sylin stack?

A small installation should be able to run with a local store and no dependency on Koi or S². Where a deployment chooses to participate in the wider Sylin ecosystem, the same business decisions can travel with it.

- **LinqR** expresses questions over collections, stores and live sources.
- **Koi** supplies discovery and identity. A host can discover a service offering a capability.
- **S²** supplies host observations and operational actions. Running processes and reachable services are different facts.
- **KoR** binds business operations to the capabilities the application has chosen and is allowed to use.

For example, discovering a local inference service can give a deployment another place to draft replies. The application still controls which data may leave the process, which provider may receive it and who may see the result. If the service disappears, ordinary ticket handling should continue. Work that requires an approved model must report its actual status.

KoR can know about LinqR. LinqR should never need to know what a KoR ticket is. The same dependency direction applies to optional integrations. See [the sibling study](docs/study/2026-12-29-preliminary/LinqR-Koi-S2-architecture.md) and the [planned integration](docs/plans/delivery.md#milestone-5--add-identity-storage-and-optional-integrations).

## Prelude

`KoR:Prelude` is the pre-1.0 design and engineering period. KoR is at the specification stage. [Milestone 0](docs/plans/delivery.md#m0-acceptance-cases) starts with a deliberately small proof using support tickets and managed SQLite. The [roadmap](docs/plans/delivery.md) extends through Milestone 6 and the proposed 1.0 release.

During Prelude we can replace a flawed design across the workspace and remove the old path in the same change. Every pillar and adapter must have conformance tests that detect a deliberately broken implementation. Documentation must distinguish a proposal, a verified experiment and a shipped capability.

## Non-goals

- A second language for ordinary business logic. Keep Rust usable directly. Keep raw SQL and untyped escape hatches out of inspectable domain rules.
- Silent changes of meaning. Refuse unsupported execution, including a query that would require an undeclared client-side fallback.
- Implied atomicity across independent stores. Use a single transaction owner for indivisible work and explicit workflows across stores.
- Hidden registration or implicit publication. Compose modules explicitly, keep `#![forbid(unsafe_code)]` across framework crates and avoid global constructors.
