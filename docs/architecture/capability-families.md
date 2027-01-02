# What should an adapter author have to write?

[Founding laws](../../VISION.md#founding-laws) · [Open decisions](open-decisions.md) · [Who decides?](ownership.md) · [PoC 0](../plans/prototype.md)

```rust
#[entity]
pub struct Customer {
    #[unique]
    pub email: String,
}

let customer = customer.save().await?;
```

A shop wants each email address to identify at most one customer. The application author shouldn't have to design an index for every store. When someone brings a second relational database to KoR, they shouldn't have to write the code that discovers this requirement all over again.

The [first law](../../VISION.md#irreducible-declaration-in-practice) applies recursively. An author consumes the work of other contributors and can make the result available to the next author on the same terms. A family is a framework for authors who share a particular set of concepts. It supplies working defaults and tests, alongside the contracts its members implement.

The [eighth law](../../VISION.md#make-intent-executable-in-practice) also applies at the family boundary. Ask a new provider author to state what their engine can do. Let them try the ordinary case and then replace one default. For instance, a Storage author can supply a native copy when the source and destination allow it. The caller still asks for a copy. Test that a provider inheriting the streaming path keeps the same bytes and handles a failed transfer. Expose a provider difference to callers only when it changes a choice or an observable promise.

Under the [ninth law](../../VISION.md#open-decisions-in-practice), a family owns the choices that depend on its shared concepts. It offers a meaningful default and a public way to contribute another choice. An adapter author inherits those choices. A contributor using that adapter can offer the combination to the next author without asking them to reconstruct it.

The [customer test](../../poc/0/relational/tests/unique.rs) exercises that boundary on SQLite and PostgreSQL using the same declarations.

## One declaration through the rings

| Ring | What the author knows | What the next author gets |
| --- | --- | --- |
| Application | What counts as the same email, which customers compete and how to handle a duplicate | One business requirement, including any explicit scope or normalization |
| Data | Key, applicable contributions and declared rules | A logical mapping and the uniqueness requirement that covered writers must honor |
| Relational | How to map the key to columns, account for scope, name a constraint and compare it with the catalog | A proposed table and index definition, a schema comparison and a reusable conformance suite |
| SQLite or PostgreSQL | Its catalog, identifier rules, physical representations, supported DDL, contention and error behavior | A binding that can install or verify the constraint when authorized and report the same logical conflict |

Suppose the shop already owns a table called `buyers`. Its explicit mapping wins over the conventional name. A managed store can apply a permitted schema change. On an externally managed store the family reports what's missing and leaves the table alone. Reopening a compatible store with the same mapping should yield an empty change plan.

In the current code, `#[unique]` marks one required field. [Data](../../pillars/kor-data/src/provider.rs) exposes it through the LinqR column. [Relational](../../families/kor-data-relational/src/mapping.rs) derives the constraint and checks the actual catalog. The [document family](../../families/kor-data-document/README.md) maps field paths, and the [MongoDB adapter](../../adapters/kor-data-mongodb/README.md) checks native indexes and validators.

The [branch test](../../poc/0/partitions/tests/unique.rs) asks for uniqueness across branches within an account. A global constraint would reject unrelated accounts. Separate per-branch constraints would allow duplicates. That requirement belongs to the example. The [entity macro](../../core/kor-macros/src/entity.rs) takes the dimension from the declaration. The example explicitly names the account coordinate with `#[unique("tenant")]`.

A uniqueness requirement and an index suggestion can lead to similar SQL. A suggestion can remain unapplied. Uniqueness needs an enforcement path that survives competing writers. A preflight lookup followed by an unguarded insert fails that test. If the requested equality or scope cannot be enforced, explain the mismatch before accepting writes that rely on it.

## What counts as swappable?

Take the same compiled application and run it once with a SQLite file and once with a PostgreSQL database. The host selects a binding at startup. Only its connection settings and provisioning change. The entity, contributing rules, queries, commands and error handling stay the same. A build that needs only one adapter can leave the other out.

Both adapters are required implementations of the [shared relational contract](../plans/prototype.md#p1b--swap-sqlite-and-postgresql). Each runs the same suite against an independent expected result. An operation missing on either side fails that comparison. A provider-specific extension is a separate opt-in. The ordinary PostgreSQL tests must run without pgvector.

Data defines the operation. A family shares its mapping and execution strategy. Native adapters can use different locks, SQL and physical types. Compare the requested effects, conflicts and ordering. Expect an ordering only where the caller requested one.

A [placement test](../../poc/0/partitions/tests/routes.rs) makes several databases available in one running host. A contributor explicitly chooses a store based on membership. It can change the selection before a pending save executes. An ordinary save follows that selection even if the value came from another database. Neither adapter needs to interpret the membership.

Selecting another store leaves existing data where it is. Moving an existing deployment requires an [explicit handoff](../plans/prototype.md#p1-offline-handoff-evidence), including a way to stop former writers. A [transaction](../../poc/0/partitions/tests/together.rs) requires one owner, even on a single engine.

## Who chooses the destination?

An application should need no configuration when conventions can supply the whole answer. The [MongoDB example](../../poc/0/document/tests/discovery.rs) shows the intended discovery of a direct adapter dependency. Its host explicitly declares the model, supplies connection and database settings and permits creation. The test saves and reopens a record. A [separate test](../../poc/0/document/tests/resources.rs) inspects the BSON and native indexes in the selected database. An application can also supply [named stores](../../pillars/kor-data/src/route.rs) directly.

The following tests apply to the target design.

| Decision | Who supplies the answer? |
| --- | --- |
| Which provider can serve new work? | Honor the application's choice subject to the operation's requirements. When it leaves the choice open, the capability owner supplies a deterministic default even with several eligible providers. For example, use documented priority and break ties by stable provider ID. Explain the choice. Incidental discovery order has no say. |
| Which database or library? | The host or a contributor supplies named resources. Use an explicit choice, a designated default or the sole eligible resource. If several remain and no convention can safely identify the destination, ask for that one decision. |
| What changes while the app runs? | A contributor can update the inventory of named resources for an installed provider. Resolve new requests against that inventory without rebuilding the module graph. Preserve existing allocations. Report an unavailable chosen destination. A fresh save can follow a changed default. |

[Administration](../plans/delivery.md#m03f-evidence) needs this same selection. An owner can ask `db.at(home).verify::<Todo>()` to inspect a mapping or `db.at(home).make_available::<Todo>()` to prepare it under the existing creation grant and check the result. For example, SQL supplies the table definition. SQLite knows when the connection may create a file. Neither an application nor a dashboard needs a native setup script.

An explicit choice that cannot satisfy the operation gets a refusal. A new provider winning the default for fresh work leaves the existing catalog where it is. Changing its home needs an explicit [handoff](../plans/prototype.md#p1-offline-handoff-evidence).

## Which dimensions does a store separate?

A fresh application should need only a destination and ordinary names. A History contributor could choose an [archive partition](open-decisions.md#partitioning-belongs-with-data). [Tenancy](tenancy.md) could supply both a database allocation and an object path. Core carries the environment. Each operation consumes the applicable decisions through public contracts.

In the [attachment example](../../poc/0/branches/src/lib.rs), two ordinary functions supply the same account and membership to Data and to the attachment directory. [SQL mapping](../../families/kor-data-relational/src/mapping.rs) moves a discriminator into a table name only when the contributor explicitly requests this. Choosing a database leaves the declared layout intact. Existing layouts that used an implicit tenant require migration.

For each dimension, the host or its contributor chooses the required separation. The family maps it on the selected binding. The adapter verifies what the provider can enforce.

| Separation | What distinguishes records? |
| --- | --- |
| Logical | Shared table or collection with a required row or document key. Apply it before the first caller stage and on every write. |
| Container | A dedicated table or collection for that value within its parent scope. Provisioning, queries, writes and audits use the same resolved container. |
| Physical | A dedicated database or store for that value. The operator provisions and authorizes the allocation. Two store names can lead to the same database. |

A customer can have a dedicated database with separate live and archive tables. Conversely, the [routing test](../../poc/0/partitions/tests/routes.rs) puts both branches in every database with the same ticket ID. That contributor requires separation within each store. A simple [business filter](scope-and-destinations.md#a-branch-is-part-of-the-business) on a shared ticket makes a different request.

The framework resolves resource names through the applicable contributors. Data and the family compose the naming convention, explicit mapping and any partition components for tables, collections and indexes. The adapter validates native constraints and uses those names. Provisioning, queries, writes and verification should all agree. If separate indexes would divide a required uniqueness check, the owner needs a common enforcement mechanism or a refusal.

## The capability matrix

Each family owns the decisions that make sense in its vocabulary. Adding a family requires no new case in a central enumeration.

| Area | Family | Defaults the family can supply | What the adapter still knows |
| --- | --- | --- | --- |
| Data | Relational | Tables, columns, constraint and index planning, joins, schema comparison | Dialect, catalog, driver, locking and transactional execution |
| Data | Document | Collection names, embedded paths, missing versus null values, document mapping | Native formats, path operators, update semantics and atomic boundaries |
| Data | Key-value | Key encoding, namespace composition and value encoding | Key limits, native conditional writes, expiry precision and scan behavior |
| Data | Vector | Vector space shape, dimensions, distance conventions and the meaning of a returned score | Supported metrics, native filters, index creation, visibility and search behavior |
| Storage | Object storage | Streamed copy when reading and writing preserve the requested semantics | Opening objects, conditional publication, native limits and copy operations |
| AI | A compatible inference protocol | Request and response mapping for supported operations | Authentication, model capabilities, limits and protocol differences |

A table view or stored routine can be an optional relational capability. A provider supporting ordinary tables needn't implement either. A KoR `#[view]` is an application projection and doesn't require a database view. Similarly, a vector search adapter can return ranked IDs without becoming a general entity store. Data can load the corresponding records through another binding.

The two directions matter. Specializing a family lets an adapter inherit behavior. Composing independent capabilities lets a contributor offer something new. A store can add ranged reads alongside ordinary reads. A replication contributor can consume two stores and offer one store to its callers. Neither change needs a place in every provider's base trait.

Families can specialize further. A Storage contributor could supply an S3-compatible family on top of object storage. A provider that follows the protocol exactly may need only connection settings. If the existing binding already expresses those settings, adding a provider should require no new crate.

## What the Rust boundary buys us

```rust
// Illustrative relationship between public contracts
pub trait DocumentDatabaseAdapter: DatabaseAdapter {
    type Collection;

    fn collection(&self, name: &CollectionName) -> Result<Self::Collection>;
}
```

A supertrait lets the family rely on a smaller contract. Keep `DatabaseAdapter` to facts shared by all participating families, such as the binding's identity. Put record reads, writes and query execution on the contracts that can actually perform them. A read-only source should never need a placeholder write method.

The family consumes the framework's resolved collection name and passes it to the adapter. Supertraits express requirements. The family has to ship the code that does the work. A function or default method is often enough. When adapters can specialize an operation, leave a public way to do so. A blanket implementation that prevents a downstream override defeats that purpose.

The same rule applies to family authors. An outside team must be able to add a graph family using public Data contracts. If it needs a new fact, first ask which layer already knows it. A family shouldn't need private access to the entity macro or a new entry in a KoR-owned provider switch.

## One provider can have several adapters

```text
PostgreSQL record adapter  →  Relational  →  Data
pgvector search adapter    →  Vector      →  Data
```

The [gallery](../../poc/0/colors/README.md) uses these bindings independently. A PostgreSQL record application should work without vector dependencies or provisioning. Losing vector search should affect only the operations that need it.

[Vector](../../families/kor-data-vector/src/lib.rs) supplies the physical index name. [Search](../../poc/0/search/src/index.rs) starts from the effective Data resource. [pgvector](../../adapters/kor-data-pgvector/src/lib.rs) validates the supplied identifier and native shape. A fixed space still refuses an ambiguous binding. Full per-coordinate execution is an [R2 question](../plans/realignment.md).

A shared server, pool or credential says nothing about whether two operations commit together. An indivisible operation needs one actual transaction owner. Otherwise the application can choose an explicit workflow with its own recovery rules. See [transaction outcomes](work-and-outcomes.md#a-transaction-adds-one-promise).

## What a default may promise

| Request | Reusable implementation | When it must stop |
| --- | --- | --- |
| Copy an object | Read the selected bytes and write them to the destination. Use a native copy when it honors the same conditions. | A required identity, metadata guarantee, destination condition or transfer boundary would be lost. |
| Fetch several records | Issue individual reads when allowed. A native batch can replace them. | The caller needs one snapshot and the reads cannot share it, or the fallback exceeds the agreed budget. |
| Search the nearest permitted items | Push the required scope into a compatible search operation. | Searching globally and then filtering the top results would change the answer. |
| Deliver a complete reply | A complete reply can be delivered in one chunk to a consumer that accepts it. | A caller requires incremental output before completion. |

Check the actual binding, including the mapping, available features, permissions and requested operation. A faster override inherits the same tests. A caller may explicitly choose a weaker or more expensive contract where one is offered. Never select it silently. Keep each decision where the relevant facts live. Explain the selected implementation and any unmet requirement from those same facts.

## The LinqR boundary

The [foundation](capability-graph.md#where-linqr-fits) uses LinqR for inspectable rules, questions and event routing. A family can reuse supported lowering and compilation. Check the emitted operation against the actual provider.

The [SQL read path](../../families/kor-data-relational/src/execute.rs) can render a question against an alias and apply the resolved table name in the surrounding statement. The [writer](../../families/kor-data-relational/src/write.rs) and administrative paths need the same mapping.

KoR owns its database adapters and their execution paths. Connect them directly to the appropriate database libraries. No LinqR database adapter is a dependency, wrapper, fallback or reference implementation for KoR. If useful compiler logic is coupled to a driver, isolate the reusable part upstream on its own merits. Keep transactions, connection lifetimes, native codecs, schema inspection and error translation with the KoR implementation that knows the provider.

## Evidence from Koan

These examples explain the design choices. They describe the .NET implementation at `c7dd101a8e28`.

- Koan's [common adapter factory](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Abstractions/IAdapterFactory.cs#L5-L20) shares discovery and routing. Its [record store](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Abstractions/Stores/IDataStore.cs#L10-L30) and [vector store](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Vector.Abstractions/Stores/IVectorStore.cs#L7-L20) have different primitives. [MongoDB Atlas Vector](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Connectors/Data/Vector/MongoAtlasVector/MongoAtlasVectorAdapterFactory.cs#L23-L31) reuses the Mongo client through a separate factory.
- The [relational schema orchestrator](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Relational/Orchestration/RelationalSchemaOrchestrator.cs#L170) chooses index names and [requests creation](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Relational/Orchestration/RelationalSchemaOrchestrator.cs#L510). [SQLite](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Connectors/Data/Sqlite/SqliteProvider.Ddl.cs#L135) supplies the provider syntax.
- [Storage](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Storage/StorageService.cs#L130-L180) can compose a copy or select native copy. A [replicated provider](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Storage/Replication/ReplicatedStorageProvider.cs#L24-L78) consumes two stores and itself supplies the store contract. A caller can use that composition as a single store.
- [Chat streaming](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.AI/Contracts/Adapters/IChatStream.cs#L6-L13) refines chat, while [embedding](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.AI/Contracts/Adapters/IEmbed.cs#L8) stands alone. [ONNX](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Connectors/AI/Onnx/OnnxEmbeddingAdapter.cs#L20) can contribute embeddings without having to provide chat.
