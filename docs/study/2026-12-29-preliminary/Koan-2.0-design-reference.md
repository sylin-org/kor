# Koan · Design reference for future discussions

**Baseline** — Koan 2.0, .NET 10, branch `dev`, commit `c7dd101a8e2854310fce9dab443704ae81515d3c`. Reviewed 29 December 2026. [Checkout](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/README.md) · [Architectural principles](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/CLAUDE.md?plain=1#L6) · [Companion LinqR notes](LinqR-0.4.0-design-reference.md)

## Start here when we return

Koan is an opinionated .NET meta-framework for agentic, data-driven applications. Its aim is to help people and coding agents grow a useful first application into a more capable one, in small steps, while keeping business decisions recognizable in the code.

**The idea worth remembering is that adding a module can change what existing operations do, who may perform them, or what guarantees they carry.** An ordinary save can maintain a semantic index. Adding tenancy can constrain a search tool that already exists. A job submitted through the same method can survive a restart once a durable ledger is available.

Three questions explain most of Koan.

1. **What does the application mean?** Entities describe business objects. Their declarations, relationships, lifecycle rules and methods express what matters to this application.
2. **What can this host do?** References make capabilities available. The host activates modules, combines their contributions and chooses providers. Each subsystem owns the meaning of its operations.
3. **What is allowed for this operation?** The current caller, tenant, data route, requested guarantees and provider capabilities determine what can actually happen.

**Evidence and limits.** These notes draw on the local source, working documentation, existing build manifests, sample applications and test definitions. Test assertions describe intended behavior. I did not run builds, tests or a live host. The selected providers and health of any running deployment remain unknown. The final section records my interpretation for our later discussion.

## 1. What the application author sees

The [FirstUse sample](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/FirstUse/Domain/Approval.cs#L10) declares an approval request with a subject, state and version. Attributes select SQLite, constrain input, expose an MCP tool, declare access and opt into live changes. A [one-line controller](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/FirstUse/Web/ApprovalsController.cs#L7) adds HTTP operations. The [host](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/FirstUse/Program.cs#L9) stays small.

```csharp
var builder = WebApplication.CreateBuilder(args);
builder.Services.AddKoan();
var app = builder.Build();
await app.RunAsync();
```

`Entity` is the main place to discover capabilities. The application can write `await order.Save()`, `await Order.Where(o => o.Rush)` or `await review.Job.Submit()` when the relevant contracts are present. C# extension members let individual packages supply related verbs such as `.Job`, `.Ai`, `.Events` and `.Transport`. The base class need not know how every optional package works.

The distinctions between verbs matter. Saving an order persists state. Raising `OrderApproved` announces a business occurrence. Sending an order through transport delivers an isolated snapshot. Events and transport can operate on one entity, a collection or an asynchronous stream. Acceptance and handler completion are separate outcomes.

[Capability accessor conventions](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/docs/decisions/ARCH-0135-capability-accessors-follow-one-anatomy.md) · [Communication semantics](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Communication/README.md?plain=1#L49)

## 2. How the host assembles the application

Koan divides responsibility among five owners.

| Owner | Responsibility |
|---|---|
| Application | Defines business types, rules, workflows, exposure and explicit requirements. |
| Module | Registers a package's functionality and contributes declarations to other subsystems. |
| Core | Resolves activation, validates requirements, orders contributions and coordinates lifecycle. |
| Pillar | Owns the meaning and execution of a capability such as Data, AI, Jobs or Storage. |
| Adapter | Implements technology-specific operations and declares which guarantees it can provide. |

**At build time**, MSBuild records reference provenance. A [source generator](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core.Registry.Generators/RegistrySourceGenerator.cs#L2140) emits registrations for module descriptors, discovered implementations, entity configuration and AI work. The application's `koan.lock.json` records the reference and module inventory.

**At composition time**, [`AddKoan()`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/ServiceCollectionExtensions.cs#L62) opens a session for the service collection. The [activation compiler](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Semantics/SemanticActivationCompiler.cs#L65) starts from reachable and application-owned modules, promotes available integration modules whose conditions are met, and checks for missing requirements and cycles. A bridge must be present for its behavior to exist. For example, [Identity.Tenancy](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Identity.Tenancy/Initialization/IdentityTenancyModule.cs#L18) connects identity and tenancy through active membership.

Modules register, entities declare their rules and the [composition session](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Semantics/SemanticCompositionSession.cs#L328) compiles typed contributions into plans before freezing. [Startup](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Hosting/Modules/KoanModuleHost.cs#L6) runs the active modules in dependency order before hosted workloads begin.

**At operation time**, the plans are reused. The caller, tenant and operation still vary. A [read plan](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/Reads/ReadExecutor.cs#L73), for example, keeps isolation constraints pinned while determining which other predicates can be evaluated by the store or locally.

This explains why registration alone is insufficient. [ARCH-0136](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/docs/decisions/ARCH-0136-every-composition-entry-path-is-the-whole-composition.md) documents a historical failure where an alternate startup path registered Tenancy but skipped the step that compiled its filters. Koan subsequently made complete composition a requirement across entry paths.

## 3. GardenCoop shows how an application grows

I compared the [four sample chapters](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/GardenCoop/README.md), their project references and their existing lockfiles. Each chapter uses the same four hosting statements shown above.

| Chapter | Direct references | Lockfile module entries | What the application gains |
|---|---:|---:|---|
| [Garden Journal](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/GardenCoop/01-GardenJournal/koan.lock.json) | 7 | 15 | Sensor readings, watering reminders and live changes |
| [Local Discovery](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/GardenCoop/02-LocalDiscovery/koan.lock.json) | 11 | 26 | Local embeddings, keyword search, semantic retrieval and MCP tools |
| [Multi-Coop](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/GardenCoop/03-MultiCoop/koan.lock.json) | 17 | 31 | Cooperative isolation, identities, roles and protected fields |
| [Market Day](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/GardenCoop/04-MarketDay/koan.lock.json) | 31 | 42 | Analytics, AI workflows, agents, poster generation and media storage |

The counts describe build inventories. They do not establish that every connector was selected or healthy.

### What stays in the application

The [Reading entity](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/GardenCoop/04-MarketDay/Models/Reading.cs#L40) resolves a sensor and plot before saving. After saving, it averages up to eight recent humidity readings. Below 20%, it opens a watering reminder if none is active. On recovery, it acknowledges the active reminder. [Reminder](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/GardenCoop/04-MarketDay/Models/Reminder.cs#L19) declares transitions, streams changes and exposes `MarkWatered` to an agent.

The application owns the threshold, the window and the meaning of watering. Koan supplies lifecycle hooks, persistence, state transitions and delivery mechanisms. These hooks alone provide no blanket atomicity guarantee across side effects.

### What an existing operation gains

Compare [Produce in chapter two](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/GardenCoop/02-LocalDiscovery/Models/Produce.cs#L12) with [Produce in chapter three](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/GardenCoop/03-MultiCoop/Models/Produce.cs#L13). The search and MCP declarations stay intact. The later chapter adds an access rule and composes identity and tenancy.

```csharp
[Access(read: Access.Authenticated, write: "is:steward,is:admin", remove: "is:admin")]
[Embed("{Name}. {Description}")]
[Mcp("Seasonal garden harvest catalog", Name = "produce")]
public class Produce : Entity
{
    [Searchable]
    public string Name { get; set; } = "";
    public string Category { get; set; } = "";
    [Searchable]
    public string Description { get; set; } = "";
}
```

- **Writes.** The [embedding hook](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.AI/Initialization/DataAiModule.cs#L497) skips unchanged content, can queue work and can defer an embedding write until commit.
- **Reads.** Built-in [HTTP](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Controllers/EntityController.cs#L631) and [MCP](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Mcp/Execution/EndpointToolExecutor.cs#L272) search obtain read admission and call the same [scoped search implementation](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Authorization/Admitted.cs#L157), which checks returned rows and controls snippet visibility.
- **Observable contract.** The [chapter-three specification](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Samples/Koan.Samples.GardenCoop.C03.Tests/GardenCoopC03GoldenPathSpec.cs#L37) calls `produce_semantic_search` for two cooperatives. Riverside can retrieve its tomatoes and Hilltop its corn. Each must exclude the other's records.

Exposure remains a decision. The sample enables MCP over HTTP separately. The early chapters allow broad access. Internal `Save()` calls share Data rules, while endpoint authorization belongs to the admission path.

## 4. How independent capabilities cooperate

### A policy can affect multiple subsystems

[Tenancy](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Tenancy/Initialization/TenancyModule.cs#L29) contributes a required scope dimension for applicable types. Each participant translates that requirement into its own operations.

| Participant | How it applies the tenant scope |
|---|---|
| [Data](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Scope/DataScopePlan.cs#L54) | Chooses a managed field, container or physical source according to the isolation requirement. |
| [Cache](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Cache/Identity/CacheIdentityPlan.cs#L27) | Qualifies both keys and invalidation tags. |
| [Storage](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Storage/Identity/StorageIdentityPlan.cs#L29) | Qualifies paths and listing prefixes. |
| [Jobs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Jobs/JobOrchestrator.cs#L223) | Restores the data route and captured context before loading work. |
| [Live changes](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web.Sse/StreamChangesEndpointContributor.cs#L354) | Checks whether each change may reach the subscriber and which fields may be shown. |

[Core checks coverage](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Scope/ScopeParticipation.cs#L85) for declared participants. This lets the framework detect a missing implementation at composition time.

**The most useful test to remember** combines tenancy with [soft deletion](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.SoftDelete/SoftDeleteAxis.cs#L19). Opening the recycle bin with `WithDeleted()` must reveal the current tenant's deleted records while leaving other tenants invisible. Even `HardDelete()` must respect tenancy. The [specification](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Tenancy/Koan.Tenancy.Tests/TenantSoftDeleteSpec.cs#L31) also covers rejection when a provider cannot enforce isolation. An exception to one rule must preserve the others.

### Infrastructure can change the guarantees of an existing verb

[Jobs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Jobs/README.md?plain=1#L79) is a concise example. The in-memory ledger loses work on restart. A durable provider preserves work. A shared durable store allows competing workers. A suitable Communication connector can wake workers promptly while the ledger remains authoritative. The application can keep using `review.Job.Submit()`. Submission acknowledges acceptance, and execution has its own outcome.

[ParadigmShift](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/ParadigmShift/README.md) demonstrates storage evolution. One [Order](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/ParadigmShift/Domain/Order.cs#L14) maps legacy flags, dates and status codes to domain values. A separate [cutover operation](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/ParadigmShift/Web/CutoverController.cs#L13) plans and verifies a move to a document store while preserving the entity and its operations. The sample requires exclusive or externally quiesced writers during the move.

### Agents can consume and expose application behavior

In [PulseDesk](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/applications/PulseDesk/Domain/Workloads.cs#L37), `OpsInvestigator` can use selected Ticket and Customer tools within a four-step limit. `SupportTriage` evaluates safety, investigates, drafts a structured reply, verifies grounding and saves the result or flags it for human review. The playbook itself is exposed as an MCP tool.

That direction works both ways. An agent can consume governed business operations, and a business workflow containing an agent can become a callable operation. The application still decides when to quarantine a ticket or involve a human. The [sample fixture](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Samples/Koan.Samples.PulseDesk.Tests/PulseDeskFixture.cs#L67) stubs model responses, so its assertions concern orchestration and policy.

## 5. What to check before trusting automatic behavior

| Question | Evidence |
|---|---|
| What was available at build time? | Project references and `koan.lock.json` |
| What activated and which provider won? | Startup report, provider selection receipts and runtime facts |
| What decisions can people and agents inspect? | Redacted `/.well-known/Koan/facts` and `koan://facts` when exposure is enabled |
| Is the process alive? Are required dependencies serving? | `/health/live` and `/health/ready` respectively |
| Does a particular guarantee hold? | The relevant declaration, provider capability, operational evidence and claim-specific tests |

A named [Data provider](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Routing/DataDefaultProviderPlan.cs#L10) must resolve. Automatic selection has its own rules. Optional behavior can fall back, and a shared method name can conceal different costs or results. For example, [Data search](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Data.Search.cs#L54) can choose hybrid retrieval, native full-text search or portable filtering. The built-in endpoint admission path prefers semantic search and then lexical search. Identical ranking across those paths is not promised.

[Evidence guide](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/AGENTS.md?plain=1#L55) · [Capability maturity and limits](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/docs/reference/product-surface.md?plain=1#L23)

## 6. What this adds to our LinqR discussion

**My interpretation.** LinqR makes the meaning of a question inspectable and separates it from how an authorized source answers it. Koan makes application capabilities composable around domain objects and separates their declarations from how a host realizes them. This is a conceptual relationship. No dependency between the projects is implied.

LinqR gives us a precise way to ask whether two execution strategies preserve an answer. Koan gives us a broader question about application evolution. When we add a capability, which existing operations should gain behavior, and which guarantees must remain unchanged?

The most useful examples to carry forward are the same search tool gaining tenant isolation, a recycle bin preserving that isolation, a job gaining durability and an agent consuming tools before becoming part of a larger tool. Together they suggest four questions for a future design discussion.

1. What does the application declare once that multiple capabilities can reuse?
2. Where does each subsystem enforce a shared rule, and how can the host detect a missing implementation?
3. Which upgrades can occur automatically, and which changes in meaning or authority need explicit intent?
4. What evidence lets a person or an agent explain the result?

These are discussion questions. We have not settled an architecture or API for the new idea.
