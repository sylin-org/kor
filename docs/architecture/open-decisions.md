# Open decisions, inherited composition

[Law nine](../../VISION.md#open-decisions-in-practice) · [Capability graph](capability-graph.md#from-availability-to-an-operation) · [Evidence and work before M0.4](../plans/delivery.md#review-before-m04)

These requirements guide contributors. Prelude supports [configured databases](../../pillars/kor-data/README.md#use-the-database-i-added) and [partitioning](../../pillars/kor-data/README.md#choose-a-partition). The [placement evidence](../plans/delivery.md#container-and-placement-evidence) describes where providers refuse a request. The tenant registry and History examples describe future consumers.

## Start with a personal application

```rust
todo.save().await?;
```

For a managed entity, [conventional startup](../../poc/0/document/tests/discovery.rs) finds `kor-data-mongodb` in the application’s direct dependencies. The owner supplies connection settings. Data selects the available database and uses the ordinary namespaced collection for `Todo`. No adapter registration in `main.rs`. No tenancy service, implicit tenant zero, membership lookup, tenant field, index component or filter. An ordinary application still gets identity, revisions and any checks it requested.

Now add a second database. The owner can set the default. Add Tenancy and a verified session can select a different resource. Add History and the previous version can go to an archive partition. The call above stays the same. Each change belongs to the author who made the decision.

This is a test for any capability. When Marketing asks Poster for an image, Poster can ask Media to resize it, AI to describe it and Storage to keep it. Each request inherits the applicable choices of its own provider. Marketing has no reason to know a bucket, model endpoint or customer tier. Removing Data from an image-only operation must leave that path usable.

## Give a decision an owner

Start with the simplest working convention. Open a decision when another author has a reason to vary it. Name the public input that author can supply, what it means when absent, how two answers combine and when a conflict can be detected. Use the same public vocabulary for built-in and outside contributors.

| Question | Who answers and how |
| --- | --- |
| Who is working, and for whom? | The entry point establishes verified facts. Contributors declare what each subject requires. Core carries those facts for the lifetime of the work. Missing a required fact stops that use. |
| Which resources could serve? | The capability owner considers installed providers, configured resources and the requested operation. Intersect hard requirements, including grants and existing ownership. An empty intersection is a refusal. |
| Which eligible resource serves this call? | The owner honors a compatible explicit choice, then resolves preferences and defaults. Two incompatible requirements cannot be settled by registration order. |
| Which repository and index names apply? | Data orders and encodes independent name components. Each family applies the result and checks the provider’s limits. Reject collisions and incompatible fixed mappings. |
| Which fields and records participate? | The family maps contributed fields and binds all applicable restrictions. Conjoin scope, membership and the caller's permitted query before user stages. A business invariant sees its full business scope, including relevant rows the caller cannot read. |
| What else must commit? | Data combines required effects. The family verifies that one owner can commit them together. Durable work can be recorded there. Live notifications follow commit. |
| What can the caller learn? | The entry point applies its audience and output choices. Diagnostics explain the owner, choice, conflict and remedy within that audience. Keep credentials, raw scope values and inaccessible records private. |

Make every applicable path use those decisions. Assemble stable declarations once. Bind changing inputs together for an operation before opening its resource. Reuse the result for each subquery, batch and write in that operation. A retry must respect its original ownership and recheck any authority that may have expired. A fresh watch refresh is a new use. No scan of every contributor per row, general interception loop, global priority scheme or central catalogue of possible decisions is required.

## Choose a provider and a resource

Presence establishes possibility. Configuration makes resources available. Scope determines which choices apply. Demand starts work. Permission to use or publish a result remains separate.

A host can [choose a default](../../pillars/kor-data/README.md#use-the-database-i-added) among configured locations or [construct its own bindings](../../pillars/kor-data/README.md#choose-the-store-for-this-operation). The following requirements also apply to future contributions. An owner should be able to choose MongoDB as the default provider, name two MongoDB resources `primary` and `preview`, and make `primary` the default resource. A preview job can use `preview`. The next ordinary save still uses `primary`. Installing another eligible provider must leave both explicit choices intact.

1. **Discover providers.** The [conventional launcher](../../core/kor/README.md#choose-what-participates) takes active direct dependencies as intent. An embedder can select the same contributors explicitly. A private transitive driver cannot displace a direct choice. Discovering an adapter describes what it can do without establishing connections.
2. **Describe resources.** A provider can describe the settings, validation, capabilities, credential references and provisioning options it understands. An owner can use configuration, a CLI or an optional dashboard to list and add named resources of installed kinds while the host is running. Two MongoDB URLs create two resources of one kind. Installing a SQL Server adapter would add a different set of settings. No central form needs a case for every provider.
3. **Honor existing assignments.** A record, durable allocation or in-flight command belongs to its established destination. A conflicting request fails. For a new choice, honor a required placement, then an explicit eligible request, a contextual preference, a model default and a host default, in that order. A named binding already identifies its provider. Explain a missing, forbidden or incompatible explicit selection. Never substitute an unrelated store.
4. **Elect a conventional default.** If still open, Data must be able to choose even among several eligible providers. Use a documented, reproducible rule. A baseline to test is direct choices before inherited fallbacks, then declared provider priority and stable provider ID. Allow the owner to override the result. Within a provider, use its designated default or only eligible instance. If two independent databases remain indistinguishable in intent, ask the owner to name one. Sorting connection strings cannot supply that intent.
5. **Acquire on use.** Validate fixed choices as early as possible. Validate an added resource before offering it, and reject a bad change without disturbing current users. Bind a consistent view of the inventory and grants for an operation. Drain retired handles safely. Adding a driver, changing a default or restarting a host must never silently move existing data. Reassign durable data only through a verified handoff.
6. **Let the adapter prepare storage.** An owner can [ask for availability](../../pillars/kor-data/README.md#make-storage-available) before the first request. Data resolves the same address a save would use. The family supplies its mapping and contract. The adapter knows which native operations can establish them under the location's grant. Verification on its own must leave missing storage missing. An unavailable resource, a conflicting schema and permission to create a new one are three different facts.

An installation can stay fixed while its resources change. The resource owner can keep that inventory locally. A single-user app needs no mutable directory. Changing the executable to support a new kind of provider is a different operation from adding another instance of a known kind.

## Let a session establish scope

Tenancy is one optional contributor. At startup the host knows the shared resources, dedicated capacity and provisioning options its owner has configured. It can start with no tenants. A deployment that assigns resources per customer needs an authoritative record of those assignments. Its registry must be reachable independently of the placement it resolves. An enclosing administrative scope can use Data for the registry. Opening it cannot first require a tenant lookup in that registry.

At onboarding, the owner records a grant, such as a service tier. The grant limits what the tenant may use. The owner may let the customer choose among eligible providers. Record the allocation separately, including any provisioned resource and where work can run. A tier can change without instantly migrating a database. If provisioning fails or is still pending, the request cannot fall back to shared resources.

| Example grant | How a request enters | Where an ordinary save goes |
| --- | --- | --- |
| A, B and C share everything | One application verifies the user's active membership. | One shared database and collection. Each record and query carries the relevant discriminator. |
| D has a private database | The same application accepts D's session. | D's assigned database, with the ordinary collection name and no redundant tenant field. |
| E has a dedicated deployment | Ingress directs the connection to E's deployment. That deployment verifies the session. | E's private server and database. The shared application needs no access to E's credentials. |

Normal business code never selects a tenant by passing a code to `save`. Resolve the active membership at the boundary and enter a scope. A supplied identifier alone proves nothing. A host can run concurrent scopes without changing its module graph. A background runner can query the registry for all basic-tier tenants, verify its service authority and run the same ETL once in each fresh scope. Honor placement at dispatch. Release each scope on completion or cancellation. Revocation must stop further unauthorized use or delivery.

The same grant may select private Data, a shared object store with a restricted path, a particular AI model and a Media queue. Each capability interprets its part independently. A dedicated database says nothing about the worker that renders a poster.

## Resolve placement for each use

Keep `ScopeKey<T>` about a required fact. A tenant key can have three different realizations for three customers in one running app. A fixed grade on the key cannot express those different allocations. Data and its families decide how to realize each placement. Storage and AI can make different choices for the same key.

| Where separation is established | Resource | Table or collection | Residual restriction for that dimension |
| --- | --- | --- | --- |
| None requested | Conventional | Ordinary name | None |
| Logical | Shared | Shared | Required field, matching writes, constrained reads and scoped keys |
| Container | Shared | Dedicated name component | None once exclusive use is established |
| Physical | Dedicated binding | Ordinary name | None once exclusive use is established |

Dimensions compose. In a database dedicated to D, a branch may select a collection and a region may still require a field. Keep the full logical identity for observations, caches, work, watches and handoff even if no discriminator is stored. A route alone proves no exclusivity. Two resource names can reach the same underlying data. [The routing test](../../poc/0/partitions/tests/routes.rs) intentionally puts both branches in every database. Dropping the branch restriction there would return the wrong ticket.

Preserve the scope of each guarantee. A [tenant-wide unique value](../../poc/0/partitions/tests/unique.rs) must still be unique across branch tables. A reference to a shared catalogue follows the parent's scope. Refuse a split when the available owners cannot enforce the requested rule. A different relation name in a rendered query addresses only one part of this problem.

### Partitioning belongs with Data

Data provides `partition("archive").scope(work)` to applications and [outside contributors](../../poc/0/archive/src/lib.rs). It needs no `.with(partitioning())`. With no active partition it adds nothing. Entering `archive` contributes a suffix to applicable table and collection names. Nesting `2026` selects a child of `archive`. The encoded name distinguishes that path from one component called `archive.2026`. Replacing or clearing the partition affects only that choice. Leaving the scope restores the previous choice, even on cancellation. Tenant and branch obligations survive.

The family derives the table or collection and dependent index names from the resolved components. Keep names stable and distinct under escaping, truncation and provider comparison rules. Provision, query, verify, audit, migrate and retire the same physical objects. An externally fixed name that cannot meet the request must produce a diagnostic before use.

### A second contributor should inherit the first

* **Recycle Bin** can hide a record from live answers and allow authorized restore. The [working example](../../poc/0/archive/README.md) uses a flag. [M0.3d](../plans/delivery.md#m03d-evidence) puts archive inspection and restore in the contributor. With [M0.4a](../plans/delivery.md#m04a-evidence), `delete()` asks that contributor whether it may retain the record. A refusal leaves the record live. Without retention, the SQL family can remove it permanently. Data returns the caller’s proposal on refusal. A contributor that moves deleted records to another partition must also arrange the move, retention and restoration. Naming alone moves no data.
* **History** can request a copy of the authoritative previous version on replacement. Keep its original scope, identity, lifetime and revision. Use partitioning to locate the copy. Writing the copy must not recursively request another copy of itself. If preservation is promised with the edit, both commit or both roll back. Refuse unsupported ownership before effects.

A direct save, grouped edit, command, import or administrative repair must honor the obligations it can affect. Check them against the same effective mapping at the writer boundary. A failing edit produces no history entry or announcement. Removing a contributor from a new app removes its surface and cost. Removing it from an existing deployment cannot silently discard stored history, dissolve isolation or admit incompatible writers.

## What Koan already demonstrates

These examples come from .NET Koan at `c7dd101a8e28`. The [KoR review](../plans/delivery.md#review-before-m04) records which parts Prelude has demonstrated.

* [Automatic choice](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Routing/DataProviderCatalog.cs#L69-L125) considers residency, direct intent and inherited defaults. [Provider ranking](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Providers/ProviderCatalog.cs#L144-L155) resolves ties. Hosts can [name the default](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Routing/DataDefaultProviderPlan.cs). [DevPortal](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/applications/DevPortal/appsettings.json#L20-L38) names four resources across three providers, including two SQLite files.
* [Tenancy](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Tenancy/Initialization/TenancyModule.cs#L22-L53) contributes a dimension. [Data](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Scope/DataScopePlan.cs#L43-L137) binds dimensions to fields, containers and sources. [Operation context](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/DataOperationContext.cs#L11-L73) captures the applicable inputs.
* [Partition and subpartition](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/EntityContext.cs#L299-L327) support replacement, nesting and clearing. [Composed names](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Data/Core/Koan.Tests.Data.Core/Specs/Naming/StorageNameParticleSpec.cs#L59-L103) include a leading tenant component and a trailing partition. [SQLite](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Data/Connector.Sqlite/Koan.Data.Connector.Sqlite.Tests/Specs/SqlitePartitionIndexNameSpec.cs#L124-L151) checks the resulting indexes.
* Koan [freezes registered sources](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/DataSourceRegistry.cs#L215-L238) and separately tests [changing the default with data](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Data/Cutover/Koan.Data.Cutover.CrossProvider.Tests/CrossProviderDefaultRouteTransitionSpec.cs#L22-L41). Adding named resources to a running host and making partitioning itself an ordinary contributor are KoR design goals.
