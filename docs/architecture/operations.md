# KOR-ADR-020 · Compose operations before execution

**Accepted direction for exploration, testing and implementation.** This extends [KOR-ADR-019](contribution.md) under the [founding laws](../../VISION.md#founding-laws). The [implementation mandates](../plans/operations.md) set out the experiments. The [first implementation](../study/scoped-operations/README.md) supports the Data calls and prepared previews below. The longer image pipeline remains a sketch.

## Start with the operator's request

[ADR-021](execution.md) leaves session and commit granularity to eligible providers for an ordinary composed write. The [provider study](../study/provider-execution/README.md) records the consequences for progress and recovery.

“Save all completed todos from the preparation partition in cold storage.”

```rust
Todo::query(|t| t.completed)
    .with(partition("prep_for_cold"))
    .save()
    .with(store("cold_storage"))
    .await?;
```

The query describes the records. The first choice belongs to the read. The second belongs to the write. The caller asks for a copy by composing familiar operations. A new transfer vocabulary, a loop over rows and a caller-managed buffer would each need an independent reason to exist.

**Let each operation carry its own choices and remain composable until execution.** Give a choice on one operation the same meaning as a block scoped around that operation. Preserve the ordinary call when the author has nothing to add.

```rust
todo.save().await?;
todo.save().with(store("cold_storage")).await?;

let staged = Todo::all().with(partition("prep_for_cold"));
staged.insert().with(store("cold_storage")).await?;
```

Preparing `staged` starts no read. Awaiting it directly would request the ordinary collection. Composing a write first lets the implementation consume the source incrementally or execute eligible work natively. Preserve `save` as create or replace and `insert` as refusal on an occupied key. Neither removes the source.

## Give each operation its own environment

Read and write inherit the same enclosing facts, including the caller's authority. Each then applies only its own choices. The private read partition above must never leak into the write. An enclosing partition still applies to both unless explicitly changed or cleared. A plain entity carries its fields and key. It never silently redirects a later save to the place where it was read.

A **named source** such as `cold_storage` can have its own adapter, connection, per-model mapping and indexes. A **partition** refines a location within a source. The same text can name either. A business property such as branch remains a query filter. Each endpoint applies its own declared access rules. Naming a store grants no authority to use it.

Keep the participant's contribution small. [Tenancy](tenancy.md) supplies a database setting and an optional prefix. The family interprets the model name. The adapter validates and executes the effective mapping. An independent search contributor can request a vector index without knowing where to store it.

## Resolve through overlays

At boot, the host can retain conventions and checked declarations per model and adapter. At sign-in the solution resolves each authorized setting through tenant, tier and solution defaults. A session can replace the default store and thereby change the selected adapter. A nested partition can change only the path. A catalog need only materialize entries that have a consumer.

| Effective decision for Todo | Boot default | Company A session | Nested partition |
|---|---|---|---|
| Source | default | enterprise | inherited |
| Adapter | MongoDB | SQLite | inherited |
| Logical name | `data.schedule.todo` | inherited | inherited |
| Prefix | none | `a1` | inherited |
| Path | empty | inherited | `cold_storage` |
| Physical name after use | `data.schedule.todo` | `a1_todo` | `a1_todo_cold_storage` |

The logical labels `storage.adapter.identifier` and `storage.name.physical` describe questions an author can ask. They require no global registry of strings. Model three distinct states for a decision in a layer.

| Local state | Lookup |
|---|---|
| Absent | Inherit the applicable parent answer. |
| Pending | Stop inheritance. Resolve here on demand. Failure cannot expose the parent's answer. |
| Resolved | Reuse the answer while valid. An intentional `None`, such as a dedicated store's absent prefix, is a complete answer. |

When assignment is a condition of admission, the contributor refuses an unresolved sign-in. Without an active contribution the deployment choices still apply. A session cannot fall back to the boot store when its selected store disappears. Priority 0 for a default and 100 for a session illustrate precedence. The recipient owns the actual combination rule. Data orders particles by position. Media intersects constraints. A priority cannot overrule a mandatory restriction.

**Retain a decision with the owner of its validity.** Reuse finalized inputs. Keep a changing request editable until materialization. A language change should cost no extra name rendering. An adapter change must select the correct name even if the prefix stays the same. The author of a derived decision knows its dependencies. Tenancy must never maintain a list of downstream caches to invalidate. A cached identifier cannot keep a retired store available.

## Keep assets with their governing configuration

Removing a contribution changes which assets the environment can address. Leave existing data, configuration overrides, objects and indexes where they belong. No migration is owed merely because a contributor was removed. Restoring the authorized configuration can make its assets available again.

[Configuration is composable](configuration.md). Removing a contributor restores the applicable host settings. A host that selects the same physical database and uses the same mapping can read its rows. Provisioning and credentials belong to the operator. The framework has no separate ownership test based on which contributors were present when an asset was created.

## Make removal an explicit promise

“Copy these records and remove the originals” is a separate request. Preserve the [existing atomic move](scope-and-destinations.md#put-this-ticket-in-the-archive) where supported. Refuse an unavailable atomic guarantee. Explore incremental removal across stores only when the caller can predict which originals may be removed, which writes were confirmed and how to recover interrupted work. The spelling of that request remains open.

## Apply the same test outside Data

A display supplies a 640-pixel ceiling. Messaging requests PNG at most 512 pixels wide or tall. A caller's 256 remains 256. A conflicting WebP requirement fails. An ordinary export can still use WebP at 640. A renderer can retain an eligible encoder and an effective limit across images while each image supplies its own pixels.

```rust
let request = Preview::default().max_side(512).require("image/png");
let attachment = previews.prepare(request)?;
let first = attachment.render(&cover)?;
let second = attachment.render(&sketch)?;
```

Here consuming the request fixes the choices. The prepared value can own them. Compare that with giving each step of a longer operation its own choices.

```rust
Picture::query(|p| p.published)
    .thumbnail().with(MaxSide(512))
    .encode().with(Format::WebP)
    .save().with(store("cdn"))
    .await?;
```

Keep direct `thumbnail(&image, 512)` available. Try a request consumed into an ordinary prepared value before adding a shared mechanism. The deliverable is what independent authors can compose and remove after Todo, Tenancy and Messaging disappear.
