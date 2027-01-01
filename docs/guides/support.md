# Save a Todo and build a support desk

This is the detailed walkthrough behind [KoR's application story](../../README.md). Start with Active Record, then follow a ticket through competing assignments, a live supervisor queue and a protected AI draft. The [Revision 8 design](../architecture/decisions.md#6-revision-8-decision-ledger) is a specification. This example assumes a configured Data module. The [foundation epic](../plans/foundation.md) starts with an application that needs no store.

## Save a Todo

The [PoC 0 host](../../poc/0/relational/README.md) shows how to run this part today. The [staffing contributor](../../poc/0/staffing/README.md) exercises assignment capacity today using `Agent::limit`. The [ticket tests](../../poc/0/relational/tests/tickets.rs) run ordinary predicates, single-row invariants and named views on both SQL drivers. The relationship method, commands, ticket watches and AI examples describe the intended experience.

```rust
use kor::prelude::*;
use kor_data::Record;

#[entity]
pub struct Todo {
    pub title: String,
    pub done: bool,
}
```

In an application with a configured store, create your first item.

```rust
let todo = new!(Todo {
    title: "Ship the first release".into(),
    done: false,
});
let id = todo.id;
let saved = todo.save().await?;
assert_eq!(saved.id, id);
```

The Todo already has a UUIDv7 before the first database call. You can use that ID to link related values in memory. The first save creates the row.

Find the unfinished items, mark them done and save each edit.

```rust
for mut todo in Todo::query(|t| !t.done).all().await? {
    todo.done = true;
    todo.save().await?;
}

assert!(Todo::require(id).await?.done);
```

Each complete entity that KoR loads carries its observed revision in a `Tracked<Todo>`, just like the result of the first save. If someone else edits an item after the query, saving that stale copy returns a conflict. Each save in the loop commits independently. A projection such as a list of titles returns plain values. To get distinct titles, select the title first. KoR rejects a managed `.distinct().all()` over whole entities at compile time because it would lose the observation needed to save an edit.

`new!` is a small declarative macro for fresh entities with generated identities. Supply the business fields. Rust still reports missing fields, and the macro rejects both `id` and `..base`. Use an ordinary struct literal when supplying an explicit ID or a business key.

## Enforce a rule across write paths

Suppose a support agent has one slot left. A supervisor assigns a ticket through the website while a background worker assigns another. Each sees a free slot. Only one assignment should commit.

[LinqR](https://github.com/sylin-org/LinqR) lets a Rust predicate run against a collection, database or stream. KoR builds on that idea. The support team defines what counts as an assignment and how many an agent may hold. KoR uses the store to enforce that limit across every write path, including direct edits, commands and background jobs.

Start with two agents and four tickets. The labels `a1`, `a2` and `#41` through `#44` stand for typed IDs. Each example starts from this same snapshot.

| Agent | On shift | Capacity | Assigned tickets |
| --- | :---: | ---: | --- |
| Jo (`a1`) | Yes | 1 | `#41` |
| Sam (`a2`) | Yes | 1 | none |

| Ticket | Stage | Priority | Assignee | Subject |
| ---: | --- | ---: | --- | --- |
| 41 | `Assigned` | 5 | `Some(a1)` | Billing export timeout |
| 42 | `Triage` | 7 | `None` | Webhook retry delay |
| 43 | `Triage` | 9 | `None` | Login failure after SSO rotation |
| 44 | `Resolved` | 8 | `Some(a1)` | Audit log CSV formatting |

### Declare the domain once

These [declarations](../../poc/0/domain/src/support.rs) compile with the `entity` feature and LinqR, without Data. [Assign a ticket](../../poc/0/domain/tests/support.rs) and query its stage in memory. The [relational family](../../poc/0/relational/tests/symbols.rs) stores stage names and preserves their declared order.

```rust
use kor::prelude::*;

#[value]
pub enum Stage {
    Triage,
    Assigned,
    Resolved,
}

#[entity]
pub struct Agent {
    pub name: String,
    pub on_shift: bool,
    pub capacity: u64,
}

#[entity]
pub struct Ticket {
    pub subject: String,
    #[protected]
    pub description: String,
    pub priority: u8,
    pub stage: Stage,
    pub assignee: Option<Id<Agent>>,
}
```

By default, `#[entity]` adds a public `id` field. The generated types `AgentId` and `TicketId` are distinct, so Rust rejects a ticket ID in `assignee`. You can set `ticket.assignee = Some(agent.id)` before either record reaches storage.

`Id<T>` names the entity's key type, `<T as HasKey>::Key`. A field marked `#[key]`, such as `code: String` on a country, replaces the generated ID and keeps its declared type and value. Use a domain newtype if two business keys need to be distinct in Rust.

`ticket.assign(&sam)` sets both the stage and the owner in ordinary Rust. A delivery contributor can ask `Ticket::is_protected(&["description"])`. The application still edits, filters and saves a `String`. [Both SQL drivers](../../poc/0/relational/tests/protected.rs) preserve a custom mask and the original value when the author restores it.

The following commit checks are design targets. `Option<Id<Agent>>` declares an optional reference. When present on a live ticket, it must resolve to a live agent in the relationship's authorized scope at commit. Saving the ticket alone before its agent exists fails. A tenant cannot borrow an agent from another tenant. A shared parent, such as a country in a global catalog, needs an explicit scope binding.

### Put rules and invariants on the domain

```rust
#[entity]
impl Agent {
    /// An agent cannot exceed its capacity.
    #[must]
    fn within_capacity(&self) -> bool {
        self.tickets().query(|t| t.assigned()).count() <= self.capacity
    }
}

#[entity]
impl Ticket {
    pub fn assigned(&self) -> bool {
        self.stage == Stage::Assigned
    }

    pub fn needs_attention(&self) -> bool {
        self.stage == Stage::Triage && self.priority >= 8
    }

    /// An assigned ticket must name an owner.
    #[must]
    fn assigned_has_owner(&self) -> bool {
        !self.assigned() || self.assignee.is_some()
    }
}
```

Only ticket `#43` needs attention. Ticket `#44` keeps Jo's ID after resolution. It uses none of her capacity, but its reference still points to Jo. By default, even after `#41` is reassigned, that live reference prevents deleting Jo. If the business needs historical attribution, the author can choose its lifetime separately. Storing a snapshot is one option.

The same method works on a ticket and on LinqR's query proxy. `ticket.needs_attention()` answers for one value. `Ticket::query(|t| t.needs_attention())` describes the matching population. The single-row check `assigned_has_owner` belongs to `Ticket::model_policy()?`. The host combines it with installed contributions. See the [generic caller](../../poc/0/records/tests/model.rs). The cross-row `within_capacity` spelling remains a proposal.

Capacity depends on other rows. KoR's data layer combines the relationship, the fields used by the predicate and changes in scope or deletion status. It checks all active assignments in the applicable business scope, even when a caller may see only some of them.

### Taking a new assignment

The team also requires every new active owner to be on shift. The declaration syntax for this transition rule is still open. KoR checks it at persistence time by comparing the original and proposed active owners. A reassignment changes the owner. Reopening or restoring a ticket can activate an assignment even when the stored assignee stays the same. Jo can still clock out while holding an existing ticket. The store serializes competing changes for the affected agent so KoR can check shift eligibility and capacity against current data.

### Mutate directly without bypassing rules

```rust
let count = Ticket::query(|t| t.needs_attention()).count().await?;
// result: 1 (ticket 43)

let mut ticket = Ticket::require(id_43).await?;
ticket.assignee = Some(a1);
ticket.stage = Stage::Assigned;
ticket.save().await?; // refused: Agent `a1` is already at capacity 1 with ticket 41
```

Jo already holds `#41`. Sam (`a2`) has one slot. Assigning `#43` to Sam would succeed on its own. If a worker also tries to assign `#42` to Sam, at most one can commit.

| What you have | What the write means |
| --- | --- |
| A plain `Ticket` | `.save()` creates a record and returns `Tracked<Ticket>`. An existing key causes a conflict, including when a detached input carries that key. |
| A `Tracked<Ticket>` from a load or save | `.save()` checks the observed key, route, scope and revision. If two people load the same ticket, a save by one leaves the other's copy stale. |
| A detached value intended to replace existing state | `.upsert()` explicitly requests creation or replacement. KoR checks permission for the actual operation and enforces the same business rules. |

Only a successful commit publishes a new revision. A revision token cannot repeat for the same scoped key, even after hard deletion and recreation. A soft-deleted record requires an explicit restore.

### Compare a refused edit

You edited the subject while a colleague corrected a private description. Your save failed. What can the supervisor see?

```rust,ignore
let answer = ticket.compare(&supervisor, AttentionItem::project).await?;
```

With `kor-data/guard`, the [supervisor test](../../poc/0/live/tests/restricted_watch.rs) compares the two queue items using the supervisor's current permit. The proposed subject is “Account locked after reset”. The live subject is “Account locked”. Asking for the description returns `Conflict::Unavailable`, the same answer as a missing ticket.

The [comparison](../../pillars/kor-data/README.md#compare-an-edit) leaves your changes and the original observation intact. You can load the ticket again, review the current subject and decide whether to carry your edit forward.

### Coordinate entities in one indivisible command

When an operation spans multiple records or deserves a domain verb, mark a synchronous function with `#[command]`.

```rust
#[command]
pub fn assign(ticket: &mut Ticket, agent: &Agent) -> Result<()> {
    ticket.assignee = Some(agent.id);
    ticket.stage = Stage::Assigned;
    Ok(())
}
```

The attribute keeps the ordinary function and adds a module with the same name. This example uses a command that can be rehearsed and an application that has enabled durable jobs. A command declaration alone neither publishes it nor promises that arbitrary external work can be undone.

| Call | Effect |
| --- | --- |
| `assign(&mut ticket, &sam)?` | Changes plain Rust values in memory. A unit test needs no host or database. |
| `assign::call(id_43, a2).await?` | Loads authorized records, protects the `&Agent` read through commit and checks the proposed assignment in one transaction. |
| `assign::preview(id_43, a2).await?` | Reports permitted changes, checks and proposed reactions, then discards the proposal. A preview reserves no capacity. |
| `assign::submit(id_43, a2).await?` | Durably records the request. A worker checks current authority and eligibility when it runs. |

### What if we changed the rule?

Suppose supervisors lower the threshold in `Ticket::needs_attention` from `8` to `7`. That one edit brings ticket `#42` into the queue. The query, live stream, HTTP route, MCP tool and reaction below all use the same predicate. The default deployment policy leaves historical tickets alone, so changing the threshold queues no draft for `#42`.

## Live queues and durable reactions

### Follow only the tickets that matter

```rust
let urgent = Ticket::watch(|t| t.needs_attention());
let unassigned = urgent.watch(|t| t.assignee.is_none());

unassigned.when(page_on_call);
urgent.when(show_card).otherwise(clear_card);
```

The first handler creates demand for the unassigned subset. Refining the watch leaves the parent available to the second handler. Run these lines in the support desk's scope. Both reactions end with that scope. The [watch contract](../architecture/capability-graph.md#from-a-declaration-to-a-live-answer) pairs the starting answer with its continuation, so a save racing the initial read cannot fall between them. A ticket already in the queue at startup needs no new page.

Giving an urgent ticket an assignee while it remains in triage removes it from the unassigned subset alone. Resolving it removes it from the urgent queue. Each listener sees changes to its own authorized answer. A live handler ends with its owner. The team can also require a job to survive a process restart.

### React to net committed transitions

```rust
#[prompt("Draft an empathetic reply. Ask for missing facts rather than inventing them.")]
pub struct DraftReply {
    pub summary: String,
    pub response: String,
}
```

[The running example](../../poc/0/relational/tests/reactions.rs) uses `on_enter("reminder", Todo::pending())`. A fresh host can read the resulting work. The draft worker below is a design example.

The team adds `#[protected] pub draft: Option<DraftReply>` to `Ticket` and binds `prepare_reply` to `#[on_enter(Self::needs_attention)]`. If the ticket has no draft, the worker sends the description from an authorized snapshot to the model route the team chose. The team marks the draft because it can repeat customer details. The hint by itself neither sends text to a model nor selects a provider.

KoR compares the original committed row with the final proposal. Each consumer uses that pair differently.

- If ticket `#42` goes from priority `7` to `10` and back to `7` in one transaction, the queue sees no change and the worker gets no job.
- When a ticket enters the queue, KoR records the job in the same transaction. A worker reads the eligible ticket at revision `R` and runs inference outside database locks. Before saving the draft, KoR rechecks authority, eligibility, invariants and revision `R`.
- With no listeners, the required job still commits. For a live watch, KoR checks access before each refresh and again before delivery. If access is revoked while a read is pending, KoR discards the result and ends the watch without reporting that tickets left the queue.

### Share a view across HTTP, MCP and a live stream

Supervisors need the ticket ID, subject and priority. [The SQL test](../../poc/0/relational/tests/tickets.rs) already uses `Ticket::query(|t| t.needs_attention()).select(AttentionItem::project).all().await?`. [The MongoDB test](../../poc/0/document/tests/embedded.rs) projects a permitted draft summary and verifies what the server actually returned.

Publishing those three fields is an explicit decision. Install the definition with `app.with(support)`. The [host](../architecture/capability-graph.md#app-establishes-the-root-scope) supplies the starting scope. The same definition can participate in another app with different bindings.

```rust
#[view(Ticket)]
pub struct AttentionItem {
    pub id: Id<Ticket>,
    pub subject: String,
    pub priority: u8,
}

pub fn support(module: &mut DomainModule) {
    module.entities::<(Agent, Ticket)>()
        .read(Ticket::rule(|t| t.needs_attention()))
        .allow_role(Role::Supervisor)
        .select::<AttentionItem>()
        .http()
        .mcp("Tickets awaiting supervisor triage")
        .stream(AllOrError { max_rows: 500 });
}
```

This is a proposed declaration for one named answer. The [EntityController study](../study/serving.md#what-an-application-author-should-experience) also sketches a conventional REST resource. The syntax is open. [M1](../plans/delivery.md#the-entitycontroller-test) tests how little the author needs to say in each case.

The HTTP route, MCP tool and stream share `AttentionItem`. The stream needs the complete authorized set within its 500-row budget. A larger set causes an error so the subscriber never mistakes a truncated page for the whole queue.

### What if only the protected description changes?

Imagine a customer corrects a detail while the worker drafts a reply. The description changes and the ticket gets a new revision. The worker's old draft now fails its revision check. The supervisor stream stays silent because the ID, subject, priority and queue membership are unchanged. `AttentionItem` carries no storage revision that could reveal the correction.

Suppose the supervisor also has permission to raise priority. Should a private correction prevent them from raising it from `9` to `10`? The [independent review](../study/2026-12-29-preliminary/kor-revision-8-review.md#verdict-and-the-rust-an-author-writes) illustrates a command that checks the current priority while preserving the latest description. An ordinary tracked save still checks the complete revision.

One `Ticket` declaration answers three different questions. KoR keeps these responsibilities separate without asking the author to maintain three copies of the model.

| Question | Answer for this ticket |
| --- | --- |
| What must storage preserve? | The entire record, including the protected description and draft. Saving a priority edit preserves those fields. |
| What can a query inspect? | Application code can use the ordinary string. The supervisor queue allows no external filtering, sorting or selection on the description. |
| What may this caller receive? | A permitted supervisor receives only the three fields in `AttentionItem`. |

### Who decides what a caller sees?

A developer can assign `ticket.description = corrected_text;` and save as usual. `#[protected]` tells contributors that the author wants care with automatic representations. It leaves the Rust type alone.

For a field included in a conventional REST answer, show the value to a caller with access and mask it otherwise. In a separate partner response, the developer can supply `answer.description = "Ask the support team".into();`. Send that value unchanged. The stored description, supervisor queue and MCP answer are independent. A caller cannot ask for the original by posting a flag. See [developer sovereignty](../architecture/developer-sovereignty.md) and the [ADR-003 deprecation](../architecture/developer-sovereignty.md#adr-003-is-deprecated).

### Add capabilities without changing the ticket

In the [branch example](../../poc/0/partitions/README.md#open-the-branchs-recycle-bin), East and West each have a ticket `#43`. A supervisor in East can assign East's ticket without learning whether West has one. Including archived tickets still shows only East's records. Moving between branches while editing leaves the proposed change in hand and both records untouched.

Now imagine a customer moves to a dedicated database. Under the [proposed placement rules](../architecture/open-decisions.md#let-a-session-establish-scope), the owner arranges the transfer. The next verified session uses that allocation. The supervisor still asks for ticket `#43`. A worker processing every customer runs the same operation once per authorized scope. Neither has to choose an adapter.

| Next requirement | How the application changes |
| --- | --- |
| Separate tenant or branch data | Add a scope contributor. Reads, writes, jobs and streams must all honor the scope. |
| Recover deleted tickets | Add soft deletion. A restore still checks tenant boundaries, shift eligibility and capacity when it reactivates an assignment. |
| Serve both branches from one app | Give East SQLite and West PostgreSQL. The branch selects the store for the operation. A store that cannot protect the last slot must refuse the assignment. |
| Offer the queue to an assistant | Choose the permitted view and action for MCP. Removing the HTTP API leaves those choices intact. |

## Inspect the decisions

The tools use the same LinqR plans and domain bindings that the application uses. These are design goals for the [delivery plan](../plans/delivery.md).

| Capability | Purpose |
| --- | --- |
| `kor explain` | Print the active storage route, scope axes, compiled predicates, reverse triggers, HTTP/MCP/stream/job consumers, and concurrency guarantees for any entity, rule, or command. |
| Optional index advice | Check candidate indexes against the SQL the adapter actually emits and the database's query plan. Advice never creates or changes an index. |
| `kor verify` and `kor diff` | Check supported single-row implications with LinqR, show witnesses for changed rules and list affected bindings. An inconclusive result stays `Unknown`. |
| `kor::sim` | Run single-threaded deterministic schedules with virtual clocks, worker crashes between inference and commit, mid-stream authority revocations, and targeted race contention. |
| Untrusted query admission | Accept external JSON (`linqr-wire`) or console (`linqr-codec`) queries constrained by per-caller `Permit` column grants, row scopes, and window caps. |
| `wasm32` domain sharing | Compile pure domain crates (`kor` with `--no-default-features`) to WebAssembly so browser and edge clients evaluate identical `Rule<T>` and single-row `#[must]` checks. |
| Sovereign LAN mesh | Run standalone as a single `#![forbid(unsafe_code)]` binary, or enable `kor-koi` to join an enrolled [Koi](https://github.com/sylin-org/koi) and [S²](https://github.com/sylin-org/s2) LAN with post-quantum `ML-DSA-65` identity and local GPU discovery. |

<details>
<summary>Inspecting a rule and previewing a threshold change</summary>

```text
$ kor explain Ticket::needs_attention
Source       tickets (KoR Data / Relational / SQLite, managed)
Scopes       Tenancy, SoftDelete (active records only)
Predicate    stage == Stage::Triage && priority >= 8
View         AttentionItem (id, subject, priority)
Excluded     description, draft
Consumers    HTTP GET /tickets/needs-attention
             MCP  tickets_needs_attention (Role::Supervisor)
             SSE  KeyedView<TicketId, AttentionItem> (AllOrError { max_rows: 500 })
             Job  Ticket::prepare_reply (TransactionalOutbox, OnDeploy::NewTransitionsOnly)
```

```text
$ kor diff Ticket::needs_attention
Change       Widened eligibility (priority >= 8 -> priority >= 7)
Witness      Ticket { stage: Triage, priority: 7, .. } (matches seed row #42)
Affected     1 HTTP route, 1 MCP tool, 1 keyed stream, 1 on_enter reaction
Backfill     0 historical jobs enqueued (OnDeploy::NewTransitionsOnly)
```

</details>

[Application story](../../README.md) · [Product vision](../../VISION.md) · [Study index](../study/2026-12-29-preliminary/README.md) · [Delivery plan](../plans/delivery.md)
