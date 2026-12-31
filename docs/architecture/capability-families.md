# What should an adapter author have to write?

[First founding law](../../VISION.md#irreducible-declaration-in-practice) · [Decision ledger](decisions.md#6-revision-8-decision-ledger) · [PoC 0](../plans/prototype.md)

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

This is the adopted division of responsibilities under ADRs 001, 005, 013, 017 and 018. The [outside customer test](../../poc/0/relational/tests/unique.rs) exercises this declaration and save on both relational adapters. [PoC 0](../plans/prototype.md) keeps the other families and guarantees separate.

## One declaration through the rings

| Ring | What the author knows | What the next author gets |
| --- | --- | --- |
| Application | What counts as the same email, which customers compete and how to handle a duplicate | One business requirement, including any explicit scope or normalization |
| Data | Identity, persisted state, relationships, scope and legal changes | The logical key and uniqueness requirement that every participating writer must honor |
| Relational | How to map the key to columns, account for scope, name a constraint and compare it with the catalog | A proposed table and index definition, a schema comparison and a reusable conformance suite |
| SQLite or PostgreSQL | Its catalog, identifier rules, physical representations, supported DDL, contention and error behavior | A binding that can install or verify the constraint when authorized and report the same logical conflict |

Suppose the shop already owns a table called `buyers`. Its explicit mapping wins over the conventional name. A managed store can apply a permitted schema change. On an externally managed store the family reports what's missing and leaves the table alone. Reopening a compatible store with the same mapping should yield an empty change plan.

In Prelude, `#[unique]` marks one required field. [Data](../../pillars/kor-data/src/provider.rs) makes that requirement available to any family through the LinqR column. [Relational](../../families/kor-data-relational/src/mapping.rs) groups the mapped field with the tenant. An [additional branch](../../poc/0/partitions/tests/unique.rs) can separate records while their addresses remain unique across that tenant. Each driver reads its own catalog. A database-wide constraint on email would incorrectly exclude another tenant. A partial constraint could admit duplicates. Both fail verification. The [document family](../../families/kor-data-document/README.md) takes the same field note and groups an embedded path with the tenant. The [MongoDB adapter](../../adapters/kor-data-mongodb/README.md) verifies both the native compound index and the collection validator.

A uniqueness requirement and an index suggestion can lead to similar SQL. A suggestion can remain unapplied. Uniqueness needs an enforcement path that survives competing writers. A preflight lookup followed by an unguarded insert fails that test. If the requested equality or scope cannot be enforced, explain the mismatch before accepting writes that rely on it.

## What counts as swappable?

Take the same compiled application and run it once with a SQLite file and once with a PostgreSQL database. The host selects a binding at startup. Only its connection settings and provisioning change. The entity, contributing rules, queries, commands and error handling stay the same. A build that needs only one adapter can leave the other out.

Both adapters are required implementations of the [shared relational contract](../plans/prototype.md#p1b--swap-sqlite-and-postgresql). Each runs the same suite against an independent expected result. An operation missing on either side fails that comparison. A provider-specific extension is a separate opt-in. The ordinary PostgreSQL tests must run without pgvector.

The family owns the meaning of a successful save, conflict and query result within Data's contract. The adapters can use different locking strategies, SQL and physical types. A test can inspect how the engine did the work without requiring identical plans, row order without an explicit sort, or matching private revision numbers.

[M0.3b](../plans/delivery.md#composition-in-m03) adds a second test. Keep both databases available in one running host. Resolve a ticket in East against SQLite and one in West against PostgreSQL. The application chooses the allowed placements. Data binds the operation to a particular source. Each family supplies its mapping, and the selected adapter must support the requested work. Neither adapter needs to know how this application decides which branch is active. The [running host](../../poc/0/partitions/tests/routes.rs) changes West’s store without restarting East. A [grouped edit](../../poc/0/partitions/tests/together.rs) requires one connection factory, even on a single engine.

Selecting another store never copies data. A tracked edit belongs to the binding that issued its observation. Moving an existing application requires an [explicit handoff](../plans/prototype.md#p1-offline-handoff-evidence), including a way to stop the former writers. A return to the original provider must carry the intervening edits and reject handles from the earlier deployment.

## The capability matrix

Each family owns the decisions that make sense in its vocabulary. Adding a family requires no new case in a central enumeration.

| Area | Family | Defaults the family can supply | What the adapter still knows |
| --- | --- | --- | --- |
| Data | Relational | Tables, columns, constraint and index planning, joins, schema comparison | Dialect, catalog, driver, locking and transactional execution |
| Data | Document | Collection names, embedded paths, missing versus null values, document mapping | Native formats, path operators, update semantics and atomic boundaries |
| Data | Key-value | Key encoding, namespace composition and value encoding | Key limits, native conditional writes, expiry precision and scan behavior |
| Data | Vector | Vector space shape, dimensions, distance conventions and the meaning of a returned score | Supported metrics, native filters, index creation, visibility and search behavior |
| Storage | Object storage | Streamed copy when reading and writing preserve the requested semantics | Opening objects, conditional publication, version selection and native copy |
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

The family resolves the collection name from an explicit mapping or its convention, then calls the adapter with that name. Supertraits express requirements. The family has to ship the code that does the work. A function or default method is often enough. When adapters can specialize an operation, leave a public way to do so. A blanket implementation that prevents a downstream override defeats that purpose.

The same rule applies to family authors. An outside team must be able to add a graph family using public Data contracts. If it needs a new fact, first ask which layer already knows it. A family shouldn't need private access to the entity macro or a new entry in a KoR-owned provider switch.

## One provider can have several adapters

```text
PostgreSQL record adapter  →  Relational  →  Data
pgvector search adapter    →  Vector      →  Data
```

The [gallery](../../poc/0/colors/README.md) exercises these two bindings independently. Each adapter can use the same PostgreSQL client infrastructure. Installing the record adapter alone must leave vector dependencies and provisioning out of the application. The application can also choose a different vector provider. Losing vector search should affect only operations that require it.

A shared server, pool or credential says nothing about whether two operations commit together. An indivisible operation needs one actual transaction owner. Otherwise the application can choose an explicit workflow with its own recovery rules. See [ADR-013](decisions.md?plain=1#L363).

## What a default may promise

| Request | Reusable implementation | When it must stop |
| --- | --- | --- |
| Copy an object | Read the selected version and write it to the destination. Use a native copy when it honors the same conditions. | A required version, metadata guarantee, destination condition or transfer boundary would be lost. |
| Fetch several records | Issue individual reads when allowed. A native batch can replace them. | The caller needs one snapshot and the reads cannot share it, or the fallback exceeds the agreed budget. |
| Search the nearest permitted items | Push the required scope into a compatible search operation. | Searching globally and then filtering the top results would change the answer. |
| Deliver a complete reply | A complete reply can be delivered in one chunk to a consumer that accepts it. | A caller requires incremental output before completion. |

Check the actual binding, including the mapping, available features, permissions and requested operation. A faster override inherits the same tests. A caller may explicitly choose a weaker or more expensive contract where one is offered. Never select it silently. Keep each decision where the relevant facts live. Explain the selected implementation and any unmet requirement from those same facts.

## The LinqR boundary

The [foundation](capability-graph.md#where-linqr-fits) already uses LinqR in its design for rules, observations and event routing. Database execution is one use of those questions.

LinqR owns typed questions and query semantics. KoR can reuse [physical lowering](https://github.com/sylin-org/LinqR/blob/c5340a48be85303570ecc5c64bfce6265b8c4d35/storage/linqr-store/src/plan/lower.rs#L397), [relational compilation](https://github.com/sylin-org/LinqR/blob/c5340a48be85303570ecc5c64bfce6265b8c4d35/storage/linqr-store/src/sql/chunks/query.rs#L276) and [predicate compilation](https://github.com/sylin-org/LinqR/blob/c5340a48be85303570ecc5c64bfce6265b8c4d35/storage/linqr-store/src/sql/chunks/predicate.rs#L5) from LinqR 0.4.1 where they preserve the required behavior. Verify the emitted operation on the actual backend. Compilation alone establishes neither provider support nor isolation.

KoR owns its database adapters and their execution paths. Connect them directly to the appropriate database libraries. No LinqR database adapter is a dependency, wrapper, fallback or reference implementation for KoR. If useful compiler logic is coupled to a driver, isolate the reusable part upstream on its own merits. Keep transactions, connection lifetimes, native codecs, schema inspection and error translation with the KoR implementation that knows the provider.

## Evidence from Koan

These examples explain the design choices. They describe the .NET implementation at `c7dd101a8e28`.

- Koan's [common adapter factory](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Abstractions/IAdapterFactory.cs#L5-L20) shares discovery and routing. Its [record store](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Abstractions/Stores/IDataStore.cs#L10-L30) and [vector store](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Vector.Abstractions/Stores/IVectorStore.cs#L7-L20) have different primitives. [MongoDB Atlas Vector](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Connectors/Data/Vector/MongoAtlasVector/MongoAtlasVectorAdapterFactory.cs#L23-L31) reuses the Mongo client through a separate factory.
- The [relational schema orchestrator](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Relational/Orchestration/RelationalSchemaOrchestrator.cs#L170) chooses index names and [requests creation](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Relational/Orchestration/RelationalSchemaOrchestrator.cs#L510). [SQLite](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Connectors/Data/Sqlite/SqliteProvider.Ddl.cs#L135) supplies the provider syntax.
- [Storage](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Storage/StorageService.cs#L130-L180) can compose a copy or select native copy. A [replicated provider](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Storage/Replication/ReplicatedStorageProvider.cs#L24-L78) consumes two stores and itself supplies the store contract. A caller can use that composition as a single store.
- [Chat streaming](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.AI/Contracts/Adapters/IChatStream.cs#L6-L13) refines chat, while [embedding](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.AI/Contracts/Adapters/IEmbed.cs#L8) stands alone. [ONNX](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Connectors/AI/Onnx/OnnxEmbeddingAdapter.cs#L20) can contribute embeddings without having to provide chat.
