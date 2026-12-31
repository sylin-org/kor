# What does it mean to save artwork?

[Study index](2026-12-29-preliminary/README.md) · [Contributor sovereignty](contributor-sovereignty.md) · [Prototype epic](../plans/prototype.md) · [Revision 8 save contract](../architecture/decisions.md#saving-a-value)

```rust
let artwork = ai::imagine("A lighthouse at sunset").await?;
let artwork = artwork.save().await?;
```

An illustrator expects to find that artwork again tomorrow, by its identity or by searching its name and characteristics. A file left somewhere in a bucket would answer only half the request. Saving the artwork should preserve the content and enough structured information to recognize, query and reopen it.

This is a proposed KoR experience. The Rust snippets are design sketches. The prototype must earn the machinery behind them. No change to the [seven laws](../../VISION.md#nine-founding-laws) or decision ledger is implied.

## One verb, a choice of destination

```rust
// Use the default library.
let saved = artwork.save().await?;
```

```rust
// Choose a library for this save.
let saved = artwork.save().to(&library).await?;
```

```rust
// Give related work a common default.
let cover = library.scope(async {
    thumbnail.save().await?;
    artwork.save().await
}).await?;
```

These examples are alternatives. The scoped call sets a temporary destination for compatible work within the current [application root](../architecture/capability-graph.md#app-establishes-the-root-scope). It grants no additional access. Each save is independent.

Rust's [async builder pattern](https://doc.rust-lang.org/std/future/trait.IntoFuture.html#async-builders) makes the first two spellings plausible. A pending operation can accept a destination before it is awaited. This gives the author one verb without named arguments or a special context keyword. Compare it with the earlier `.save_to(&library)` sketch in the prototype. Keep a single explicit spelling. Reject the builder if its costs outweigh what it buys.

For a **new selection**, try the following order among eligible destinations.

1. An explicit choice on this operation.
2. The nearest applicable scoped default.
3. The application's configured default for this subject or role.
4. An unambiguous framework convention.

A binding that the application requires is a constraint on the choices above. If a named destination is missing, incompatible or outside the active authority, explain the conflict before writing. Do not quietly substitute another destination. The caller's payload cannot select a destination the application never offered.

Resolve the choice when the operation executes and keep it stable across retries. Test nesting, cancellation and concurrently executing tasks. A scope for artwork cannot by accident redirect a customer's database or a model request. Other pillars may reuse the selection convention if it fits their semantics.

### What the receiver contributes

| Expression | Meaning |
| --- | --- |
| `artwork.save()` on a fresh, independently saved image | A media library records the content and searchable metadata and returns a result that can reopen this asset. |
| `poster.save()` with an owned image | Data persists the poster and its owned state. The application can retrieve the image through the poster. No separate catalog entry is implied. |
| `poster.save()` with a reference to an existing artwork | Persist the relationship. The referenced artwork has its own lifecycle. |
| `tracked.save()` after editing a loaded entity | Match that observation's identity, route, scope and revision. A destination override cannot turn an edit into a move, copy or upsert. |

A contributor can make a plain image independently saveable without requiring every transient image to carry an entity ID. An independent save of a poster's image should not silently edit the poster. Whether the returned asset is itself a managed entity or a smaller library reference is a prototype question. An entity follows [ADR-004](../architecture/decisions.md#saving-a-value). A low-level object receipt alone cannot represent a tracked entity.

The verb belongs to the subject. Media can define what persists for an image. Data owns the write for a managed entity. Storage should not install a competing `.save()` on every value that can yield bytes. Adding a crate must leave an existing call unambiguous.

Suppose the caller wants to keep the artwork separately and still render the poster.

```rust
let saved = poster.artwork.save().await?;
let title = poster.title.as_str();
render(&poster);
```

If saving consumes the field, Rust can still allow access to the title while rejecting `render(&poster)`. Try borrowing a reusable image and measure whether that forces a full copy. A stream that can be read only once may require ownership.

## Three decisions that can vary independently

```rust
#[entity]
pub struct Poster {
    pub title: String,
    pub artwork: Image,
}
```

Here the artwork is part of the poster. Replacing it is an edit to the poster. A different domain might deliberately manage an artwork collection.

```rust
#[entity]
pub struct Artwork {
    pub title: String,
    pub image: Image,
}

#[entity]
pub struct Exhibition {
    pub featured: Id<Artwork>,
}
```

An exhibition can change its selection without changing the artwork. Two works with identical bytes can have different titles, owners and histories. One stored copy of the bytes can serve both if the storage implementation supports sharing.

| Decision | Question | Owner |
| --- | --- | --- |
| Identity | Can someone refer to this work independently? | Domain author or the library explicitly asked to catalog it |
| Ownership | Who replaces it, retains it and decides when its business life ends? | The aggregate or the referenced subject |
| Placement | Where are the metadata and bytes realized, and how can we read them again? | Host bindings and the responsible Data, Media and Storage contributors |

A storage key is a physical locator. Turning an inline field into a reference to stored bytes does not create an `Id<Artwork>` relationship. Likewise, a database BLOB can hold the content of a fully independent asset.

## One model across several deployments

| Illustrative deployment | Structured record | Content |
| --- | --- | --- |
| SQLite on a laptop | Poster ID, title, format, dimensions and size | Binary column in the same database |
| PostgreSQL and S3 | Same business fields and a private locator for the exact content | Object in the selected bucket |
| MongoDB and a local store | Nested artwork metadata and a private locator | File under the selected storage binding |

The application still calls `poster.save().await?`. The same choice applies to a plain `Document { title: String, content: Blob }` without Media or AI. A host may choose inline content, an external store or an inline size limit with overflow elsewhere. A field-specific choice such as archiving document content should not force every other binary field into that archive.

For example, a publisher can bind `Poster.artwork` to the library and keep `Poster.approval_scan` inline. The Media author knows how to expose an image's bytes, format and dimensions. The publisher knows which field should go to the library. Data knows which poster version will own the result. No participant needs to know all three facts. A named library can itself use a database today and an object store tomorrow.

A query for landscape posters should read dimensions without downloading every image. A complete editable read must preserve the content, even if it opens the bytes lazily. A projection of titles is still a projection. A persisted field, a queryable characteristic and a permitted response remain [distinct decisions](../architecture/decisions.md#persisted-queryable-and-permitted-state).

### What happens when the default changes?

Save a poster to a local library on Monday. On Tuesday, change the default to a cloud library. A new poster follows Tuesday's default. Monday's asset must still open from its recorded library. A read cannot guess where the bytes went from today's configuration.

Changing the physical layout **within** Monday's library is a separate operation. A cutover can copy content, verify it, switch its locator conditionally and retire the old copy when safe. A concurrent edit wins over a stale maintenance copy. Moving identical bytes should not publish a new poster or trigger another critique. A change of entity route still follows the tracked write rules.

### What happens when a save fails?

Inline storage can sometimes share one database transaction. An external object service and a database have different commit owners. [ADR-013](../architecture/decisions.md#6-revision-8-decision-ledger) still applies. The host must explicitly choose a workflow for this combination. The prototype should test one possible composition.

1. Prepare immutable, independently addressable content before publishing the new reference. Keep external I/O outside the database write lock.
2. Inside the owning transaction, recheck the observation, apply the invariants and record the new reference and any required cleanup work. The previously committed reference remains usable on failure.
3. Reconcile unused preparations and retired content safely after interruptions. Protect pending and shared references. Resolve an unknown commit outcome before treating a candidate as abandoned.

This can make a complete version visible through KoR while an unreferenced object still needs cleanup. An application requiring an indivisible commit across independent stores needs an explicit refusal. The prototype should compare this cost with the simple inline path.

## The minimum machinery to investigate

| Responsibility | Start with | Evidence that more is needed |
| --- | --- | --- |
| Give a subject its verb | Ordinary Rust methods or an extension trait owned by the contributor | Two compatible contributors cannot coexist without ambiguous calls |
| Choose a destination | Explicit binding and scoped defaults for that operation | Repeated routing logic or context leaking between independent operations |
| Describe a value | Its existing type, Media's facts and LinqR field metadata | A projection or complete save loses an essential fact |
| Store and reopen content | Data's native binary mapping or Storage's public content operations | The same logical field cannot move between supported layouts without domain edits |
| Coordinate consequences | Data's existing transaction boundary and durable reconciliation where needed | A stale edit, crash or shared reference causes content loss |

Data may ask Storage to hold a field. A Storage adapter may itself use a database. Keep the dependency direction explicit. A database-backed object writer can use a native binary operation without re-entering the managed entity save that requested it. [Capability families](../architecture/capability-families.md) can share the stream-copy behavior across stores while leaving physical execution to an adapter. Sharing a verb or a client confers no transaction guarantee.

[Koan's SQLite mapping](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Connectors/Data/Sqlite/SqliteProvider.Dialect.cs#L116), [owned blob reference](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Storage/Model/BlobRef.cs#L19), [media reference](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Media.Core/Model/MediaRef.cs#L12) and [replacement and rollback specifications](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Media/Koan.Media.Web.Tests/BlobRefMediaRefAndGcSpec.cs#L64) are precedents at `c7dd101a8e28`. They demonstrate separate building blocks. Transparent placement of the same KoR field across those layouts remains to be demonstrated.
