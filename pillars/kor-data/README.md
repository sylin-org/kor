# KoR Data in Prelude

A record is the Rust value `T`. `save()` writes its current fields under its key in the scope where the operation runs. It creates a missing record or replaces a live one. `upsert()` is an alias. Use `insert()` to require an unused key.

An application or contributor [chooses any additional conditions](../../docs/architecture/ownership.md#who-asked-for-this-behavior) on a write. Data composes the declared requirements. The adapter executes the requested native operation.

**Prelude status.** The [contributor epic](../../docs/plans/contributors.md) records the SQLite and MongoDB checks for resource selection. Earlier provider experiments have separate limits.

## Read a set

`Todo::all()` starts a query without a filter or ordering. `Todo::query(|t| !t.done)` starts one with a filter. Await either to collect the answer. Use the same query to choose which fields to return and how to receive them.

```rust,ignore
use kor_data::{QueryChoice, Record, partition};

let titles = Todo::all().order_by(|t| t.title).select(|t| t.title);
let first = titles.clone().page(20).await?;
if let Some(cursor) = first.next {
    let second = titles.clone().page(20).after(cursor).await?;
}
let archived = titles.with(partition("archive")).await?;
```

Order a resumable page explicitly. LinqR completes ties with key fields, even when the projection omits them. A page looks ahead one item. `.page(20).number(3)` jumps to the third page and can also resume. `.with_total()` asks for a separate count under the same selection. Concurrent writes can change that population between reads unless the source pins a snapshot. A page cursor cannot continue a prior `skip` or `take` window.

For a single traversal use `query.stream()` or `query.chunks(20)?`. Call `.next().await?` for the next item or batch. A cursor checks its scope before releasing buffered data, including after an interrupted pull. A changed binding ends the traversal. Start a fresh query in the new scope.

## Compose a read and a write

```rust,ignore
use kor_data::{Record, QueryChoice, WriteQuery, partition, store};

todo.save().with(store("cold_storage")).await?;

let staged = Todo::all().with(partition("prep_for_cold"));
let confirmed = staged.save().with(store("cold_storage")).await?;

let created = Todo::query(|t| t.completed)
    .with(partition("prep_for_cold"))
    .insert()
    .with(store("cold_storage"))
    .with(partition("2026"))
    .await?;
```

The operations begin when polled. A choice belongs to the verb immediately before it. The read and write both inherit the enclosing scope. Use `partition("year")` to append, `partition("year").replace()` to replace and `unpartitioned()` to clear the path. Choosing a store twice for one verb fails. A single refused save returns the proposal.

Awaiting `Todo::all()` collects a vector. Composing a write lets the destination choose bounded groups when the source permits read-ahead. Success counts confirmed inputs, including repeated keys. The source remains intact. [ADR-021](../../docs/architecture/execution.md) leaves commit boundaries open. No cross-store transaction is implied.

On failure, `Interrupted.confirmed` counts earlier acknowledged inputs. `uncertain` counts further submitted inputs whose outcome needs reconciliation. A conflict can roll back a group. A lost commit reply can cover the entire group. Do not use counts to infer which keys to delete or automatically retry an uncertain write. Dropping the future stops further demand and cannot recall submitted I/O.

When further work depends on each confirmation, await each record's write before continuing. A contributor can supply `kor_data::provider::GroupLimit` through Scope to cap the number at risk in one submission. One selects individual writes. The [recovery budget example](../../poc/0/databases/tests/eligibility.rs) combines operator limits without editing the copy or either adapter.

The [managed copy](../../poc/0/streaming/tests/streaming.rs) requires two configured stores whose adapters can establish separate physical locations. Use stable paths. An alias, an unknown location, two partitions in one file or an enclosing transaction cannot use this path. SQLite and MongoDB supply native cursors. Eligible SQLite destinations can execute one statement per group, [PostgreSQL destinations](../../poc/0/databases/tests/postgres_groups.rs) use transactional groups and MongoDB destinations retain individual writes. Use the existing atomic move where supported for a single transaction.

For a collection use `kor_data::records(items).insert().with(cold).await?`. For an independent fallible stream use `kor_data::stream(input).save().with(cold).await?`. In both cases the caller owns source selection and separation. For individual rows use `let mut rows = query.stream()` and `rows.next().await?`. [Complete a projection](../../poc/0/databases/tests/composed.rs) explicitly before writing. An [attached value](../../poc/0/assets/tests/copy.rs) needs its own publication via `Blob::copy_for`. See the [review and recovery cases](../../docs/study/scoped-operations/README.md).

## Recheck a retained answer

With `store`, import `kor_data::WithinSelection` and keep the query bound to its source.

```rust,ignore
let titles = Todo::plan().select(|t| t.title);
let (rows, check) = selection.read_checked(&titles).await?;
// After a suspension, recheck before using or disclosing these rows.
check()?;
```

This checks the current binding, retention grant and applicable column permissions. The [search contributor](../../poc/0/search/src/lib.rs) reopens winning keys within the original selection to check row eligibility and compare ranking inputs. A binding check alone cannot confirm row visibility or freshness.

## Use the database I added

The [first save](../../poc/0/databases/tests/isolation.rs) creates `<binary>.sqlite` in the working directory when SQLite supplies the default and the host has no configured locations.

**Prelude host example.** Put `kor-data` and the adapter in the application’s direct dependencies. Enable `entity` and `discovery` on `kor`. An ordinary entity can use the host’s default database immediately.

```rust,ignore
use kor::prelude::*;
use kor_data::Record;

#[entity]
struct Todo { title: String }

let app = kor::app!()?.build()?;

let todo = new!(Todo { title: "Ship it".into() });
let saved = app.scope(todo.save()).await??;
```

A provider describes how to use a location. Adding it alone opens no connection. A PostgreSQL location takes a connection string. [MongoDB](../../poc/0/document/tests/discovery.rs) takes a URI and `.database("owner")`. Use `.named(Store::named("home"))` to identify a location. Otherwise the name is the provider ID. Omit `.create_if_missing()` to require an existing managed schema. Concurrent first uses share provisioning. Subsequent writes still check the installed contract.

The first operation uses the entity’s own rules and the current host’s configuration. A contributor that adds rules, container choices, retention or durable work for a particular model declares that model once. For example, a dispatch module can own a private entity and ask for work when it becomes ready.

```rust,ignore
pub fn module() -> kor::Module {
    kor::Module::from(kor_data::manage::<Dispatch>())
        .with(kor_data::on_enter("print", Dispatch::rule(|d| d.ready)))
}
```

The [standalone consumer](../../scripts/check_conventions.py) supplies SQLite in the application. The dispatch crate has no dependency on that adapter. If a contribution has no model declaration, the [first attempted save](../../poc/0/databases/tests/reactions.rs) reports `NeedsManagement` before provisioning. An [explicit host](../../poc/0/databases/README.md#install-the-adapters-explicitly) can compose the same modules itself.

Enable `watch`, `blob` or `storage` on the adapter dependency to request the corresponding family features. A feature makes the API available. Each family still determines which operations it can perform. For example, SQLite can observe changes, while the MongoDB binding currently lacks a watch source and blob storage.

[Two available providers](../../poc/0/databases/tests/providers.rs) can serve the same model. A named request wins. Otherwise Data reads `data.database.store`, then considers the model preference and the host default. With no applicable choice, higher provider priority wins, then the lexically smaller ID. PostgreSQL declares 20. MongoDB and SQLite declare 10. Several locations of the winning kind need a choice. Data elects a default at startup. Adding a location at runtime preserves that choice until the owner selects a different default.

An owner can inspect `app.run(Databases::providers)?` and `app.run(Databases::stores)?`, then [add a location, set a default or retire a name](../../poc/0/databases/tests/choice.rs). Use `Store::new(name)` for names read at runtime. An operation holds its selected binding through completion. A retired name stays unavailable in that host, even if it was the default. A later save uses the destination selected for that save.

## Contribute a destination or a name

The [independent allocation crate](../../poc/0/allocation/README.md) checks a company's assignment at sign-in. Its only Data integration is an ordinary module.

```rust
use kor::Module;
use kor_data::{DATABASE, Store, prefix};

struct Allocation {
    store: Store,
    storage_prefix: Option<String>,
}

impl Allocation {
    fn prefix(&self) -> Option<&str> { self.storage_prefix.as_deref() }
}

let tenancy = Module::new()
    .with(DATABASE.from(|a: &Allocation| Some(a.store.clone())))
    .with(prefix(Allocation::prefix));
```

Install the module once. A session enters with `app.scope(work).with(allocation)`. With no allocation the ordinary host choices remain. The [same setting](../../poc/0/databases/tests/source.rs) accepts a store name from deployment or a session. A host pin freezes the setting. An explicit operation or catalog address chooses a location directly. A missing selected store is an error. The solution controls admission and holds credentials. Fixed unnamed bindings keep their own routing.

On a model, `#[linqr(note("kor.data", "name", "data.schedule.todo"))]` supplies a portable name made of lowercase words, digits and internal underscores separated into segments by dots. A relational family uses the final segment. A document family keeps the namespace. Existing native table and collection overrides stay fixed and refuse additional name parts. Models without a new name or effective contribution keep the existing partition encoding.

In the [SQLite](../../poc/0/databases/tests/resources.rs) and [MongoDB](../../poc/0/document/tests/resources.rs) examples the same save under `partition("cold_storage")` addresses the following resources.

| Allocation | Table | Collection |
|---|---|---|
| Shared with prefix `a1` | `a1_todo_cold_storage` | `a1#data.schedule.todo#cold_storage` |
| Dedicated, no prefix | `todo_cold_storage` | `data.schedule.todo#cold_storage` |

Each side has a position next to the model or path and an optional outer position. Use `prefix(read).outer()` or `suffix(read).outer()` for the latter. Repeating a position fails assembly even if a reader might return `None`. A single partition follows the model. A contributed suffix uses a doubled separator to distinguish it from that path. Nested paths, noncanonical values and ambiguous boundaries use the tagged encoding. The relational family checks its shared 63-byte limit after rendering. The owner supplies stable, unique allocation handles. Never lowercase arbitrary identities and assume they remain distinct.

Use `kor_data::resource::<Todo>()?` inside the operation for a configured model. This resolves the binding without opening a connection or creating storage. Inspect its store, provider, optional physical name and partition. For each `partition.name_parts()` entry, `app.capabilities()[part.id]` identifies the actual declaration. Keep scope values and customer identifiers private when displaying an explanation. A later call can reuse the same physical binding and explain a different current contributor. The [independent checks](../../poc/0/databases/tests/particles.rs) exercise both.

Name collision checks cover previously bound mappings on one instance. The host controls access across aliases and processes. [Removing a contributor](../../docs/architecture/configuration.md) restores ordinary choices. It leaves stored records untouched.

## Inspect an operation before it runs

```rust,ignore
let save = todo.save().with(partition("cold"));
let choice = save.explain()?;
let saved = save.await?;

let open = Todo::query(|t| !t.done);
let read = open.explain()?;
let rows = open.await?;
```

[Inspection](../../poc/0/databases/tests/particles.rs) borrows the operation. A save checks its proposal. A managed query checks capture and resolves the same source and retention as execution. A lookup with no keys has no destination to explain. For a copy, inspect the read before chaining the write. The batch write explains the destination without pulling its input.

A configured resource identifies the store, the optional contributor that required it, and the effective name. The explanation includes the model rule count and names of declared durable reactions. A direct provider can keep its native details private. Debug output omits the physical names and input values. A separate permission wrapper can limit inspection. KoR never unwraps a restricted source to explain it.

No driver is opened and nothing is reserved. Native support, availability, commit and the actual rows remain unknown. Awaiting repeats the checks in the current scope. Project and store readers reuse the decision for the same fact. Use `prefix(read).live()` if the reader samples a changing value.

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

The manual `Entity` implementation above is for a pre-existing keyed LinqR type. For a new model, [`#[entity]`](../../core/kor/README.md#write-one-predicate) supplies the field list and binds any model declarations. A generic host or operation uses `T: Entity` to request `rules::<T>()`. The [outside host](../../poc/0/records/README.md) consumes a separate [`#[entity]` model](../../poc/0/domain/src/lib.rs) and [completion rule](../../poc/0/completion/README.md). It can validate a proposal or use `rules::<Todo>()?.failing()` to select existing violations. A warning leaves a valid submission usable.

## What participates

`manage` starts with `T::model_policy()?` and folds in visible policy values when the application builds. Supply the value with `.with(quantities)`. A constructor that could produce a policy at runtime stays idle. LinqR rejects duplicate codes and predicates at composition. A model with no declarations and no contributed rules starts with an empty policy. [Two hosts](../../poc/0/records/tests/model.rs) can give the same model different additional checks. Forgetting to manage the type returns an error when its rules are requested.

The declaration belongs to one application. An operation uses the policy of the host that owns its running scope. A constructor can borrow the same rules as `&kor_data::Rules<Order>`. A separate `Arc<Policy<Order>>` supplied for a preview stays independent. A builder that has yet to produce an application cannot supply a checked policy.

## Read and edit a record

`.store(table)` manages that model and binds reads and writes. Use `.read_from(table)` when the host only needs reads. Neither opens a connection during composition. See the [SQLite and PostgreSQL host](../../poc/0/relational/README.md) for provisioning and scope setup.

```rust
use kor_data::Record;
use linqr::Queryable;

#[derive(Queryable)]
struct Order { id: i64, units: i64 }
# impl kor_data::Entity for Order {
#     const DECLARED_FIELDS: &'static [&'static str] = &["id", "units"];
# }

async fn restock(id: i64) -> Result<(), kor_data::Error> {
    let mut order = Order::get(id).require().await?;
    order.units += 2;
    order.save().await?;
    Ok(())
}
```

Use `Order::get(id).await?` when a missing order is expected. It returns `None` if no visible order has that key. `Order::get(id).require().await?` reports `Error::NotFound` in the same situation. Both propagate read failures. A configured store that cannot open can report `Error::Unavailable`. A name with no configured binding gives `Error::UnknownStore`.

The same methods work on a new order and one returned by a query. For example, the warehouse accepts a new order only once, then saves a correction.

```rust,ignore
let mut order = draft.insert().await?;
order.units += 2;
order.save().await?;
```

These methods borrow the value and capture its queryable fields and key when called. The future can outlive the borrow. Validation and destination selection happen when it runs. A refusal carries the proposal and reason. The [snapshot test](../../poc/0/relational/tests/transaction.rs) changes the draft before awaiting and checks that the two values are independent.

A save can replace another writer’s changes. Changing the key or [partition](#choose-a-partition) targets a different record and leaves the previous one alone. A conditional write requires the writer to enforce the chosen condition atomically. Reading before saving alone cannot do that. The prototype offers no general conditional save API.

A whole-row query returns an `Order`. A [named view](../../poc/0/relational/tests/tickets.rs) returns the selected type, even if it contains the key. For distinct results, select the fields first. The current binding accepts only projections after `distinct`.

```compile_fail
use kor_data::Record;
use linqr::{LinqSource, Queryable};

#[derive(Queryable)]
struct Order { id: i64, units: i64 }
# impl kor_data::Entity for Order {
#     const DECLARED_FIELDS: &'static [&'static str] = &["id", "units"];
# }

let _ = Order::query(|o| o.units > 0).distinct().all();
```

## Use the subject’s scope

To find tickets at the user's branch, [store a branch field](../../poc/0/relational/tests/branches.rs) and ask `Ticket::query(|t| t.branch == user.branch)`. The user can supply the value directly. Core can also [carry the user](../../core/kor/README.md#share-a-subjects-scope) through the operation.

A deployment may separately require isolation. A [Prelude experiment](../../poc/0/branches/src/lib.rs) resolves a confirmed account and branch membership for the selected models. The [same contributor](../../poc/0/partitions/README.md) chooses a directory for attachment names. This example wires the mapping per model. In the [Tenancy design](../../docs/architecture/tenancy.md), a solution contributor supplies the session’s choices from a control plane. Ordinary applications need no tenancy setup.

Data no longer supplies an implicit numeric tenant or a default tenant of zero. A contributor chooses the required keys. Existing stores with the former numeric key layout need an explicit migration before use.

`Ticket::query(|t| t.needs_attention()).count().await?` sends a count to the store. The [SQL test](../../poc/0/relational/tests/count.rs) checks a window, distinct values and zero matches. Full records, projections, counts, batched lookups and writes use the current partition.

Store authors receive a [`Partition`](src/container.rs). `get` exposes the resolved facts and `keys` lists the fields still needed for isolation. A shared binding receives the layout without the first caller’s values. Each read receives its own `ReadScope` with the partition, any row restriction and any retention choice. The write proposal supplies the partition for that operation. See [relational mapping](../../families/kor-data-relational/README.md#scope-a-table) and [document limits](../../families/kor-data-document/README.md).

## Choose a partition

```rust,ignore
use kor_data::{partition, with};

let current = Note::get(7).require().await?;
with(partition("archive"), async {
    current.save().await?;
    Ok(())
}).await?;
let copy = with(partition("archive"), Note::get(7).require()).await?;
```

[Saving in another partition](../../docs/architecture/scope-and-destinations.md#put-this-ticket-in-the-archive) writes the same key there. If a live note with that key exists there, the save replaces it. Use `current.insert().await?` in the block to refuse a collision. The source row stays in place.

`with` changes the environment for the block and preserves any surrounding transaction. It restores the previous selection on return, error or cancellation. Use `partition("archive").scope(work)` for other output types. Nest `partition("2026")` for a child or use `partition("2026").replace()` to start at the root. `unpartitioned()` clears only this path. [Archive](../../poc/0/archive/src/lib.rs) uses this capability without knowing where its caller stores records.

The current move requests both a destination insert and a source removal. The [SQL prototype](../../poc/0/databases/tests/transaction.rs) offers `ticket.move_to(partition("archive")).await?` for ordinary rows on one configured database. It finds the source by key in the current scope. An occupied destination key blocks a move between partitions. Choosing the same partition leaves storage unchanged. A failed move leaves no partial copy even if the caller handles the error. The returned ticket is an ordinary value. Select the archive again to save there.

In the [design](../../docs/architecture/ownership.md#follow-the-same-choice-all-the-way-down), the framework resolves table, collection and index names from contributions. A provider applies its native identifier rules and limits. A partition choice alone grants no access.

The [Prelude placement test](../../poc/0/databases/tests/containers.rs) exercises shared and dedicated locations. Its `Container::by_key` can put a required coordinate in the container name. `Container::suffix` adds a component while keeping the coordinate in the row. Both currently use a per-model mapping. The [search contributor](../../poc/0/search/src/index.rs) uses the effective name when requesting a vector index and refuses undischarged row coordinates.

Selecting a database leaves declared fields intact. Only a contributor that needs row separation declares a discriminator. [SQL](../../families/kor-data-relational/README.md#choose-a-database) and [MongoDB](../../poc/0/document/tests/partitions.rs) also support separation by name.

## Give a model a recycle bin

An [outside module](../../poc/0/archive/src/lib.rs) lets the host add `.with(archive::<Ticket>())`. The entity stays unchanged. An authorized caller can archive and restore a ticket in the same partition.

```rust,ignore
use p1_archive::ArchiveRecord;

let retained = ticket.archive().await?;
let ticket = retained.restore().await?;
```

Ordinary reads skip retained records. The module offers `Ticket::archived()` and `Ticket::including_archived()`. Both use the active partition and preserve any `.under(&permit)`. The module checks inspection and restoration independently in the executing scope. The application decides when to supply those grants. A read permit alone makes no promise about who may issue a write.

The contributor supplies `Archive` for model queries, `ArchiveQuery` for an existing source and `ArchiveRecord` for values. Import `p1_archive::*` to use all three. An independent contributor can offer its own vocabulary through [`Retention<T>`](src/retention.rs), including `select`, `retain` and `release`. It decides when each action is allowed. Two retention declarations conflict at startup.

The [provider](src/provider.rs) receives the membership requirement on reads and `Proposal::retained()` on writes. The [SQL prototype](../../families/kor-data-relational/README.md#retain-removed-records) checks membership and the supplied fields when archiving or restoring. A refusal returns the value in `error.proposal`. This binding currently excludes content and durable reactions.

## Choose the store for this operation

The application saves in its current scope. The following setup belongs to the host in a [partition experiment](../../poc/0/partitions/README.md#choose-the-database). Its contributor uses the label `branch` for an independent storage partition and chooses from two named stores. A ticket’s business area is an ordinary field. Changing it does not select a database.

```rust,ignore
use kor_data::{DATABASE, Manage, Store, Stores};
use p1_branches::Membership;

const LOCAL: Store = Store::named("local");
const REMOTE: Store = Store::named("remote");

let tickets = Stores::new()
    .at(LOCAL, local.clone())
    .at(REMOTE, remote.clone())
    .prefer(LOCAL);
let app = App::builder()
    .with(branches::<Ticket>())
    .with(DATABASE.from(|m: &Membership| (m.branch() == "West").then_some(REMOTE)))
    .stores(tickets)
    .build()?;
```

The shared tables here are `Arc<Table<Ticket>>`. The host provisions each one with `app.scope(table.ensure_managed()).await??`. The contributor chooses among these bindings when a request runs.

- Supply `.default_store(LOCAL)` on the host or `.prefer(REMOTE)` on a model. The model wins. A single named binding supplies its own default. Duplicate names, conflicting defaults and missing fixed choices fail at build. Ambiguity after considering scope fails at use.
- Choose explicitly with `app.scope(work).with(REMOTE)` or, inside the application, `REMOTE.scope(work).await??`. The explicit request takes precedence over the setting. Admission belongs to the solution.
- An explicit choice applies to **every record operation** in its scope. A fixed unnamed binding cannot satisfy a name. An unknown store or write to a `.read_only(...)` binding fails without fallback. A [single set](../../poc/0/partitions/tests/choices.rs) can offer both read-only and writable stores.
- Changing stores affects subsequent operations. Existing rows stay in place. A [partition](#choose-a-partition) can select another container within a store. The [placement of a blob](../../poc/0/placement/README.md) is a separate choice.

## Delete the record I read

```rust
use kor_data::Record;
use linqr::Queryable;

#[derive(Queryable)]
struct Order { id: i64, units: i64 }
# impl kor_data::Entity for Order {
#     const DECLARED_FIELDS: &'static [&'static str] = &["id", "units"];
# }

async fn cancel(id: i64) -> Result<(), Box<dyn std::error::Error>> {
    Order::get(id).require().await?.delete().await?;
    Ok(())
}
```

`delete` consumes the value and requests removal by key in the current scope. A refusal returns the value in `error.proposal`. With [retention](../../poc/0/archive/README.md) the record stays available for restoration. Use `archive` when you want that behavior explicitly and need the value back.

SQLite, PostgreSQL and MongoDB use the full key, including [composite keys](../../poc/0/records/src/lib.rs). The receiver supplies the key. No prior read is required. The owned-content binding refuses permanent deletion.

## Save edits together

An ordinary `reserve(first, second).await?` sequences the work. Use `atomic(reserve(first, second)).await?` for one commit across participating writes. `atomic` is the same function as `transaction`, including the returned `Outcome`. A deliberate rollback needs a separate branch even when the outer result succeeded. See [one reservation function under both contracts](../../poc/0/databases/tests/atomic_outcomes.rs).

```rust,ignore
use kor_data::{transaction, rollback, Outcome};

let result = transaction(async {
    agent.capacity = 0;
    agent.save().await?;
    ticket.assigned = false;
    ticket.save().await?;
    if !approved {
        return rollback("Needs approval");
    }
    Ok(())
})
.on_error(|error| report(error))
.on_commit(|| notify())
.on_rollback(|| inform_operator())
.finally(|| release())
.await?;
```

If the ticket was the agent’s last assignment, [both edits can commit in either order](../../poc/0/relational/tests/transaction_limits.rs). The family checks the final state. Use `?` to propagate a failure. Handle an optional failure inside the block to continue.

```rust,ignore
transaction(async {
    if let Err(problem) = audit.insert().await {
        order.flag_for_review();
        report(&problem.reason);
    }
    order.save().await?;
    Ok(())
}).await?;
```

[The same duplicate audit entry](../../poc/0/relational/tests/transaction.rs) can roll back the order or leave it flagged. If the database recovered, a handled failure skips `on_error`. A native abort prevents commit even if the author caught the original failure.

All callbacks are optional and synchronous. A deliberate refusal yields `Outcome::RolledBack(reason)`. A successful commit yields `Outcome::Committed(value)`. An error that escapes the body or a failed commit runs `on_error`. For a known failure this happens before the rollback request. Only confirmed outcomes run their respective callbacks. A lost commit acknowledgment returns `Error::UnknownCommit`. A failed rollback preserves both errors in `Error::RollbackFailed`. Reconcile an uncertain outcome before retrying. [Cleanup](../../docs/architecture/work-and-outcomes.md#what-always-means) runs once per started transaction.

The [provider contract](src/transaction.rs) coordinates one owner. The [relational prototype](../../families/kor-data-relational/src/transaction.rs) shares one SQLite or PostgreSQL session. Nested transactions, a second database, MongoDB, external files and entry or exit reactions cannot join. Inline content and `while_matching` are eligible. A transaction cannot reverse external effects or changes to Rust values.

### Keep both drafts after a refusal

```rust,ignore
let result = transaction(async {
    order.save().await?;
    invoice.save().await?;
    Ok(())
}).await;
```

After a confirmed rollback, correct the invoice and resubmit both drafts. Their IDs and links survive. An `async move` block can consume the drafts. If the block returns saved values, use `Outcome::Committed` to establish that the changes committed. A value alone cannot tell you that.

[Two related drafts](../../poc/0/partitions/tests/drafts.rs) survive a missing parent, a capacity failure, a policy refusal and a duplicate key. [Two stores](../../poc/0/databases/tests/choice.rs) illustrate the timing. The first save can open a file. When the second request needs another database, KoR refuses it before opening that database. Propagating the error rolls back the first write. No declaration of future writes is required.

## Resolve a save when it runs

Call `save` where you need the change to persist. Data checks the selected store in the running scope.

```rust
# use linqr::Queryable;
# #[derive(Queryable)]
# struct Order { id: i64, units: i64 }
# impl kor_data::Entity for Order {
#     const DECLARED_FIELDS: &'static [&'static str] = &["id", "units"];
# }
use kor_data::{Error, Record};

async fn restock(order: &mut Order) -> Result<(), Error> {
    order.units += 2;
    order.save().await?;
    Ok(())
}
```

A host can read an order through `.read_from(table)`. If it calls `restock`, the save returns `Error::ReadOnly` and the caller keeps the edited order. For a new record, a refused save returns the proposal and reason together. [A task list](../../poc/0/relational/tests/writer.rs) distinguishes an unmanaged model, missing store, read-only binding and unavailable SQLite file. After provisioning, the original proposal saves under the same ID.

Use `.store(table)` for a writable binding. Conflicting registrations still fail at build. A host that needs a readiness check before accepting work can use `.store_shared(table.clone())` with an `Arc`, then [verify the catalog against the assembled rules](../../poc/0/studio/README.md#open-an-approved-catalog). A later save still checks the actual store.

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
    let mut document = Document::get(id).require().await?;
    document.title = title;
    document.save().await?;
    Ok(())
}
# }
```

Renaming a document leaves its bytes unopened. Read them with `document.content.open().await?`. Assigning `document.content = Blob::from(bytes)` and saving associates a new immutable object with the document. The document keeps its own identity.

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

`copy_for` checks the destination before opening the source. Pass `None` to use the nearest `destination.scope(work)`, then the host's `.context(destination)`, then the store's unambiguous placement. The result has a fresh object ID and can share pending bytes. If preparation fails, the proposal keeps the requested name and source ID. Correct the cause and repeat the copy before publishing it.

### Offer a default for an owned copy

An inspection station wants a copy of its recording in the lab archive unless the operator chooses another destination. The [inspector](../../poc/0/sound/tests/inspection/archive.rs) names the field once. Its preference can be a `Destination<Inspection>` or an `Option<Destination<Inspection>>`.

```rust
# #[cfg(feature = "blob")]
# mod example {
use kor_data::{Blob, Destination, Record, Refused, copy_blob};

#[kor::entity]
struct Inspection {
    recording: Blob,
}

impl Inspection {
    async fn archive(self, lab: Option<Destination<Self>>) -> Result<Self, Refused<Self>> {
        let proposal = copy_blob!(self, recording, preferring lab).await?;
        proposal.insert().await
    }
}
# }
```

`copy_blob!` prepares a new object and returns the owned record. Here `insert` requires the supplied inspection key to be unused. Use `copy_blob!(record, recording, to lab)` for a deliberate choice or `copy_blob!(record, recording)` to inherit placement. The macro uses the same field path for the model and its query proxy. It accepts nested paths such as `signal.bytes`.

When polled, the copy takes the first applicable choice in this order.

1. An explicit `to` for this copy.
2. The nearest `destination.scope(work)` for this model.
3. The contributor's `preferring` choice.
4. The host's `.context(destination)`.
5. The field's only placement, including inline storage.

An unknown name fails at that choice. A copy checks the selected field, even when a sibling offers the requested library. See [mixed placements](../../families/kor-data-relational/README.md#offer-several-destinations). A refusal at either step returns the complete proposal. After a failed copy, correct the cause and prepare it again. After a definite write refusal, a corrected proposal can keep its object ID and destination. For `UnknownCommit`, reconcile the record and its content at the selected destination before any retry.

Providers that support named placements implement `Write::destination` and honor `Blob::destination()` on publication. The default implementation declines named requests. A provider must reopen stored content through its recorded placement even when the preferred destination changes.

## Look up several keys together

`Order::get([7, 2, 7, 4]).await?` returns the orders it finds, once each in first-request order. An empty request needs no host. Use `.require()` when every requested key must be present. A missing order gives `Error::NotFound`. A store that cannot be reached is a different error.

```rust,ignore
let answers = Order::get([7, 2, 7, 4]).mapped().await?;
let seven = answers.get(7);
let missing = answers.query(|e| e.value.is_none()).select(|e| e.key).all()?;
```

Use `.mapped().under(&permit)` to check the whole question, including use of each key column as a filter. Use `.mapped().within(query)` to keep an existing selection. Keys narrow the result **after** ordering, offset and limit. Each distinct key has one entry. Missing and hidden records both give `None`. Even an empty bound lookup checks scope, membership and grants. Large SQL lookups share one snapshot across key batches. The [bound-selection tests](../../poc/0/relational/tests/selection.rs) cover grants, windows and transaction enlistment. The [composite key checks](../../poc/0/relational/tests/batch.rs) include borrowed strings, duplicates and a hidden translation.

## Restrict a read

A caller can limit a source to a LinqR rule. Only narrower selections can follow. The store applies the rule and the partition before ordering or limiting the result.

```rust
use kor_data::Record;
use linqr::{LinqSource, Queryable, Under};

#[derive(Queryable)]
struct Order { id: i64, units: i64 }
# impl kor_data::Entity for Order {
#     const DECLARED_FIELDS: &'static [&'static str] = &["id", "units"];
# }

async fn first_large_order() -> Result<Option<Order>, kor_data::Error> {
    let large = Order::rule(|order| order.units >= 10);
    Order::records().under(&large).order_by(|o| o.id).first().await
}
```

For column permissions enable the `guard` feature on `kor-data`. A host can use `Issue::records().under(&permit).find(id).await?` or review a saved question with `question.under(&permit)?`. LinqR checks the requested uses of each column before dispatch. A rule can select rows using a field that the caller cannot project, sort or filter on.

The [outside example](../../poc/0/relational/tests/permit.rs) makes the boundary explicit. A permit applies to the selected read. An ordinary application read remains available, and the developer can supply a different presentation. A read permit says nothing about authorization for a later write.

## Compare an edit

With `kor-data/guard`, compare a proposal with the current row at its key in the active scope. Request a field or reuse a view the reader can already query.

```rust,ignore
let titles = ticket.compare(&reader, |t| t.subject).await?;
let queue_items = ticket.compare(&supervisor, AttentionItem::project).await?;
```

[The supervisor](../../poc/0/live/tests/restricted_watch.rs) can compare queue items even after someone edits a private description. Pass a current `kor::linqr::guard::Permit`. Both the proposal and the live record must match its row rule. The reader needs permission to filter by the key and select the requested fields.

* `Conflict::Compared { proposed, current }` gives you those two values. Equal answers can hide a change outside the view. A reused key can now refer to a replacement.
* `Conflict::Unavailable` gives no details. It covers a missing or hidden record, a denied field, an unavailable scope or a binding change during the comparison.
* A storage failure on the authorized route still returns an error. [Losing a prepared file](../../poc/0/databases/tests/choice.rs) cannot create a replacement.

The [comparison](src/record/comparison.rs) checks the binding and the permit's column rules again before delivery. A permit's row rule is fixed. If access can change during a read, [use a live guard](../../poc/0/relational/tests/comparison.rs) to invalidate the grant and obtain a new permit for the next request.

The comparison answers a read. It cannot reserve the row for a later save. The application decides which changes to keep.

## Limit related records

A [staffing contributor](../../poc/0/staffing/README.md) can say which tickets use which agent's time.

```rust,ignore
Agent::limit(Ticket::assigned(), |t| t.assignee, |a| a.capacity)
```

The first argument selects the tickets to count. The second chooses the relationship, which matters when a ticket also has a reporter. The third supplies each agent's upper bound. All three are inspectable without opening a store. A missing assignee consumes no slot. An assignee must still exist after resolution if the ticket keeps the reference.

The current declaration accepts one scalar parent key, an optional reference and a `u64` capacity. A separate rule can require an assignee. [Bind the pair](../../families/kor-data-relational/README.md#protect-the-last-slot) once at the host. The chosen limit applies to inserts and saves. Inside a [transaction](#save-edits-together) the family checks the final assignments before commit.

## Refer to a shared catalogue

A delivery address needs a real country. There is no limit on how many addresses can name it.

```rust,ignore
let countries = Country::reference::<Address>(|a| a.country)?.shared_parent();
let pair = db.tables(countries)?;
```

Here `country: Id<Country>` uses the country's required `String` key. By default a [reference](../../poc/0/partitions/tests/catalogue.rs) expects matching discriminators. Use `shared_parent()` when the parent has no discriminators and all branches on that database share it. A live address in any branch prevents deleting its country. Archiving the address releases that reference. Restore checks it again.

The same choice on a [count limit](../../poc/0/partitions/tests/shared_capacity.rs) shares the parent's allowance across all those branches. The address or ticket still needs its own branch for reads and writes. A shared parent cannot discard its own scope or span databases.

## Request work when a record changes

`manage::<Todo>()` assembles visible [reaction declarations](src/reaction.rs) from the host and its modules. An independent contributor can reuse a saved LinqR rule and leave the choice of database to the host.

```rust,ignore
use kor::Module;
use kor_data::{Database, Databases, Store, manage, on_enter, on_exit};

let reminders = Module::new()
    .with(on_enter("reminder", Todo::pending()))
    .with(on_exit("completed", Todo::pending()));
let app = kor::app!(using = [manage::<Todo>()])?
    .with(reminders)
    .with(Database::new("sqlite", "todos.sqlite").create_if_missing())
    .build()?;
```

A new pending Todo generates a reminder. Renaming it generates nothing. Finishing it generates a completion request. Reopening it generates a new reminder. Each name identifies one recipient on this model across restarts. A blank name, a NUL or a duplicate fails the build. Reordering declarations keeps the writer contract unchanged.

After the first save or explicit preparation, the owner can [inspect committed work](../../poc/0/databases/tests/reactions.rs) in the same host. Reading a request leaves it pending.

```rust,ignore
let db = app.run(|db: &Databases| db.clone())?;
let home = db.at(Store::named("sqlite"));
let jobs = app.scope(home.pending::<Todo>()).await??;
```

Configured databases attach the work when binding the selected model. An [adapter without support](../../poc/0/databases/tests/external_group.rs) refuses the binding before provisioning. Prebuilt bindings supplied to `.store(...)`, `.store_shared(...)` or `.stores(...)` do **not** collect module reactions. For a prebuilt SQL table, attach each reaction directly with `Table::with` before provisioning.

The [relational family](../../families/kor-data-relational/README.md#commit-work-with-the-record) writes the request with the record. No worker needs to be running at commit. Use `while_matching("preview", Attachment::awaiting_preview())` to keep one pending request while that predicate holds. The [preview worker](../../poc/0/previews/README.md) chooses to check the source and permission again before publishing. Other workers decide what conditions their work requires.

## Hear about write outcomes

With the `watch` feature, a solution can supply a fresh `Writes::default()` per authorized audience. Give a contributor only the permitted question. The application keeps writing `todo.save().await?`.

```rust
# #[cfg(feature = "watch")]
# {
use kor::watch::EventWatch;
use kor_data::WriteOutcome;

fn recovery(writes: EventWatch<WriteOutcome>) {
    writes.watch(|w| w.uncertain > 0).when(|w| {
        eprintln!("{:?} needs reconciliation for up to {} units", w.unit, w.uncertain);
    });
}
# }
```

Register the reaction in an installation or running scope. A [solution can assemble the interests](../../poc/0/databases/tests/interests.rs), authorize listeners at login and supply `Writes` to the work. The callback sees its registration context. A shared source can reach every matching subscriber. Use separate sources where audiences differ.

The [terminal report](src/outcomes.rs) counts records for a batch and a single decision for a transaction, including a transaction with no writes. An ordinary save, insert, delete, retention change or move is one record operation. Success counts completed requests, even when a move stayed in place. No per-record outcome escapes a transaction. An interrupted batch can include earlier confirmations. Cancellation bounds the inputs still in doubt. It cannot recall submitted work.

Delivery is synchronous and optional. Check `Writes::missed()` for interrupted or refused publications. Counts cannot identify keys for replay or deletion. See [failure outcomes and costs](../../docs/study/observation/costs.md).

## Watch a managed query

With `watch` enabled and a [live source](../../families/kor-data-relational/README.md#observe-a-committed-answer) selected, declare the condition in the application's scope.

```rust,ignore
let pending = Attachment::watch(Attachment::awaiting_preview().test());
pending.when(show).otherwise(remove);
```

Use `.when` for a change in membership. The [attachment](../../poc/0/attachments/src/lib.rs) needs no `Clone` or `PartialEq` implementation. A departure carries the last matching value. A callback borrows the value. To edit the current record, load it by ID.

Import `WatchQuery` for `.watch()` on an existing query. A guarded source keeps its permit through every read. Pair revocable grants with `.allowed_by(&access)`. Call `access.revoke()` to stop delivery, including for an in-flight read or an already materialized baseline. Changing a column rule alone takes effect only when the query runs again. [The desk](../../poc/0/live/README.md) shares a query across listeners while giving each a separate view. A local projection needs full read permission and only changes what the listener compares. An observed answer is keyed by identity. A sort and limit on the original query affect membership. `current()` lists the members in key order.

Declaring and refining a watch performs no read. Its first listener waits for the baseline. Keep handlers short. A read provider opts in by implementing `Read::observe`. It must arrange signals before the initial read, support synchronous completion on the sampling thread and release the connection when its guard drops. One-shot providers refuse live answers.

A [live answer](../../poc/0/live/tests/queue.rs) belongs to the source and partition that supplied its baseline. If the next read selects another binding, or placement changes while a refresh is pending, the watch stops with a source error. Start a new watch to get the new baseline. A change of database sends no synthetic exit events. A placement callback does not signal a watch on its own. A polling provider detects the change on refresh.

## Map a managed query

Enable `kor-data/store` for [managed mapping](src/provider/managed.rs). It checks column origins and the required fields of optional values. Apply any mandatory restrictions before caller stages. A family supplies its layout and compiler dialect. A contributor declaring a rule needs neither compiler nor driver.

## Supply a store

[`DatabaseProvider::bind`](src/databases.rs) receives a checked model descriptor and partition layout. The family chooses its binding from that information. Implement [`Read`](src/provider.rs) to answer the selection with its visibility rule and requested fields. Implement `Write` separately. A directly supplied typed handle uses `Mapped<T>` to identify its model. A reader that knows the model can use `selection.typed::<T>()?` to obtain the original LinqR plan and mandatory visibility rule. Apply that rule before the caller’s stages. Data validates the proposal against the assembled rules. `Intent::Create` requires an unused key and `Intent::Replace` asks for an upsert. `Intent::Archive` and `Intent::Restore` express a contributed retention choice. `Intent::Delete` requests permanent removal. See the [relational family](../../families/kor-data-relational/README.md) for an example of [removal and key reuse](../../families/kor-data-relational/README.md#delete-and-reuse-a-key).

Keep the choice of business conditions with the application or contributor that requires them. The adapter executes the native operations and transactions, reports unsupported requests and distinguishes an uncertain outcome from a confirmed failure. A provider adding a stronger write guarantee needs a way for callers to select it.

For owned content, `provider::managed::owned_content::<T>()` checks declared paths against mapped leaves. Use `Proposal::record()` to capture pending bytes before consuming scalar parameters. Attach a reader in `Read::attach` for each complete row, before Data duplicates a lookup result. A scalar projection skips this step. Use `Blob::bind_from` with a private origin type when a subsequent write must verify the source of a handle.

For [Cargo discovery](../../core/kor/README.md#choose-what-participates), keep `kor-data` and the selected adapter as direct dependencies. A plain alias such as `data` opts out. An [explicit host](../../poc/0/databases/README.md#install-the-adapters-explicitly) can bundle the adapters itself. A provider that implements durable work uses [`DatabaseProvider::with_reaction`](src/databases.rs) to attach each declaration to the binding and [`Catalog::pending`](src/provider.rs) for inspection.
