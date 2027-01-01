# Open decisions, inherited composition

[Law nine](../../VISION.md#open-decisions-in-practice) · [Capability graph](capability-graph.md#from-availability-to-an-operation) · [Who decides?](ownership.md)

This page describes the target for independent contributors. Prelude has [configured databases](../../pillars/kor-data/README.md#use-the-database-i-added) and [partitioning](../../pillars/kor-data/README.md#choose-a-partition) in progress. The current code needs verification. Scoped settings from other contributors, a tenant registry and History are design examples.

## Start with a personal application

```rust
todo.save().await?;
```

The goal is a useful first save with no configuration when the environment can supply every decision. In the current [MongoDB example](../../poc/0/document/tests/discovery.rs), discovery finds a direct adapter dependency. The host still declares a managed model, supplies a connection and database, and allows creation. Provider discovery alone does not make storage available.

An ordinary save creates or replaces a live value under its key in the executing scope. Add a second database and the owner can choose the default. Add [Tenancy](tenancy.md) in the solution and a verified session can choose a resource. An independent History contributor might copy the previous value to an archive partition. The baseline application should stay unchanged.

The same test applies outside Data. Marketing can use Poster, which can ask Media to resize an image, AI to describe it and Storage to keep it. Each operation inherits the applicable decisions for that use. Marketing has no reason to know a bucket, model endpoint or customer tier. Resizing pixels alone should work without any of them.

## Give a decision an owner

Start with the simplest working convention. Open a decision when another author has a reason to vary it. Name the public input that author can supply, what it means when absent, how two answers combine and when a conflict can be detected. Use the same public vocabulary for built-in and outside contributors.

| Question | Who answers and how |
| --- | --- |
| Who is working, and for whom? | The entry point establishes verified facts. [Scope carries the environment](scope-and-destinations.md). Each contributor decides what its work needs. Application code can use the signed-in user's attributes directly. |
| Which resources could serve? | The capability owner considers installed providers, configured resources and the requested operation. Intersect hard requirements, including grants and existing ownership. An empty intersection is a refusal. |
| Which eligible resource serves this call? | The owner honors a compatible explicit choice, then resolves preferences and defaults. Two incompatible requirements cannot be settled by registration order. |
| Which table, collection or index name applies? | The framework composes the explicit mapping or naming convention with applicable contributions. The adapter checks native limits and uses the resolved name. |
| Which records participate? | Apply restrictions the operation requests. A business rule can count a population different from the caller's visible rows. |
| What else must commit? | The author chooses a transaction or an operation promising atomicity. The family verifies that one native transaction owner can supply it. |
| What can the caller learn? | The entry point applies its audience and output choices. Diagnostics explain the owner, choice, conflict and remedy within that audience. Keep credentials, raw scope values and inaccessible records private. |

Make every applicable path use those decisions. Assemble stable declarations once. Bind changing inputs together for an operation before opening its resource. Reuse the result for each subquery, batch and write in that operation. A retry that promises to complete a specific request must respect its chosen destination and any authority that may have expired. A fresh watch refresh is a new use. No scan of every contributor per row, general interception loop, global priority scheme or central catalogue of possible decisions is required.

## Supply an ordinary setting in scope

**The target lets any contributor supply a setting for the work it handles.** Most supply none. Their authors have nothing to declare or implement for settings they leave alone. The capability that consumes a setting owns its meaning, type, validation and convention. The caller needs no configuration file.

Consider a single-user application with no login or tenant registry. A query asks for a sales report. A CQRS contributor selects the reporting model for that query. A load balancer picks a healthy endpoint serving that model and supplies `data.database.connectionString` for the operation. Data opens the connection as usual. A command still uses its writer.

Either contributor can work alone. The reporting model can have a single configured endpoint. A load balancer can select among equivalent endpoints for the default store. Remove both and Data keeps its ordinary defaults. [Tenancy at sign-in](tenancy.md#data-reads-its-ordinary-settings) uses the same capability for a longer scope. A Media contributor could likewise choose an encoder for one render.

A contributor describes which settings it can supply. Applications have no declarations to repeat.

* A supplied value replaces the applicable default for the scope. An absent override preserves the inherited value. Leaving the scope restores the enclosing choice. Invalid input is an error.
* Compose decisions by meaning. Selecting a model and choosing one of its endpoints answer different questions. If two contributors require incompatible values for the same setting, expose the conflict to its owner. Registration order cannot decide it. Existing allocations and transaction ownership still apply.
* Read related settings from the same environment before acquiring a resource. Concurrent callers can use different values. Never rewrite the host's deployment snapshot or capture the first caller's settings in a shared constructor.
* Report the source that actually supplied each value in the [ordinary log](#where-did-this-setting-come-from).

The proposed design combines [typed settings](../../core/kor/README.md#resolve-a-setting) with [execution scope](../../core/kor/README.md#run-work-in-context). The [foundation review](../plans/foundation.md#open-decisions-across-the-foundation) calls for a runtime proof with independent contributors.

### Where did this setting come from?

Someone expected SQLite and saw a MongoDB connection. They should be able to read the log without editing the application. The component that resolves a setting already knows the key and the winning source. Report that decision where it happens.

* At bootstrap, show the origin of settings already resolved. List any declared scoped overrides as possibilities. Leave later choices unresolved.
* At sign-in or during an operation, use the existing debug log level to show an override when it takes effect. Keep concurrent resolutions distinguishable using the existing request context. Inheriting the same choice on every save needs no new log entry.
* Redact connection strings and private values before sending the event to any output. Show a value only when its owner identifies it as safe to display. Leave the key and source visible. Inspection must never trigger a connection or look up a customer.

For example, a deployment can supply the initial destination and [Tenancy](tenancy.md#data-reads-its-ordinary-settings) can later supply a session-specific one. The same behavior applies to any contributor.

```text
[INF] key: data.database.provider value: sqlite source: Convention
[INF] key: data.database.connectionString value: (redacted) source: Deployment
[INF] TenancyContributor may override data.database.provider and data.database.connectionString
[DBG] key: data.database.provider value: mongodb source: TenancyContributor
[DBG] key: data.database.connectionString value: (redacted) source: TenancyContributor
```

This is the target diagnostic experience. Retire the requirement to navigate providers or call a dedicated setting-origin API in application code. The [Prelude example](../../core/kor/README.md#resolve-a-setting) inspects a provider by position. [Two installations of the same setting](../../core/kor/tests/regions/tests/composition.rs#L114-L122) can have different sources. The first result cannot identify the choice made for a particular caller.

## Choose a provider and a resource

Presence establishes possibility. Configuration makes resources available. Scope determines which choices apply. Demand starts work. Permission to use or publish a result remains separate.

A host can [choose a default](../../pillars/kor-data/README.md#use-the-database-i-added) among configured locations or [construct its own bindings](../../pillars/kor-data/README.md#choose-the-store-for-this-operation). The following requirements also apply to future contributions. An owner should be able to choose MongoDB as the default provider, name two MongoDB resources `primary` and `preview`, and make `primary` the default resource. A preview job can use `preview`. The next ordinary save still uses `primary`. Installing another eligible provider must leave both explicit choices intact.

1. **Discover providers.** The [conventional launcher](../../core/kor/README.md#choose-what-participates) takes active direct dependencies as intent. An embedder can select the same contributors explicitly. A private transitive driver cannot displace a direct choice. Discovering an adapter describes what it can do without establishing connections.
2. **Describe resources.** A provider can describe the settings, validation, capabilities, credential references and provisioning options it understands. An owner can use configuration, a CLI or an optional dashboard to list and add named resources of installed kinds while the host is running. Two MongoDB URLs create two resources of one kind. Installing a SQL Server adapter would add a different set of settings. No central form needs a case for every provider.
3. **Resolve the operation where it runs.** A new save uses the current destination, including when the value was [read elsewhere](scope-and-destinations.md#where-the-ticket-came-from-and-where-it-goes). Changing a default can affect the next save. It leaves an existing allocation, an active transaction and the stored data in place. Honor required placement and an explicit compatible request. Data can then consider contextual preferences and model and host defaults. Explain a missing, forbidden or incompatible explicit selection.
4. **Elect a conventional default.** If still open, Data must be able to choose even among several eligible providers. Use a documented, reproducible rule. A baseline to test is direct choices before inherited fallbacks, then declared provider priority and stable provider ID. Allow the owner to override the result. Within a provider, use its designated default or only eligible instance. If two independent databases remain indistinguishable in intent, ask the owner to name one. Sorting connection strings cannot supply that intent.
5. **Acquire on use.** Validate fixed choices as early as possible. Validate an added resource before offering it, and reject a bad change without disturbing current users. Bind a consistent view of the inventory and grants for an operation. Drain retired handles safely. Adding a driver, changing a default or restarting a host must never silently move existing data. Reassign durable data only through a verified handoff.
6. **Let the adapter prepare storage.** An owner can [ask for availability](../../pillars/kor-data/README.md#make-storage-available) before the first request. Data resolves the same address a save would use. The family supplies its mapping and contract. The adapter knows which native operations can establish them under the location's grant. Verification on its own must leave missing storage missing. An unavailable resource, a conflicting schema and permission to create a new one are three different facts.

**First-use target.** With a single SQLite dependency, a program named `notes.exe` should be able to save to `notes.sqlite` with no settings file, model registration call or creation flag. The adapter prepares missing storage by default. An owner can supply another location or require existing storage. Opening an incompatible or unavailable database is a different outcome from discovering an empty location. The [current host experiment](../../poc/0/databases/README.md) still supplies the model, filename and creation choice.

An installation can stay fixed while its resources change. The resource owner can keep that inventory locally. A single-user app needs no mutable directory. Changing the executable to support a new kind of provider is a different operation from adding another instance of a known kind.

## Let a session establish scope

[Tenancy belongs to the solution](tenancy.md). Its optional contributor connects the owner's independent control plane to the session. A solution can start with no customers. An owner can add resources, define tiers, enable self-service and allocate dedicated capacity while it runs. The baseline application has no tenancy dependency, setting, annotation, startup step or conditional path.

At sign-in, Tenancy verifies membership and [resolves each value](tenancy.md#a-company-a-employee-signs-in) using the owner's conventions. The example looks at customer, tier and baseline in that order. The session carries the result. A resource failure cannot restart inheritance. Authority still applies on every use. A verified allocation survives a change in defaults until an explicit handoff.

The same application can serve an employee, an authorized support operator or a scheduled job. The solution establishes the appropriate environment for each. A tier-wide runner gets a separate scope for every eligible customer. The ETL routine has no registry access or tenant loop.

Data, Storage, Media and AI consume their respective choices independently. No capability needs to understand tier names or subscriptions. A dedicated database says nothing about the worker that renders a poster.

## Resolve placement for each use

A personal application can use one store with ordinary names. A solution with [customer allocations](tenancy.md) can choose different placements for different uses. Each operation consumes the relevant [decisions in scope](scope-and-destinations.md#retire-the-per-model-key-mechanism). Storage and AI can make independent choices for the same customer.

| Where separation is established | Resource | Table or collection | Residual restriction for that dimension |
| --- | --- | --- | --- |
| None requested | Conventional | Ordinary name | None |
| Logical | Shared | Shared | Required discriminator, matching writes, constrained reads and appropriate uniqueness constraints |
| Container | Shared | Dedicated name component | None once exclusive use is established |
| Physical | Dedicated binding | Ordinary name | None once exclusive use is established |

Dimensions compose. A dedicated database can still have an archive partition. A cache, job, watch or handoff that needs to address the same data must account for the effective placement. Two resource names can reach the same underlying data. The [placement test](../../poc/0/partitions/tests/routes.rs) intentionally puts both branches in every database. The contributor explicitly requires a discriminator inside each database. This is separate from [filtering by business area](scope-and-destinations.md#a-branch-is-part-of-the-business).

Preserve the scope of each guarantee. A [value required to be unique across an account](../../poc/0/partitions/tests/unique.rs) must still be unique across participating tables. A reference to a shared catalogue follows the parent's scope. Refuse a split when the available owners cannot enforce the requested rule. A different relation name in a rendered query addresses only one part of this problem.

### Partitioning belongs with Data

Prelude provides `partition("archive").scope(work)` to applications and [outside contributors](../../poc/0/archive/src/lib.rs). It needs no `.with(partitioning())`. With no active partition it adds nothing. Entering `archive` contributes a suffix to applicable table and collection names. Nesting `2026` selects a child of `archive`. The encoded name distinguishes that path from one component called `archive.2026`. Replacing or clearing the partition affects only that choice. Leaving the scope restores the previous choice, even on cancellation.

A [save in another partition](scope-and-destinations.md#put-this-ticket-in-the-archive) changes that destination alone. An explicit move asks to transfer the value atomically. A destination change leaves unrelated choices and authority intact.

**Names belong to the framework.** Data and its families should expose their naming defaults to independent contributors and compose applicable inputs for every table, collection and index. Provisioning, reads, writes, verification, audits, migration and retirement must address the same objects. An adapter supplies native operations and validates the result against provider limits. Report incompatible fixed mappings or collisions before use. Never truncate two names to the same identifier.

[Container mapping](../../pillars/kor-data/src/container.rs) currently combines some names and discriminators. The [pgvector adapter](../../adapters/kor-data-pgvector/src/lib.rs) still constructs its own table names. Its [family](../../families/kor-data-vector/src/lib.rs) still accepts a tenant coordinate and refuses additional mappings. Prove the same naming contribution reaches all these operations before treating this design as implemented.

### A second contributor should inherit the first

* **Recycle Bin** can hide a record from live answers and allow authorized restore. The [archive example](../../poc/0/archive/README.md) chooses retention. A contributor that wants a physical transfer must arrange that operation too. Naming a partition moves no data.
* **History** might keep the prior stored value when a replacement succeeds. It can reuse Data's archive partition and choose how to identify each copy. If it promises to save both together, each covered writer needs a transaction that includes both effects. The copy must not trigger another copy of itself.

Check the commitments an operation accepts, including any the application declares for imports or administrative repair. Removing a contributor from a fresh application should remove its surface and cost. Existing data may still need an explicit handoff.

## What Koan already demonstrates

These examples come from .NET Koan at `c7dd101a8e28`. The [KoR review](../plans/delivery.md#review-before-m04) records earlier experiments.

* [Automatic choice](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Routing/DataProviderCatalog.cs#L69-L125) considers residency, direct intent and inherited defaults. [Provider ranking](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Providers/ProviderCatalog.cs#L144-L155) resolves ties. Hosts can [name the default](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Routing/DataDefaultProviderPlan.cs). [DevPortal](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/applications/DevPortal/appsettings.json#L20-L38) names four resources across three providers, including two SQLite files.
* [Tenancy](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Tenancy/Initialization/TenancyModule.cs#L22-L53) contributes a dimension. [Data](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Scope/DataScopePlan.cs#L43-L137) binds dimensions to fields, containers and sources. [Operation context](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/DataOperationContext.cs#L11-L73) captures the applicable inputs.
* [Partition and subpartition](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/EntityContext.cs#L299-L327) support replacement, nesting and clearing. [Composed names](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Data/Core/Koan.Tests.Data.Core/Specs/Naming/StorageNameParticleSpec.cs#L59-L103) include a leading tenant component and a trailing partition. [SQLite](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Data/Connector.Sqlite/Koan.Data.Connector.Sqlite.Tests/Specs/SqlitePartitionIndexNameSpec.cs#L124-L151) checks the resulting indexes.
* Koan [freezes registered sources](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/DataSourceRegistry.cs#L215-L238) and separately tests [changing the default with data](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Data/Cutover/Koan.Data.Cutover.CrossProvider.Tests/CrossProviderDefaultRouteTransitionSpec.cs#L22-L41). KoR's [database catalog](../../pillars/kor-data/src/databases/catalog.rs) and [partition selection](../../pillars/kor-data/src/container.rs) are separate implementation efforts.
