# KoR Data in Prelude

## Use the database I added

Put `kor-data` and the adapter in the application's direct dependencies. Enable `entity` and `discovery` on `kor`. The [outside application](../../poc/0/databases/README.md) supplies a location and gives the host permission to create missing tables.

```rust,ignore
use kor::prelude::*;
use kor_data::{Database, Record, manage};

#[entity]
struct Todo { title: String }

let app = kor::app!(using = [manage::<Todo>()])?
    .with(Database::new("sqlite", "todos.sqlite").create_if_missing())
    .build()?;

let todo = new!(Todo { title: "Ship it".into() });
let saved = app.scope(todo.save()).await??;
```

A provider describes how to use a location. Adding it alone opens no connection. A PostgreSQL location takes a connection string. [MongoDB](../../poc/0/document/tests/discovery.rs) takes a URI and `.database("owner")`. Use `.named(Store::named("home"))` to identify a location. Otherwise the name is the provider ID. Omit `.create_if_missing()` to require an existing managed schema. Concurrent first uses share provisioning. Subsequent writes still check the installed contract.

[Two available providers](../../poc/0/databases/tests/providers.rs) can serve the same model. Required placement takes precedence. A conflicting scope fails. Otherwise an explicit scope wins over a contextual preference, `manage::<Todo>().prefer(home)`, then `.default_store(home)` on the host. For an open choice, higher provider priority wins, then the lexically smaller ID. PostgreSQL declares 20. MongoDB and SQLite declare 10. Several locations of the winning kind need a choice. Automatic selection skips dedicated locations belonging to another scope. Repeating a model preference or a placement rule fails at startup.

An owner can inspect `app.run(Databases::providers)?` and `app.run(Databases::stores)?`, then [add a location, set a default or retire a name](../../poc/0/databases/tests/choice.rs). Use `Store::new(name)` for names read at runtime. An operation holds its selected binding through completion. A retired name stays unavailable in that host, even if it was the default. A change of destination refuses a tracked edit. Durable assignments still need their owner's placement contribution.

## Make storage available

An application can wait for the first operation. An owner can also prepare one location before inviting users. Use the same host and the same model in both cases.

```rust,ignore
use kor_data::{Databases, Store};

let db = app.run(|db: &Databases| db.clone())?;
let home = db.at(Store::named("sqlite"));
app.scope(home.make_available::<Todo>()).await??;
```

[Preparation](../../poc/0/databases/tests/choice.rs) shares the first-use work for that location, model and partition. With `.create_if_missing()`, SQLite can create a file, SQL can install a missing table in the selected database and MongoDB can create a managed collection. The PostgreSQL database must already exist. Without the grant, the adapter checks existing storage. Every request checks the result. If a prepared binding loses its storage, this host reports the failure. It will not replace it with an empty store or try the default.

Use `home.verify::<Todo>()` for inspection alone, even when creation is allowed. Use `db.verify::<Todo>()` to check the current partition on every active location in one inventory snapshot. An error identifies the location. These operations run in the app scope so the adapter sees the same declarations and rules as a save.

A [placement that depends on the caller](../../poc/0/databases/tests/containers.rs) needs an explicit address. Supply every declared coordinate with `.key("branch", "east")` and its peers. The address selects the table or collection. It grants no membership or row access. Missing coverage fails. On SQL, `home.change_rules(&next)` changes the contract for the entire selected table, including every region sharing it. Each change checks the running host's old rules. It leaves other tables and the running host's declarations alone.

## Combine rules

An application can collect checks from several authors without asking them to edit the model. A supplier returns an ordinary LinqR `Policy<T>`. The application chooses the models it manages and which declarations to install.

```rust
use kor::App;
use kor_data::{Manage, rules};
use linqr::{Queryable, policy::Policy};

#[derive(Queryable)]
struct Order { id: i64, units: i64 }

impl kor_data::Entity for Order {
    const DECLARED_FIELDS: &'static [&'static str] = &["id", "units"];
}

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let quantities = Policy::<Order>::new()
    .must("quantity", "Order at least one unit.", |order| order.units > 0)?;

let app = App::builder()
    .manage::<Order>()
    .with(quantities)
    .build()?;

app.run(|| {
    let order = Order { id: 12, units: 0 };
    assert!(rules::<Order>().unwrap().validate(order).is_err());
})?;
# Ok(())
# }
```

The manual `Entity` implementation above is for a pre-existing keyed LinqR type. For a new model, [`#[entity]`](../../core/kor/README.md#write-one-predicate) supplies the field list and binds any model declarations. A `HasKey` bound alone can no longer register a model. A generic host uses `T: Entity`. A generic operation can continue to ask for `rules::<T>()` with just `T: HasKey`. The [outside host](../../poc/0/records/README.md) consumes a separate [`#[entity]` model](../../poc/0/domain/src/lib.rs) and [completion rule](../../poc/0/completion/README.md). It can validate a proposal or use `rules::<Todo>()?.failing()` to select existing violations. A warning leaves a valid submission usable.

## What participates

`manage` starts with `T::model_policy()?` and folds in visible policy values when the application builds. Supply the value with `.with(quantities)`. A constructor that could produce a policy at runtime stays idle. LinqR rejects duplicate codes and predicates at composition. An empty policy requires both an empty model policy and no contributions. [Two hosts](../../poc/0/records/tests/model.rs) can give the same model different additional checks. Forgetting to manage the type returns an error when its rules are requested.

The declaration belongs to one application. An operation uses the policy of the host that owns its running scope. The same allocation can be borrowed by a constructor as `&kor_data::Rules<Order>`. A separate `Arc<Policy<Order>>` supplied for a preview stays independent. A builder that has yet to produce an application cannot supply a checked policy.

## Read and edit a record

`.store(table)` manages that model and binds reads and writes. Use `.read_from(table)` when the host only needs reads. Neither opens a connection during composition. See the [SQLite and PostgreSQL host](../../poc/0/relational/README.md) for provisioning and scope setup.

```rust
use kor_data::Record;
use linqr::Queryable;

#[derive(Queryable)]
struct Order { id: i64, units: i64 }

async fn restock(id: i64) -> Result<(), kor_data::Error> {
    let mut order = Order::require(id).await?;
    order.units += 2;
    order.save().await
}
```

A new value's `save` creates one record. A duplicate returns `Refused` with the original proposal. Use `upsert` to request replacement explicitly. A saved or retrieved `Tracked<T>` edits the observation it came from. A failed edit keeps the caller's changes. An edit cannot move to a different identity, host binding or partition. A fresh SQL or document store has no implicit tenant. For an existing Prelude catalog with an integer tenant column, use `.with_legacy_tenants()` on the family database. That explicit compatibility mode preserves the old default of zero.

A whole-row question carries the revision needed for an edit. A [named view](../../poc/0/relational/tests/tickets.rs) returns a plain value even if it contains the key. `select` on a scalar returns the plain value. Select a column before asking for distinct values. A whole-entity `distinct` cannot preserve the required observation.

```compile_fail
use kor_data::Record;
use linqr::{LinqSource, Queryable};

#[derive(Queryable)]
struct Order { id: i64, units: i64 }

let _ = Order::query(|o| o.units > 0).distinct().all();
```

## Use the subject’s scope

The host in the [branch example](../../poc/0/partitions/README.md) installs `branches::<Ticket>()` once. Data and an independent file consumer request [the same keys](../../core/kor/README.md#share-a-subjects-scope). A shared catalog needs no membership. When an operation requires an account, `Tenant(0)` cannot substitute for that account.

`Ticket::query(|t| t.needs_attention()).count().await?` sends a count to the store. The [SQL test](../../poc/0/relational/tests/count.rs) checks the actual result shape, including a window, distinct values and zero matches. Full records, projected fields, counts, batched lookups and saves all resolve the current partition. A tracked edit must match the original partition in full.

Store authors receive a [`Partition`](src/container.rs). `get` sees all resolved facts. `keys` lists the coordinates the family still needs to store and filter. The optional legacy tenant remains distinct. `Read::read` and `read_many` receive it in `ReadScope` alongside any row permit and membership restriction. A configured provider’s `bind` receives the layout with residual values removed. The binding may be shared by several callers. A writer offering binary copies receives it through `destination`. `Proposal::into_parts` passes it to the writer. Check destination support before opening a blob for copying. Refuse unsupported keys before provider I/O. See [relational mapping](../../families/kor-data-relational/README.md#scope-a-table) and [document limits](../../families/kor-data-document/README.md).

## Choose a partition

```rust,ignore
let current = Note::require(7).await?;
let earlier = partition("archive").scope(Note::require(7)).await??;
```

The same key can occur in both places. Nest another `partition("2026")` for a child. Use `partition("2026").replace()` for a sibling at the root. `unpartitioned().scope(work)` clears only this path. Leaving the scope restores the outer path. [Archive](../../poc/0/archive/src/lib.rs) uses this public operation without knowing where its caller stores records. Selecting a partition never transfers a record or grants permission.

An application can receive [several independent choices](../../poc/0/databases/tests/containers.rs) for one model.

```rust,ignore
.with(branches::<Entry>())
.with(Container::<Entry>::by_key("branch", |scope| scope.get("tenant") == Some("b")))
```

The branch contributor still requires membership on every use. For B, the branch value selects the table or collection. Other customers can share a container with a required branch field. `Container::suffix` adds a component without satisfying any key. Distinct contribution names sort in ordinal order. A duplicate fails at build. The built-in partition path follows the contributed components. Providers reject unsupported fixed names, lengths or uniqueness requirements.

Selecting a resource alone never removes a field. A [dedicated SQL database](../../families/kor-data-relational/README.md#assign-an-empty-database) needs evidence stored separately from its connection settings. The [MongoDB checks](../../poc/0/document/tests/partitions.rs) cover logical and container placement and refuse that physical claim.

## Give a model a recycle bin

An [outside module](../../poc/0/archive/src/lib.rs) lets the host add `.with(archive::<Ticket>())`. The entity stays unchanged. Given a tracked ticket and a caller allowed to restore it, the round trip is short.

```rust,ignore
use p1_archive::ArchiveRecord;

let retained = ticket.archive().await?;
let ticket = retained.restore().await?;
```

Ordinary reads skip retained records. The module offers `Ticket::archived()` and `Ticket::including_archived()`. Both keep the original partition and any `.under(&permit)`. The module checks inspection and restoration independently in the executing scope. The application decides when to supply those grants. A read permit alone makes no promise about who may issue a write.

The contributor supplies `Archive` for model queries, `ArchiveQuery` for an existing source and `ArchiveRecord` for observations. An application can import `p1_archive::*` to use all three. Without this crate, those methods are absent. An independent contributor can use `Retention::select`, `is_retained`, `retain` and `release` to offer its own operations.

A contributor supplies one [`Retention<T>`](src/retention.rs) declaration and decides when each action is allowed. Two declarations conflict at startup. A missing declaration leaves ordinary reads and writes alone and refuses an archive request. The [provider](src/provider.rs) gets the membership requirement for every read and `Proposal::retained()` even on detached creates and replacements.

An archive or restore compares the original key, revision, membership and all proposed values. Only models that install retention keep the original field values for this comparison. Valid unsaved edits return `Error::UnsavedChanges` before a database session opens. A clean, stale observation returns `Error::Conflict`. Save or undo pending edits first. On refusal, `error.proposal` keeps the tracked record. Both transitions advance the revision. A stale copy from before the round trip still conflicts. The [relational implementation](../../families/kor-data-relational/README.md#retain-removed-records) currently excludes content and durable reactions.

## Choose the store for this operation

Keep `.store(table)` when the model lives in one place. When the application has a choice, give each approved binding a name. A [support desk](../../poc/0/partitions/README.md#choose-the-database) uses the same ticket queries on SQLite and PostgreSQL at the same time.

```rust,ignore
use kor_data::{Manage, Placement, Store, Stores};

const LOCAL: Store = Store::named("local");
const REMOTE: Store = Store::named("remote");

let tickets = Stores::new()
    .at(LOCAL, local.clone())
    .at(REMOTE, remote.clone())
    .place(|p| match p.get("branch") {
        Some("West") => Placement::Require(REMOTE),
        Some("East") => Placement::Prefer(LOCAL),
        _ => Placement::Deny,
    });
let app = App::builder()
    .with(branches::<Ticket>())
    .stores(tickets)
    .build()?;
```

The shared tables here are `Arc<Table<Ticket>>`. The host provisions each one with `app.scope(table.ensure_managed()).await??`. A name describes one stable binding for the life of the application. The host controls how a new operation chooses between those bindings. A provider that privately redirects its own connection factory behind a binding defeats the identity check.

- Supply `.default_store(LOCAL)` on the host or `.prefer(REMOTE)` on a model. The model wins. A single named binding supplies its own default. Duplicate names, conflicting defaults and missing fixed choices fail at build. A callback may supply the only decision. Returning `Placement::Default` without an applicable fallback then fails at execution.
- `place` runs against the resolved partition. `Prefer` overrides the default. Choose explicitly with `app.scope(work).with(REMOTE)` or, inside the application, `REMOTE.scope(work).await??`. An explicit choice wins over a preference. `Require` accepts only that store. `Deny` refuses the operation. Supply only a choice the application intends to grant. A name is no proof of authority.
- An explicit choice applies to **every record operation** in its scope. A fixed unnamed binding cannot satisfy a name. An unknown store, denied placement or write to a `.read_only(...)` binding fails without fallback. A set containing a read-only store cannot meet an unconditional [writer requirement](#declare-a-write).
- `Ticket::route()?` explains the current choice without opening a connection. `ticket.route()` reports the choice behind a tracked read or successful save. A new reason for choosing the same binding is fine. A different binding or partition rejects a tracked edit with `Error::RouteChanged`. The caller retains the proposal. Selecting a store copies no records and has no effect on the [placement of a blob](../../poc/0/placement/README.md).

## Delete the record I read

```rust
use kor_data::Record;
use linqr::Queryable;

#[derive(Queryable)]
struct Order { id: i64, units: i64 }

async fn cancel(id: i64) -> Result<(), Box<dyn std::error::Error>> {
    Order::require(id).await?.delete().await?;
    Ok(())
}
```

`delete` consumes a tracked record. If the store refuses the change, `error.proposal` gives the handle back with your edits. Save or undo unsaved changes first. Changing the key, switching to another store or leaving the original scope cannot redirect deletion. A detached value has no delete method.

With [retention](../../poc/0/archive/README.md), the same request moves the record out of live answers and keeps its key. Use `archive` if you want the archived handle back. Without retention, SQLite and PostgreSQL remove the record permanently. A later use of the same key cannot revive an old edit, even [across a restart](../../poc/0/relational/tests/lifetimes.rs). The current document and owned-content bindings refuse permanent deletion.

## Save edits together

```rust,ignore
agent.capacity += 1;
ticket.subject = "Approved".into();
kor_data::save_together([&mut agent, &mut ticket]).await?;
```

All edits must belong to one transaction owner. A [real two-model command](../../poc/0/partitions/tests/together.rs) uses a single SQL transaction. If the second edit conflicts, the first rolls back and both proposals stay editable. Reconcile an unknown commit before retrying. An interrupted caller cannot recall a submission already on a database worker.

The same model rules, key checks and original receipt checks apply to ordinary and grouped saves. Grouped edits currently support plain tracked records on both SQL adapters. A writer may refuse staging. A table with managed content, a relationship limit or durable reactions needs additional coordination and refuses the group. For a provider, [stage](src/provider.rs) prepares each checked edit without effects. One family checks **all** transaction owners before opening a session and returns revisions in submission order after commit. No caller sees a provisional revision.

## Declare a write

If a host promises to offer `restock`, it can check the store before accepting work. Pass the function itself so the error names the operation. The declaration never calls the function.

```rust
use kor::App;
use kor_data::{Manage, Record, writes};
use linqr::Queryable;

#[derive(Queryable)]
struct Order { id: i64, units: i64 }

impl kor_data::Entity for Order {
    const DECLARED_FIELDS: &'static [&'static str] = &["id", "units"];
}

async fn restock(id: i64) -> Result<(), kor_data::Error> {
    let mut order = Order::require(id).await?;
    order.units += 2;
    order.save().await
}

let inventory = writes::<Order>(restock);
let host = App::builder().with(inventory).manage::<Order>();
assert!(host.build().is_err()); // Rules alone cannot save an order.
```

Supply `.store(table)` in place of `.manage::<Order>()`. A read-only source or a second independent registration fails the check. A single `.stores(...)` registration can offer several choices if each one supports writes. A host that needs the same table after building can pass `.store_shared(table.clone())` with an `Arc`. It can then [check the table against the assembled rules](../../poc/0/studio/README.md#open-an-approved-catalog).

Keep ordinary calls to `restock` when the host makes no startup promise. KoR has no way to read the body of a future. For a choice made later, [give only the option that saves a writer requirement](../../poc/0/studio/tests/hosts/choice.rs) with `requires_writer`. In either case the check establishes that the host supplied a writer. The store still checks the actual write.

## Keep binary content with a record

Enable `kor-data/blob` and choose a store that supports [owned content](src/blob.rs). The model stays the same whether the host keeps the bytes in the database or in a separate object store.

```rust
# #[cfg(feature = "blob")]
# mod example {
use kor_data::{Blob, Record};

#[kor::entity]
struct Document {
    title: String,
    content: Blob,
}

async fn rename(id: DocumentId, title: String) -> Result<(), kor_data::Error> {
    let mut document = Document::require(id).await?;
    document.title = title;
    document.save().await
}
# }
```

Renaming a document leaves its content unopened. To read the observed version in full, use `document.content.open().await?`. To replace it, assign `document.content = Blob::from(bytes)` and save. A concurrent replacement makes an older edit stale even if the title stayed the same.

### Choose where a new copy belongs

A contributor can offer a named choice for its own model. For example, [Media](../kor-media/README.md#choose-a-gallery) calls its `Destination<Artwork>` a gallery. A name requests a destination the host has made available for that field.

```rust
# #[cfg(feature = "blob")]
# mod example {
use kor_data::{Blob, Destination, Refused};

#[kor::entity]
struct Document {
    content: Blob,
}

async fn archive(source: &Blob) -> Result<Blob, Refused<Blob>> {
    let records = Destination::<Document>::named("records");
    source.copy_for::<Document>(|d| d.content, Some(&records)).await
}
# }
```

`copy_for` checks the destination before opening an observed source. Pass `None` to use the nearest `destination.scope(work)`, then the host's `.context(destination)`, then the store's unambiguous placement. The result has a fresh version and shares pending bytes without copying. A refused write keeps the selected name for a retry. If preparation itself fails, the proposal keeps the requested name and source version. Resolve the cause and repeat the copy before publishing it.

### Offer a default for an owned copy

An inspection station wants a new version of its recording in the lab archive unless the operator chooses another destination. The [inspector](../../poc/0/sound/tests/inspection/archive.rs) names the field once. Its preference can be a `Destination<Inspection>` or an `Option<Destination<Inspection>>`.

```rust
# #[cfg(feature = "blob")]
# mod example {
use kor_data::{Blob, Destination, Record, Refused, Tracked, copy_blob};

#[kor::entity]
struct Inspection {
    recording: Blob,
}

impl Inspection {
    async fn archive(self, lab: Option<Destination<Self>>) -> Result<Tracked<Self>, Refused<Self>> {
        let proposal = copy_blob!(self, recording, preferring lab).await?;
        proposal.save().await
    }
}
# }
```

`copy_blob!` prepares a fresh version and returns the owned record. Only `save` writes. Use `copy_blob!(record, recording, to lab)` for a deliberate choice or `copy_blob!(record, recording)` to inherit placement. The macro uses the same field path for the model and its query proxy. It accepts nested paths such as `signal.bytes`.

When polled, the copy takes the first applicable choice in this order.

1. An explicit `to` for this copy.
2. The nearest `destination.scope(work)` for this model.
3. The contributor's `preferring` choice.
4. The host's `.context(destination)`.
5. The field's only placement, including inline storage.

An unknown name fails at that choice. A copy checks the selected field, even when a sibling offers the requested library. See [mixed placements](../../families/kor-data-relational/README.md#offer-several-destinations). A refusal at either step returns the complete proposal. After a failed copy, correct the cause and prepare it again. After a definite write refusal, a corrected proposal can keep its prepared version and name. For `UnknownCommit`, check the original ID and version in the same store and tenant before any retry.

Providers that support named placements implement `Write::destination` and honor `Blob::destination()` on publication. The default implementation declines named requests. A provider must reopen stored content through its recorded placement even when the preferred destination changes.

## Look up several keys together

`Order::find_many([7, 2, 7, 4]).await?` gives one `Option<Tracked<Order>>` per position. Missing and hidden rows both yield `None`. Each copy of order 7 starts with the same revision. Editing one leaves the other intact. After one saves, the other is stale.

A caller can use `Order::find_many(keys).under(&permit).await?` to check the whole question, including use of each key column as a filter. An empty request does no work. An implementation can split a large request only if all parts share one snapshot. The [composite key checks](../../poc/0/relational/tests/batch.rs) include borrowed strings, duplicates and a hidden translation.

## Restrict a read

A caller can limit a source to a LinqR rule. Only narrower selections can follow. The store applies the rule and the partition before ordering or limiting the result.

```rust
use kor_data::{Record, Tracked};
use linqr::{LinqSource, Queryable, Under};

#[derive(Queryable)]
struct Order { id: i64, units: i64 }

async fn first_large_order() -> Result<Option<Tracked<Order>>, kor_data::Error> {
    let large = Order::rule(|order| order.units >= 10);
    Order::records().under(&large).order_by(|o| o.id).first().await
}
```

For column permissions enable the `guard` feature on `kor-data`. A host can use `Issue::records().under(&permit).find(id).await?` or review a saved question with `question.under(&permit)?`. LinqR checks the requested uses of each column before dispatch. A rule can select rows using a field that the caller cannot project, sort or filter on.

The [outside example](../../poc/0/relational/tests/permit.rs) makes the boundary explicit. A permit applies to the selected read. An ordinary application read remains available, and the developer can supply a different presentation. A read permit says nothing about authorization for a later write.

## Compare an edit

A conflicting save leaves the proposal in your hands. With `kor-data/guard`, ask to see a field or reuse a view that this reader can already query.

```rust,ignore
let titles = ticket.compare(&reader, |t| t.subject).await?;
let queue_items = ticket.compare(&supervisor, AttentionItem::project).await?;
```

[The supervisor](../../poc/0/live/tests/restricted_watch.rs) can compare queue items even after someone edits a private description. Pass a current `kor::linqr::guard::Permit`. Both the proposal and the live record must match its row rule. The reader needs permission to filter by the key and select the requested fields.

* `Conflict::Compared { proposed, current }` gives you those two values. Equal answers can hide a change outside the view. A reused key can now refer to a replacement.
* `Conflict::Unavailable` gives no details. This covers a missing or hidden record, an edited key, a denied field and a change of host, store or partition. The same answer applies outside an active scope.
* A storage failure on the authorized route still returns an error. [Losing a prepared file](../../poc/0/databases/tests/choice.rs) cannot create a replacement.

The [comparison](src/record/comparison.rs) checks the binding and the permit's column rules again before delivery. A permit's row rule is fixed. If access can change during a read, [use a live guard](../../poc/0/relational/tests/comparison.rs) to invalidate the grant and obtain a new permit for the next request.

You keep the original edit and observation. To apply your changes to the current record, read it again and decide which values to carry over. A comparison gives you no history, new revision or proof of who wrote a value.

## Limit related records

A [staffing contributor](../../poc/0/staffing/README.md) can say which tickets use which agent's time.

```rust,ignore
Agent::limit(Ticket::assigned(), |t| t.assignee, |a| a.capacity)
```

The first argument selects the tickets to count. The second chooses the relationship, which matters when a ticket also has a reporter. The third supplies each agent's upper bound. All three are inspectable without opening a store. A missing assignee consumes no slot. A retained assignee still needs to exist in the ticket's tenant, even after resolution.

The current declaration accepts one scalar parent key, an optional reference and a `u64` capacity. A separate rule can require an assignee. [Bind the pair](../../families/kor-data-relational/README.md#protect-the-last-slot) once at the host. An ordinary save then checks the same limit as an explicit replacement.

## Request work when a record changes

```rust,ignore
let remind = on_enter("reminder", Todo::pending());
let complete = on_exit("completed", Todo::pending());
```

[Declare a reaction](src/reaction.rs) wherever the application decides what work is required. The name identifies one recipient on this model. Reuse a saved LinqR rule. A new pending Todo generates a reminder. Renaming it generates nothing. Finishing it generates a completion request. Reopening it generates a new reminder.

The [relational family](../../families/kor-data-relational/README.md#commit-work-with-the-record) records the tenant, typed key, recipient and resulting revision. No worker needs to be running at commit. The current proof covers single-record creates, edits and replacements. Use `while_matching("preview", Attachment::awaiting_preview())` for a different promise. Keep one request for the latest matching revision. The [worker](../../poc/0/previews/README.md) renders outside the transaction and saves a tracked result. That edit also retires the request. A crash after rendering leaves it available.

## Watch a managed query

With `watch` enabled and a [live source](../../families/kor-data-relational/README.md#observe-a-committed-answer) selected, declare the condition in the application's scope.

```rust,ignore
let pending = Attachment::watch(Attachment::awaiting_preview().test());
pending.when(show).otherwise(remove);
```

Use `.when` for a change in membership. The [attachment](../../poc/0/attachments/src/lib.rs) needs no `Clone` or `PartialEq` implementation. A departure carries the last matching value. For an editable observation, load the current record by ID. A callback sees a borrowed value.

Import `WatchQuery` for `.watch()` on an existing query. A guarded source keeps its permit through every read. Pair revocable grants with `.allowed_by(&access)`. Call `access.revoke()` to stop delivery, including for an in-flight read or an already materialized baseline. Changing a column rule alone takes effect only when the query runs again. [The desk](../../poc/0/live/README.md) shares a query across listeners while giving each a separate view. A local projection needs full read permission and only changes what the listener compares. An observed answer is keyed by identity. A sort and limit on the original query affect membership. `current()` lists the members in key order.

Declaring and refining a watch performs no read. Its first listener waits for the baseline. Keep handlers short. A read provider opts in by implementing `Read::observe`. It must arrange signals before the initial read, support synchronous completion on the sampling thread and release the connection when its guard drops. One-shot providers refuse live answers.

A [live answer](../../poc/0/live/tests/queue.rs) belongs to the source and partition that supplied its baseline. If the next read selects another binding, or placement changes while a refresh is pending, the watch stops with a source error. Start a new watch to get the new baseline. A change of database sends no synthetic exit events. A placement callback does not signal a watch on its own. A polling provider detects the change on refresh.

## Map a managed query

Adapters that compile LinqR questions can enable `kor-data/store`. [The managed mapping](src/provider/managed.rs) checks column origins and the required fields of optional values, applies any required scope keys and permit before caller stages, and requests a revision only for a complete editable record. Each family still supplies its own layout and compiler dialect. A contributor that only declares a rule needs neither compiler nor driver.

## Supply a store

Implement [`Read<T>`](src/provider.rs) to answer the supplied question. An editable answer needs one observation of the full row and revision. Implement `Write<T>` separately. Data submits a checked proposal. A provider compares its required contract with the application's and changes the record atomically. Only return the new revision after commit. An uncertain outcome needs reconciliation. See the [relational family](../../families/kor-data-relational/README.md) for an implementation.

A store receives `Intent::Archive` when a contributor keeps a deleted record. Only `Intent::Delete` requests permanent removal. Check the observed revision and the submitted values before removing the row. Reserve a revision for the removal itself and keep every later use of that scoped key above it, including after restart or transfer. A provider that cannot do this returns `Error::Incompatible` before making changes. See [how the SQL family handles key reuse](../../families/kor-data-relational/README.md#delete-and-reuse-a-key).

Before accepting an editable model, `provider::managed::owned_content::<T>()` checks the declared paths against the mapped leaves. It returns the fields whose binary contents the provider must preserve. A version alone cannot preserve the bytes. Use `Proposal::record()` to capture pending bytes before consuming the scalar parameters. Attach each observed version's reader in `Read::bind`. Data calls it once per complete row before duplicating a lookup result. A scalar projection skips this step. Use `Blob::bind_from` with a private origin type when a subsequent write must verify where a handle came from.

For [Cargo discovery](../../core/kor/README.md#choose-what-participates) give the library a plain dependency name such as `data`. This library supplies operations and has no automatic module entry point.
