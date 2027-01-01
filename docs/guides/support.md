# Save a Todo and build a support desk

Follow an ordinary save, a support team's rule and two ways to use the same question. The [current code](../../poc/0/relational/README.md) is in progress. These excerpts identify the relevant examples and tests. They do not claim a passing provider run for this checkout. Delivery, AI and the combined support application are design exercises.

## Save a Todo

The goal is a working first save with zero configuration when the environment supplies enough information. In Prelude, run this code inside an application scope with a writable binding. The [database example](../../poc/0/databases/tests/transaction.rs) explicitly names a model, supplies a database and allows creation. [Core](../../core/kor/README.md) can run independently of Data.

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

The Todo has a UUIDv7 before any database call. `new!` takes the business fields and generates the ID. Use a struct literal to supply an explicit key. `todo.save()` borrows the value, captures its fields and returns a future. The write resolves the destination when it runs. On success, `saved` is an ordinary `Todo`.

| Call | Effect under this key in the executing scope |
| --- | --- |
| `todo.save().await?` | Create or replace the live value. Repeating the call can replace an existing row. |
| `todo.upsert().await?` | Same operation as `.save()`. |
| `todo.insert().await?` | Require a new key. An occupied key causes a conflict. |

The [common caller](../../poc/0/records/src/lib.rs) supplies cases for [SQL](../../poc/0/relational/tests/records.rs) and [MongoDB](../../poc/0/document/tests/records.rs). A refused write returns the proposed value and the reason.

Find the unfinished items, mark them done and save each edit.

```rust
for mut todo in Todo::query(|t| !t.done).all().await? {
    todo.done = true;
    todo.save().await?;
}

assert!(Todo::require(id).await?.done);
```

The query yields plain `Todo` values. A projection such as `.select(|t| t.title)` yields just the requested field. Saving an older value can overwrite another person's edits, including fields you left alone. If the application needs a condition on a write, its owner must choose it and arrange enforcement. A GUIDv7 `last_updated` value could be one input. The conditional API is open.

Each save here commits independently. To ask for one commit, put the loop in a [transaction](../architecture/work-and-outcomes.md#a-transaction-adds-one-promise) on a compatible database. Rollback affects the database. Your Rust values retain their local edits.

## Enforce a rule across write paths

Suppose a support agent has one slot left. A supervisor assigns a ticket through the website while a background worker assigns another. Each sees a free slot. Only one assignment should commit.

[LinqR](https://github.com/sylin-org/LinqR) lets a supported predicate describe an answer on several sources. The support team chooses a stronger requirement for assignments. Every writer covered by its staffing rule must respect the agent's capacity. A website and a job can both use that operation.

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

The [domain](../../poc/0/domain/src/support.rs) uses KoR's `entity` feature without Data. The [domain tests](../../poc/0/domain/tests/support.rs) assign a ticket and query its stage in memory. The [relational tests](../../poc/0/relational/tests/symbols.rs) cover stored stage names and their declared order.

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

`ticket.assign(&sam)` sets both the stage and the owner in ordinary Rust. A delivery contributor can ask `Ticket::is_protected(&["description"])`. The application still edits, filters and saves a `String`. The [SQL example](../../poc/0/relational/tests/protected.rs) exercises a custom mask and a subsequent edit.

An optional ID lets Rust represent a missing assignee. The application must separately request a live relationship if it needs one. An author who wants a historical credit can choose different behavior.

### Put rules and invariants on the domain

```rust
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

Only `#43` needs attention. The same method works on a ticket and on a query proxy. `ticket.needs_attention()` answers for one value. `Ticket::query(|t| t.needs_attention())` describes the matching population.

This team declares that an assigned ticket must have an owner. The [SQL ticket example](../../poc/0/relational/tests/tickets.rs) covers a missing owner on insert and save. A [generic host](../../poc/0/records/tests/model.rs) can add an independent check, reject duplicate declarations and manage a different entity with no invariants.

Capacity needs a relationship across records. The [staffing contributor](../../poc/0/staffing/src/lib.rs) uses a simpler pair of models to specify which tickets count, whose capacity they consume and which field limits them. For the support pair the corresponding declaration would be as follows.

```rust
let staffing = Agent::limit(
    Ticket::rule(|t| t.assigned()),
    |t| t.assignee,
    |a| a.capacity,
)?;
```

The host must [bind that relationship](../../poc/0/partitions/tests/drafts.rs) to the participating stores. Under this rule, ticket `#44` continues to refer to Jo but uses no capacity because it is resolved. A capacity check must include all matching assignments for Jo, even those outside a supervisor's view.

### Taking a new assignment

Suppose the team also requires a new active owner to be on shift. The author would have to define when a reassignment, reopening or restore counts as a new assignment and enforce that choice against the relevant data. Jo could clock out while holding an existing ticket. This is a proposed transition rule. Neither the `on_shift` field nor the capacity declaration asks KoR to enforce it.

### Mutate directly without bypassing rules

With the staffing rule installed, this assignment should fail. Jo already holds ticket `#41`.

```rust
let mut ticket = Ticket::require(id_43).await?;
ticket.assign(&jo);
let Err(refusal) = ticket.save().await else {
    panic!("Jo was already at capacity");
};
assert!(matches!(refusal.reason, kor_data::Error::Rejected(_)));
```

Sam has one slot. Assigning `#43` to Sam would succeed on its own. If a worker tries to assign `#42` to Sam at the same time, at most one can commit under that rule. The [capacity experiment](../../poc/0/relational/tests/capacity.rs) tests the competing writes separately from the ticket's single-row invariant.

### Compare a refused edit

After a refusal, or before trying a write, a caller with `kor-data/guard` can compare a proposal to a permitted projection of the current value.

```rust
let answer = ticket.compare(&supervisor, AttentionItem::project).await?;
```

In the [supervisor example](../../poc/0/live/tests/restricted_watch.rs), an editor proposes “Account locked after reset” while another editor changes the description. Comparing the subjects shows the proposal and the live subject “Account locked”. Asking for the description returns `Conflict::Unavailable`, the same answer as a missing ticket.

[Comparison](../../pillars/kor-data/src/record/comparison.rs) uses the current permit and destination. It leaves both values alone. It gives no guarantee about a later save.

### Coordinate entities in one indivisible command

The team might want to close Jo's current ticket and assign another in one operation. The author can write an ordinary async function and choose a transaction.

```rust
use kor_data::transaction;

transaction(async {
    current.stage = Stage::Resolved;
    current.save().await?;
    next.assign(&jo);
    next.save().await?;
    Ok(())
}).await?;
```

If a write or final relationship check fails, the transaction can roll back both database changes. Propagating an error with `?` asks the transaction to stop. A handled failure can leave it able to commit. [Outcome handlers](../architecture/work-and-outcomes.md#a-handled-error-belongs-to-the-application) distinguish deliberate rollback, confirmed commit and an unknown outcome. The Rust variables keep the edits made to them. Publishing this operation or scheduling it for later requires separate choices.

### What if we changed the rule?

Suppose supervisors lower the threshold in `Ticket::needs_attention` from `8` to `7`. That one edit brings ticket `#42` into the queue. The query, proposed live stream, HTTP route, MCP tool and reaction below can all use the same predicate. This team only wants new transitions to produce jobs. It would have to request a backfill to draft replies for existing matches.

## Live queues and durable reactions

### Follow only the tickets that matter

```rust
let urgent = Ticket::watch(|t| t.needs_attention());
let unassigned = urgent.watch(|t| t.assignee.is_none());

unassigned.when(page_on_call);
urgent.when(show_card).otherwise(clear_card);
```

These calls describe the [watch contract](../architecture/capability-graph.md#from-a-declaration-to-a-live-answer) for a host with the required observation support. The first handler creates demand for the unassigned subset. The second uses the parent. Both reactions end with the support desk's scope. Existing matches form a quiet baseline.

Giving an urgent ticket an assignee while it remains in triage removes it from the unassigned subset alone. Resolving it removes it from the urgent queue. A source that refreshes periodically can miss intermediate changes. An application that must preserve a request through process loss needs a durable operation.

### React to net committed transitions

The [relational example](../../poc/0/relational/tests/reactions.rs) installs `on_enter("reminder", Todo::pending())` and checks the recorded work from another host. The following draft worker is a design exercise.

The team wants a draft when a ticket enters the attention queue. It chooses the allowed inputs, inference provider, review step and what to do with an outdated draft. Here it wants to compare the original committed row with the final proposal.

* If ticket `#42` goes from priority `7` to `10` and back to `7` in one transaction, the queue stays unchanged and the worker gets no job.
* On entry the team requires a durable request in the same transaction, even when no listener is running. A worker drafts a reply outside database locks. Sending the reply is a separate decision.
* The team requires its live queue to check permission before refresh and delivery. If access ends mid-read, discard the result and end the watch without reporting that tickets left the queue.

### Share a view across HTTP, MCP and a live stream

Supervisors need the ticket ID, subject and priority. The [SQL example](../../poc/0/relational/tests/tickets.rs) uses `Ticket::query(|t| t.needs_attention()).select(AttentionItem::project).all().await?`. The [MongoDB example](../../poc/0/document/tests/embedded.rs) checks which fields reached the caller for an embedded summary.

Publishing these fields is an explicit application choice.

```rust
#[view(Ticket)]
pub struct AttentionItem {
    pub id: Id<Ticket>,
    pub subject: String,
    pub priority: u8,
}
```

For a proposed [serving contributor](../study/serving.md#what-an-application-author-should-experience), give supervisors a named answer over this view. Offer it through HTTP, MCP and a live stream. The team requires the stream to cover the complete permitted set within a 500-row budget. Refuse a larger set so nobody mistakes a truncated page for the whole queue. [M1](../plans/delivery.md#the-entitycontroller-test) asks how little the author needs to declare.

One implementation gap is visible in the [restricted watch test](../../poc/0/live/tests/restricted_watch.rs). A local projection after a whole-record read cannot stand in for limiting the fields fetched. If the permit excludes a field, that watch can be refused even when the equivalent projected query succeeds.

### What if only the protected description changes?

Imagine a customer corrects a detail while the worker drafts a reply. In the proposed supervisor stream, the ID, subject, priority and queue membership are unchanged. There is nothing new to show.

The team can require a draft to match the description used to prepare it. It must then choose a way to check that condition when attaching the draft. Another application might keep the draft for human review. Neither requirement follows from `#[protected]`.

An ordinary save of a complete older ticket can write the older description back. If a supervisor's priority change must preserve concurrent edits, the application needs an operation that can deliver that guarantee. Selecting a narrower view controls what the supervisor learns. It does not turn a later full save into a partial update.

### Who decides what a caller sees?

A developer can assign `ticket.description = corrected_text;` and save as usual. `#[protected]` tells contributors that the author wants care with automatic representations. It leaves the Rust type alone.

For a field included in a conventional REST answer, show the value to a caller with access and mask it otherwise. In a separate partner response, the developer can supply `answer.description = "Ask the support team".into();`. Send that value unchanged. The stored description, supervisor queue and MCP answer are independent. A caller cannot ask for the original by posting a flag. See [developer sovereignty](../architecture/developer-sovereignty.md) and the [ADR-003 deprecation](../architecture/developer-sovereignty.md#adr-003-is-deprecated).

### Add capabilities without changing the ticket

Start with a [ticket that already has a business area](../../poc/0/relational/tests/branches.rs). Filtering on East or West is an ordinary query. Changing the field moves the same ticket between answers.

Independent partitions serve a different need. Ticket `#43` in one can be unrelated to `#43` in another. Saving a value from East in the West partition creates or replaces West's record. East stays untouched. A strict insert there refuses an occupied key. [Moving a ticket](../architecture/scope-and-destinations.md#put-this-ticket-in-the-archive) explicitly asks for an atomic transfer.

| New request | What the owner chooses |
| --- | --- |
| Offer the same service to another company | The solution can add [Tenancy](../architecture/tenancy.md). The control plane establishes the allocation at sign-in. The application keeps the same code. |
| Recover deleted tickets | A contributor can choose [retention](../../poc/0/archive/README.md). Specify the rules that apply on restore. |
| Change the database | Choose a compatible provider. Existing data needs an explicit transfer. Every operation covered by the staffing rule still needs a writer that can enforce it. |
| Offer the queue to an assistant | Choose the permitted view and action for MCP. Removing HTTP should leave those choices intact. |

## Inspect the decisions

These are proposed checks for the [delivery plan](../plans/delivery.md). [Current application inspection](../architecture/capability-graph.md#explain-a-running-app) can already help a maintainer identify declared inputs and installed contributors.

| Question | Evidence to look for |
| --- | --- |
| Why did this save fail? | Which operation ran, which resource and rules applied, and whether the outcome is known. Omit credentials and inaccessible records. |
| Who else uses this rule? | List known queries, views, jobs and actions. Mark gaps where ordinary Rust or an external service hides the answer. |
| What would a threshold change do? | Compare both predicates on the same facts. Show a witness such as ticket `#42`. Keep an inconclusive result explicit. |
| Does the last slot hold? | Run competing assignments against the actual provider. Inspect the final records, then repeat with a deliberately broken implementation to test the check. |
| Can a supervisor see a private edit? | Change only the description. Compare the permitted answers, stream updates and failure details. |

[Application story](../../README.md) · [Product vision](../../VISION.md) · [Who decides?](../architecture/ownership.md) · [Delivery plan](../plans/delivery.md)
