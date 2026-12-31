# KoR through the Lego lens

[Study index](2026-12-29-preliminary/README.md) · [Why a meta-framework?](../../VISION.md#why-a-meta-framework) · [Independent review brief](2026-12-29-preliminary/kor-lego-composability-review-prompt.md)

```rust
let urgent = Ticket::unassigned() & Ticket::important();
```

Suppose the support team wrote the first rule, an escalation package supplied the second, and a reporting package arrived a year later. Why should any of those authors have to meet?

The important detail is the type of `urgent`. Given two LinqR rules over `Ticket`, the result is another `Rule<Ticket>`. A consumer that understands a rule already understands the composition. The application names a useful business idea in one line. The next contributor can build on it.

This is a design study. The named ticket methods are illustrative. The [rule operators](https://github.com/sylin-org/LinqR/blob/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95/core/linqr/src/query/plan_ext.rs#L539) exist. The evidence below comes from reading .NET Koan at `c7dd101a8e28` and LinqR at `8b8c472ad254`, including their test specifications. No suites were run for this study. The [Revision 8 ledger](../architecture/decisions.md#6-revision-8-decision-ledger) and [seven founding laws](../../VISION.md#eight-founding-laws) stand unchanged.

## The unit of design

Lego pieces share material properties, connector dimensions and spacing. The designer of a wheel can anticipate what fits its axle without knowing what the vehicle will be. A completed vehicle can itself become part of a larger construction. The shared conventions stay small while the space of possible assemblies grows.

| Physical commonality | Question for KoR | Example |
| --- | --- | --- |
| Material strength | Which properties survive ordinary use? | A selection preserves order and repeated items as another contributor consumes it. |
| Connector size | Which pieces fit? | A contributor accepts a rule over a particular entity type. |
| Connector spacing | Can several pieces attach independently? | Jobs and Communication can both extend the same transition. |
| Reusable assemblies | Can someone else keep building? | A combination of rules is itself a rule. |

KoR has three audiences with different creative work to do.

| Author | What they should be free to invent | What they should be able to take for granted |
| --- | --- | --- |
| Application developer | What makes a ticket urgent | A new capability can use a rule the team already wrote |
| Framework contributor | A reporting, scheduling or escalation framework | There are public ways to consume existing work, extend it and offer the result to someone else |
| Meta-framework contributor | The few conventions that let independent frameworks fit together | A framework can introduce its own concepts without teaching KoR about its industry |

Our [previous review](2026-12-29-preliminary/kor-meta-framework-review.md#7-the-next-frontier) asked how KoR should handle a commitment across deployments. Turn that around. Could a third party build a durable commitments framework entirely through KoR's public surfaces? Could an unrelated fourth party extend it? The first question tests useful infrastructure. The second tests whether the author of a framework has the same creative freedom as KoR's authors.

## What Koan already gives a contributor

### A place to attach new behavior

The author of an entity can leave room for capabilities they have never heard of. Koan's [entity descriptor](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Model/EntityDescriptor.cs#L537) lets a contributor request its own [facet](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Model/EntityFacet.cs#L3), a view of the entity compiled once per descriptor and facet type. [Vector](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Vector/Model/VectorFacet.cs#L10) interprets the vector adapter declaration there. The descriptor supplies the common facts. Vector supplies their meaning for vector work.

The application language grows in the same place. Communication adds `order.Events` and `order.Transport`. Jobs adds `review.Job` to eligible types. The contributor gets to put the verb where a developer is already looking.

For KoR, let a Rust crate own the trait that introduces its verbs and implement it for compatible subjects. An import can bring the vocabulary into scope. A host binding can supply a running service when one is needed. A pure rule combinator needs no service or startup ceremony.

### A small convention with many beneficiaries

[EntityCardinality](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Selection/EntityCardinality.cs#L7) normalizes a single entity, a finite sequence and an asynchronous stream into a lazy source. It preserves order and repeated occurrences and carries cancellation. [Cache](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Cache/Entity/EntityCacheEntryFacetExtensions.cs#L7), [Communication](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Communication/Entity/EntityCommunicationFacetExtensions.cs#L7) and [Jobs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Jobs/JobAccessor.cs#L128) reuse that convention. Each decides how to batch, route and report its own work.

This is the closest analogue to stud spacing. If a new contributor can operate on items as they arrive, it should be able to accept several existing sources without negotiating with each producer. In Rust, begin with the ordinary value, iterator or stream the operation can use. Keep the distinction between a finite selection and a feed that may never finish. A total over a feed needs a window or another explicit meaning.

### A common dimension with independent interpretations

[Tenancy](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Tenancy/Initialization/TenancyModule.cs#L47) contributes a dimension, where it applies and how to obtain its current value. The receiving pillars make different decisions from that same contribution.

| Consumer | What it does with the dimension |
| --- | --- |
| [Data](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Scope/DataScopePlan.cs#L50) | Chooses a managed field, container or physical route according to the isolation grade |
| [Cache](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Cache/Identity/CacheIdentityPlan.cs#L27) | Qualifies keys and tags |
| [Storage](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Storage/Identity/StorageIdentityPlan.cs#L28) | Qualifies paths |

The more revealing evidence comes from outside the Tenancy package. A test module contributes [region](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Data/Axes/Koan.Data.Axes.Integration.Tests/AxesIntegrationScopes.cs#L23). A second authoring surface lets [archiving](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Data/Axes/Koan.Data.Axes.Integration.Tests/ArchivedAxis.cs#L19) declare a managed field, a read predicate and a change to delete behavior. The [combined specification](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Data/Axes/Koan.Data.Axes.Integration.Tests/MultiAxisCompositionSpec.cs#L21) opens the recycle bin in one region. Its archived document becomes visible. The other region's documents stay outside the result.

The operative commonality is precise. Data knows how to combine restrictions. Each contributor can change its own part independently. A region-aware recycle bin arises without a package for that combination.

### A language that other authors can continue

Consider the shape of Koan's [ticket lifecycle example](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Jobs/Koan.Jobs.Tests/LifecycleEnqueueAndEmitsSpec.cs#L66), abbreviated here.

```csharp
CaseTicket.Lifecycle.States(t => t.Stage, sm => sm
    .Initial(WorkStage.Open)
    .On("resolve", WorkStage.Open, WorkStage.Resolved)
        .Emits(ctx => new CaseTransitioned(ctx.Current.Id, ctx.Prior!.Stage, ctx.Current.Stage))
        .Enqueue(ctx => new GreetJob { Name = ctx.Current.Title })
    .On("archive", WorkStage.Resolved, WorkStage.Archived));
```

Data owns [the transition and its continuation](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Lifecycle/EntityStateMachine.cs#L136). Communication contributes [`.Emits`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Communication/Entity/EntityEventGatewayExtensions.cs#L106). Jobs contributes [`.Enqueue`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Jobs/Lifecycle/EntityLifecycleJobExtensions.cs#L39). Each extension returns the transition builder. The next contributor can extend the same sentence, and the application can continue with another transition.

A contributor receives two things here. There is a place to attach behavior and a way to leave that place available to the next author. Returning a compatible result is as important as accepting a compatible input. It does not imply that arbitrary actions may be reordered.

### A declaration that can be read as well as run

The [ParadigmShift order](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/ParadigmShift/Domain/Order.cs#L14) declares legacy encodings, lifecycle transitions and the application's choice to expose MCP and change streaming. Its [controller](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/ParadigmShift/Web/OrdersController.cs#L7) is empty.

1. Data exposes [one lifecycle declaration](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Lifecycle/EntityLifecycleBuilder.cs#L216) as both executable behavior and a catalog of transitions.
2. [Web](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Controllers/EntityStateTransitionConvention.cs#L61) can present those verbs as actions. [MCP](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Mcp/DescriptorMapper.cs#L239) can offer eligible verbs as tools.
3. A successful write can produce an [entity change](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/Interceptors/WriteEnvelopePipeline.cs#L46). [SSE](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web.Sse/Initialization/SseModule.cs#L28) contributes a consumer of those changes.

An agent can approve an order and a browser can update. No MCP-to-SSE integration is needed. Change the producer to an application command and the browser still has a meaningful input. Change the observer to a future dashboard and the approval still means the same thing.

### An assembly that becomes a piece

Koan's [module lifecycle](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/KoanModule.cs#L52) gives a package a way to join a host. [Composition](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/ServiceCollectionExtensions.cs#L62) brings together modules, entity declarations and application choices. A receiving concern can even [define its own typed contribution target](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Semantics/Contributions/SemanticContributionPlans.cs#L12) and decide how to combine the contributions. Scope illustrates this pattern. Other pillars also use ordinary interfaces, extensions and callbacks.

Some combinations need an author who understands both pieces. [Identity × Tenancy](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Identity.Tenancy/Initialization/IdentityTenancyModule.cs#L26) owns membership, invitations and resolution, then advertises a capability of its own. Koan's [activation compiler](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Semantics/SemanticActivationCompiler.cs#L101) can activate an available bridge when its prerequisites become active and consider the resulting capability in turn. The bridge must already be available to the host.

A second example runs in both directions. [MCP supplies an AI tool provider](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Mcp/Extensions/ServiceCollectionExtensions.cs#L36) and can also present selected AI work as tools. The [hierarchy specification](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Mcp/Koan.Mcp.Conformance.Tests/HierarchicalAiWorkToolsSpec.cs#L161) gives a coordinator access to a private sub-agent. Internal composition and public exposure remain independent choices.

For KoR, a package should be able to consume a vocabulary, add an interpretation and offer a new vocabulary on the same terms. Explicit module composition is enough to explore that property. The .NET discovery machinery is incidental to it.

## Where KoR can gain leverage

### Prefer results that remain useful

LinqR gives us an unusually good starting point. In this [existing specification](https://github.com/sylin-org/LinqR/blob/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95/core/linqr/tests/frontend_parity.rs#L1175), a reviewer asks what lowering a threshold would add.

```rust
let current = Ticket::rule(|t| t.open && t.points >= 30);
let proposed = Ticket::rule(|t| t.open && t.points >= 29);
let added = proposed.except(&current);
```

The sample rows contain no newly qualifying tickets. Yet the optional verifier finds a possible one, an open ticket worth 29 points. The test then runs that example through the same rule. The query author, verifier author and reviewer share one expression of the change. The verifier can also say that it does not know.

Consider an escalation contributor that produces an overdue rule using an agreed deadline and a supplied instant. Its author could offer a rule that an application combines with its own definition of urgency.

```rust
// Illustrative KoR application code
let escalate = Ticket::unassigned() & Ticket::important() & Sla::overdue_at(now);
```

An existing reporting package can count matches. A reviewer can compare revisions. A later queue package can accept the very same rule. A live deadline requires one additional fact that a fixed instant cannot supply, namely when to ask again. That is an opportunity for a calendar or scheduling contributor. Keep the ordinary rule usable without buying a scheduler.

### Keep the shared vocabulary open

These are candidates to investigate. Most already have an owner. A section in this table earns no automatic place in `kor-core`.

| Shared concept | Smallest useful agreement | Look here first |
| --- | --- | --- |
| Identity | Which subject and key are we referring to? | Entity declarations and LinqR keys |
| Shape | Which fields and types are present? | Rust types and LinqR schemas |
| Relationship | Which role links these subjects? | Declared links and LinqR relations |
| Rule | Does this subject qualify? | LinqR predicates |
| Question | What result are we asking a source for? | LinqR plans and questions |
| Operation | What can someone invoke, with which input and result? | Ordinary functions and the application-selected command or publication |
| Occurrence | What happened, to which subject? | The owner of the event or committed change |
| Scope | Which dimensions apply to this work? | Contributing modules and the receiving pillar |
| Cardinality | Is the input one, many or ongoing? | Rust values, iterators and streams |
| Contribution | What may another author add, and how are additions combined? | A public contract owned by the receiving framework |

The last row makes the set open-ended. A calendaring framework should be able to define a working day. A payroll framework and a support framework should be able to adopt it independently. KoR should have no calendar release to ship.

### Recognize three different relationships between pieces

- **Independent composition.** Jobs and Communication can extend a transition without knowing one another. Preserve the public shape they share.
- **Purposeful integration.** Somebody must decide what a person's membership in a tenant means. Give that decision to a package that understands both domains. Make the resulting capability reusable.
- **Accidental knowledge.** [Storage cleanup](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Storage/Initialization/StorageBlobGcContributor.cs#L21) names a particular Media type to change how shared keys are handled. Ask whether the missing fact is how the blob is owned or shared. Likewise, [MCP's endpoint executor](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Mcp/Execution/EndpointToolExecutor.cs#L405) locates a service method by name. Try a selected operation with a typed callable and a description that Web and MCP can each consume. Keep each protocol's presentation local.

A reference to another package is a clue. The question is whether that dependency represents knowledge the contributor genuinely needs.

## The third contributor test

Give three teams a shared public vocabulary and no access to one another's internals.

1. One team supplies a rule over eligible work. Another supplies a queue that can consume such rules.
2. An application combines them and names the result “escalations.” It can replace a default ordering without rewriting the rule or the queue.
3. The application team packages that composition for reuse. A third contributor adds a workload forecast by consuming the selection behind the queue. It should not have to scrape a screen, reverse-engineer SQL or reconstruct the SLA.
4. Replace the SLA rule with a rule written after the forecast shipped. Then remove forecasting. Check which authors have to edit their code, which public facts were sufficient and what the application author still controls.

If the forecast needs arrival history, the current selection alone is insufficient. The forecast author should be able to state that additional input clearly. That is how we discover a useful connector without turning every selection into a history service.

Ten independent rule producers and ten consumers could support up to a hundred pairings. Count the ones that actually work without pair-specific glue. Better still, look for a working combination that none of its authors planned. Record how many files, concepts and decisions a human or coding agent had to recover to create it.

**What is the smallest convention that makes the largest number of independently authored capabilities useful to one another?** Then apply the fifth law. Can Rust, LinqR or an existing contributor already supply it?
