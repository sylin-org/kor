# Recursive composition and KoR's minimal stud geometry

[Study index](README.md) · [Product vision](../../../VISION.md) · [Meta-framework capabilities and lifecycle](kor-meta-framework-capabilities-and-lifecycle.md) · [Sixth-law review](kor-sixth-law-review.md)

The unit of analysis for a meta-framework is neither a list of built-in features nor an adapter matrix. Like LEGO bricks, a meta-framework succeeds by standardizing a very small number of physical conventions so independently authored capabilities interlock without needing custom integrations between them, and so an assembly built from several bricks can itself act as a brick in a larger construction.

**Emergence happens when independent contributors produce a combined experience without requiring an integration between them. The strategic value of a meta-framework grows with the number of meaningful combinations ($P \text{ producers} \times C \text{ consumers}$) its contributors can create.**

Two design questions govern every addition to `kor-core`:

1. *What is the smallest thing we can standardize that allows the largest number of independently authored capabilities to become useful to one another?*
2. *Can we achieve that composition using something that Rust, `LinqR`, or an existing contributor already provides?*

## 1. What `.NET Koan` already proves about recursive connectors

Inspecting `.NET Koan` (`c7dd101a8e`) through this lens reveals six inconspicuous connector mechanisms that carry most of its compositional weight, plus two counterexamples showing what happens when a shared connector is missing.

### Six proven connector patterns

1. **Entities as open attachment surfaces (`IEntityFacet`).**
   An application author declares `Order` once; independent packages later attach `order.Save()`, `order.Events.Raise<OrderApproved>()`, `order.Transport.Send()`, and `review.Job.Submit()`. Underneath, [EntityFacet.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Model/EntityFacet.cs#L7-L11) is an 11-line contract allowing an external pillar such as Vector ([VectorFacet.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Vector/Model/VectorFacet.cs#L1)) to compile and cache its own interpretation of an entity descriptor once per entity type. The entity provides the surface; the contributor owns the interpretation.
2. **Standardized cardinality (`EntityCardinality`).**
   [EntityCardinality.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Selection/EntityCardinality.cs#L17-L76) normalizes a single entity, a finite collection, and a lazy async stream (along with ordinal, multiplicity, and cancellation) so Communication ([EntityCommunicationFacetExtensions.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Communication/Entity/EntityCommunicationFacetExtensions.cs#L1)), Cache ([EntityCacheEntryFacetExtensions.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Cache/Entity/EntityCacheEntryFacetExtensions.cs#L1)), and Jobs ([JobAccessor.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Jobs/JobAccessor.cs#L128)) each implement their capability once and deliver it uniformly across all three application experiences.
3. **Shared scope dimensions (`Tenancy` and multi-axis composition).**
   [TenancyModule.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Tenancy/Initialization/TenancyModule.cs#L47) declares what a tenant dimension means, how its active value is resolved, and its required isolation grade. Data ([DataScopePlan.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Scope/DataScopePlan.cs#L50)), Cache ([CacheIdentityPlan.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Cache/Identity/CacheIdentityPlan.cs#L27)), and Storage ([StorageIdentityPlan.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Storage/Identity/StorageIdentityPlan.cs#L28)) interpret that dimension independently into row/partition filters, qualified cache keys, and storage paths without Tenancy knowing cache keys exist. [MultiAxisCompositionSpec.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Data/Axes/Koan.Data.Axes.Integration.Tests/MultiAxisCompositionSpec.cs#L1) demonstrates an independently authored regional dimension composing alongside an archival capability on the same entity with zero mutual awareness.
4. **Contributors extending each other's application grammar.**
   In [LifecycleEnqueueAndEmitsSpec.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Jobs/Koan.Jobs.Tests/LifecycleEnqueueAndEmitsSpec.cs#L65), Data owns `.Lifecycle.States(...).On("resolve", ...)`, while Communication ([EntityEventGatewayExtensions.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Communication/Entity/EntityEventGatewayExtensions.cs#L106)) adds `.Emits(...)` and Jobs ([EntityLifecycleJobExtensions.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Jobs/Lifecycle/EntityLifecycleJobExtensions.cs#L39)) adds `.Enqueue(...)` directly onto Data's transition builder. Future contributors can add `.Notify(...)`, `.Audit(...)`, or `.Replicate(...)` so the developer experiences one cohesive domain grammar assembled from independent crates.
5. **Executable declarations reinterpreted as inspectable catalogs.**
   In [Order.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/ParadigmShift/Domain/Order.cs#L1) and [EntityLifecycleBuilder.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Lifecycle/EntityLifecycleBuilder.cs#L216), one state-transition declaration simultaneously enforces Data's state machine, generates Web `POST` actions ([EntityStateTransitionConvention.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Controllers/EntityStateTransitionConvention.cs#L48)), projects MCP agent tools ([DescriptorMapper.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Mcp/DescriptorMapper.cs#L239)), and feeds live browser updates through SSE ([SseModule.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web.Sse/Initialization/SseModule.cs#L28)). An AI agent approves an order over MCP and an operator's browser updates over SSE without anyone writing an MCP-to-SSE bridge.
6. **Recursive frameworks arising from other frameworks (`[ActivatesWhen]`).**
   [IdentityTenancyModule.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Identity.Tenancy/Initialization/IdentityTenancyModule.cs#L24-L26) declares `[ProvidesCapability("koan.identity.tenancy")]` and `[ActivatesWhen("koan.identity", "koan.tenancy")]`, promoted during host compilation in [SemanticActivationCompiler.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Semantics/SemanticActivationCompiler.cs#L101). Identity works alone; Tenancy works alone; together they light up memberships, invitations, tenant resolution, and deprovisioning as a new capability that further frameworks can build upon.

### The "no named peer" litmus test

Two places in `.NET Koan` show what happens when a small shared stud is missing:

- [StorageBlobGcContributor.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Storage/Initialization/StorageBlobGcContributor.cs#L21) hardcodes `private const string MediaDerivationTypeName = "Koan.Media.Web.Routing.MediaDerivation";` to skip a sibling-key check when collecting derived thumbnails. That string coupling points to a missing shared resource-ownership note (`BlobOwnership::Exclusive` vs. `Shared`).
- [EndpointToolExecutor.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Mcp/Execution/EndpointToolExecutor.cs#L405) reaches into web endpoint services via reflection. Exposing a transport-independent, typed `OperationDescriptor` lets Web, MCP, CLI, and Jobs consume operations as peers.

**Design rule for KoR:** Whenever one contributor wants to recognize another contributor by name (outside a dedicated bilateral bridge crate such as `kor-identity-tenancy`), look first for the missing shared `Note`, facet, or trait.

## 2. `LinqR` as an algebraic brick and three Rust refinements

KoR starts with an asset `.NET Koan` never had: [`LinqR::Rule<T>`](https://github.com/sylin-org/LinqR/blob/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95/core/linqr/src/query/plan_ext.rs#L539) is closed under Boolean composition (`&`, `|`, `!`).

```rust
let waiting = Ticket::rule(|t| t.open && t.assignee.is_none());
let important = Ticket::rule(|t| t.priority >= 8);
let urgent = waiting & important;
```

`urgent` has the exact same type (`Rule<Ticket>`) regardless of whether its parts came from the application, another domain module, a third-party contributor, a wire query, or a framework written two years after the consumer. With $P$ rule-producing contributors (application rules, SLA rules, calendar rules, workflow rules, financial rules) and $C$ rule-consuming capabilities (Data, Stream, Reports, Jobs, AI, MCP, `kor diff`), one shared `Rule<T>` type unlocks $P \times C$ combinations plus arbitrary Boolean intersections among the producers.

Making this work cleanly in Rust without leaking C# 14 assumptions requires sharpening three technical seams.

### Refinement A: Contributor-produced rules and wall-clock time (`Sla::overdue`)

Consider an independently authored `kor-sla` crate composing into an application query:

```rust
let urgent = Ticket::unassigned()
    & Ticket::important()
    & Sla::overdue(|t| t.due_at);
```

Two real constraints govern `Sla::overdue`:

1. **Type decoupling:** Because `Rule<T>` indexes `T::SCHEMA` via `FieldId`, `kor-sla` cannot reference `Ticket` directly. Accepting a proxy field selector (`|t: &TicketProxy| t.due_at`) or providing a small role trait (`HasDeadline` derived or implemented by `Ticket`) lets `kor-sla` produce a typed `Rule<T>` for *any* entity with a deadline column without either crate naming the other.
2. **Temporal wake-up horizons on `.watch()` and `#[on_enter]`:** `Ticket::unassigned()` and `Ticket::important()` only change truth value when a `Ticket` row is mutated. `Sla::overdue` changes truth value when the wall clock passes `due_at` **with zero database writes**. If `Sla::overdue` merely baked a static `Utc::now()` timestamp into a predicate at startup, write-driven `urgent.watch()` streams and `#[on_enter(urgent)]` jobs would remain silent when deadlines expire.
   *Resolution:* Allow parameterized rules to carry an optional **`ClockHorizon`** descriptor (identifying the deadline expression compared against frame time). `kor-stream` and `kor-jobs` can then query `min(due_at)` over non-overdue rows matching `Ticket::unassigned() & Ticket::important()` and schedule an exact timer wake-up when the next ticket crosses its deadline.

### Refinement B: Preserving return types across `Cardinality` without `E0119`

In C#, `EntityCardinality` uses method overloading (`One`, `Many`, `Stream`) and erases all three into `IAsyncEnumerable<T>`.

In Rust, writing three blanket trait implementations over `T`, `I: IntoIterator<Item = T>`, and `S: Stream<Item = T>` fails immediately with `E0119` (conflicting implementations, because `rustc` cannot assume a type `T` will never implement `IntoIterator` or `Stream`). Worse, erasing a single entity call into an async stream loses its scalar return type.

Dispatching through a single non-overlapping `EntitySelection<T>` trait with an associated cardinality mode (`One`, `Batch`, `Stream` implemented for concrete `T` / `Tracked<T>`, `&[T]` / `Vec<T>`, `Query<...>`, and `Rows<...>`) solves both problems at once:

- Contributors still implement their batched capability **once**.
- Associated output mapping (`Mode::Output<Receipt>`) preserves exact return shapes: `order.transport().send().await?` returns one `Receipt`, `orders.transport().send().await?` returns `Vec<Receipt>`, and `Order::query(...).rows().transport().send()` streams bounded batches in constant memory.

### Refinement C: Open contributor grammar and safe-Rust `[ActivatesWhen]` bridges

Rust has no runtime assembly scanner, and KoR forbids `unsafe` linker-section constructors (`inventory`, `linkme`). We obtain both open grammar extension and recursive bridge activation in `#![forbid(unsafe_code)]` Rust through `ConstitutionBuilder` (inspired by [SemanticContributionPlans.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Semantics/Contributions/SemanticContributionPlans.cs#L14-L23)):

- **Open builder grammar via `TypeId` contributions:** Builders such as `TransitionBuilder<'a, T>`, `PublicationBuilder<'a, T>`, and `DomainModule` expose a generic `.contribute(item)` slot backed by a `TypeId`-keyed plan map. External crates define standard Rust extension traits (`TransitionCommExt::emits`, `TransitionJobsExt::enqueue`, `TransitionAuditExt::audit`) that record typed contributions and return `Self`, and implement a `describe()` hook so `kor explain` prints third-party verbs alongside built-in ones.
- **Fixed-point bridge promotion with posture verification:** Feature-enabled packs and modules register `BridgeDescriptor { when_all: &["kor.identity", "kor.tenancy"], activate }` entries. During `app.build()`, a deterministic topological fixed-point pass promotes every bridge whose prerequisites are active, logs the bridge evidence in `ProvenanceRegistry`, and validates the bridge's `BehaviorDescriptor`s under the host `Posture` (avoiding the inert `BaseHosts` boot trap noted in [IdentityTenancyModule.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Identity.Tenancy/Initialization/IdentityTenancyModule.cs#L63-L79)).

## 3. Collapsing ten candidate concepts to six minimal studs in `kor-core`

Evaluating the ten candidate composition concepts against what Rust and `LinqR` already own keeps `kor-core` remarkably small:

| Candidate concept | Owner | Why `kor-core` adds nothing (or only the minimal stud) |
| --- | --- | --- |
| **Shape** | `LinqR` | `Queryable`, `Schema`, `ColumnDef`, `Note`, and [`ColumnOrigin` lineage](https://github.com/sylin-org/LinqR/blob/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95/core/linqr/tests/lineage.rs#L56-L113) already describe structure and field provenance. |
| **Rule** | `LinqR` | `Rule<T>` (`&`, `\|`, `!`, `matches`, `implies`) and `Policy<T>` already provide composable conditions. |
| **Question** | `LinqR` | `Question<T, K>`, `Permit<'_, T>`, and [`locally(cap).opaque(...)`](https://github.com/sylin-org/LinqR/blob/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95/adapters/linqr-sqlite/tests/local.rs#L35-L236) already describe bounded queries. |
| **1. Identity & Provenance** | **`kor-core` stud 1** | Extends `LinqR::HasKey` (`Id<T>`) with `Tracked<T>` (`PersistenceStamp`), separating *which entity* from *which observed revision*. |
| **2. Relationship (`Edge`)** | **`kor-core` stud 2** | Pairs `LinqR::Rel<Parent, Child>` with the child's foreign-key `FieldId`, `OnDelete` lifecycle (`Restrict`, `Cascade`, `SetNull`, `Historical`), and target scope binding. |
| **3. Operation & Occurrence** | **`kor-core` stud 3** | Transport-independent `OperationDescriptor` (inputs, target population, preview/apply/submit), net state transitions (`Delta<T>`) vs. explicit committed events (`Occurrence`), and optional `ClockHorizon` metadata for time-driven rules. |
| **4. ScopeDimension** | **`kor-core` stud 4** | Cross-pillar dimension contract (`Tenancy`, `Region`, `Workspace`, `Sandbox`) interpreted independently by Data, Cache, Storage, Crypto (AEAD AAD & key routing), and AI. |
| **5. Cardinality** | **`kor-core` stud 5** | Non-overlapping `EntitySelection<T>` (`One`, `Batch`, `Stream`) preserving typed return shapes across single items, slices, queries, and pull streams. |
| **6. Open Constitution** | **`kor-core` stud 6** | `EntityFacet`, `TypeId`-keyed contribution plans (`Schedule -> Freeze -> Verify`), fixed-point `BridgeDescriptor` activation, and the `<pillar>.<capability>.<setting>` `BehaviorDescriptor` registry. |

Crucially, Stud 6 (`EntityFacet` + `TypeId` contribution plans) allows external contributors to define **their own new shared vocabularies** that later contributors can adopt without a single edit to `kor-core`.

## 4. Emergent strategic opportunities from recursive composition

1. **Vertical business bricks on `crates.io` ("frameworks built from frameworks").**
   Today's Rust crate ecosystem composes technical plumbing (`tower` layers, `serde` formats, `sqlx` pools), never reusable business capabilities. Standardizing the 6 minimal studs lets authors ship 400-line domain bricks (`kor-sla`, `kor-approval-chain`, `kor-double-entry`, `kor-saas-memberships`) that snap onto an application's entities, inherit whatever storage and crypto adapters the host configured, respect `Tenancy` and `SoftDelete` automatically, and project straight into REST, SSE, MCP, and `kor explain`.
2. **`ScopeDimension` as a zero-collision multi-world switch (shadow sandboxes and agent rehearsals).**
   Because Data, Cache, Blob Storage, Crypto, and Jobs all interpret `ScopeDimension` independently, introducing `SandboxRun` or `SimulationBranch` as a `ScopeDimension` contributor isolates an operational AI agent's dry-run rehearsal or a shadow cutover across database rows, cache keys, S3 blob paths, and AEAD associated data simultaneously with zero mocking glue.
