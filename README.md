# KoR

KoR is a general-purpose Rust meta-framework for building applications and frameworks, currently in [Prelude](VISION.md#prelude). A bot following posts, a pipeline processing files and a support desk watching tickets can all describe what interests them and let KoR manage the observation.

Suppose you've written a Rust method that says which support tickets need attention. You'd like to use it to fill a live queue. A colleague needs the same rule for a daily report. Six months from now, when the team changes the cutoff, you'd like to edit that method and know who'll see the difference.

That's the experience we're designing for KoR. It also gives the person writing the reporting crate a way to work with rules from applications they've never seen.

## Explore the Prelude experiments

**Prelude status.** These are working experiments with evolving APIs. Start with the [checklist](poc/0/checklist/src/lib.rs). With SQLite in the application’s dependencies, `kor::app!()?.build()?` gives an ordinary entity a database. Its [first save](pillars/kor-data/README.md#use-the-database-i-added) creates the file. An [independent contributor](scripts/check_conventions.py) can use that same database for a model the application never sees. See the [delivery plan](docs/plans/delivery.md) for current limits.

- [Run a function](core/kor/README.md#run-a-rust-function), [connect modules](core/kor/README.md#bind-a-consumer) and [inspect its declared consumers](core/kor/README.md#ask-about-a-change).
- [Assign a ticket](poc/0/domain/tests/support.rs) before you have a database. [Mark a field](core/kor/README.md#mark-a-field-for-a-delivery-contributor) and keep control of the text you write.
- [Give a Todo an identity](core/kor/README.md#give-a-model-an-identity). Compare how [SQLite and PostgreSQL](poc/0/relational/README.md) and [MongoDB](poc/0/document/README.md) handle a save. See how a staffing application asks to [protect the last slot](families/kor-data-relational/README.md#protect-the-last-slot) when two people claim it at once.
- [Watch a queue](poc/0/live/README.md) and [prepare previews](poc/0/previews/README.md). Close the queue. The worker still has a job to do.
- [Save a picture](pillars/kor-media/README.md#save-the-picture-or-the-work-that-owns-it), [choose where its bytes live](poc/0/placement/README.md), [use one decode twice](poc/0/assets/recipe.md), [find similar colors](poc/0/colors/README.md) or [search a caption](poc/0/captions/README.md).

A checklist needs one switch to include completed tasks. Everything after the switch stays the same.

```rust
let tasks = if show_completed { Todo::all() } else { Todo::query(|t| !t.done) };
let page = tasks.order_by(|t| t.title).select(|t| t.title).page(20).await?;
```

[Await the query](pillars/kor-data/README.md#read-a-set) to collect the whole answer, or use `.stream()` to read one item at a time. For a specific task, `Todo::get(id).await?` returns an optional value. Add `.require()` before the await when the work needs that task to exist.

The support story below also shows proposed syntax for subscriptions, reporting and serving an application.

[Build and test KoR](CONTRIBUTING.md#rust-checks) · [Start with a Todo](docs/guides/support.md#save-a-todo) · [Build a capability](#build-something-another-team-can-use) · [Vision](VISION.md) · [Documentation](docs/README.md)

## What changes when you add a capability?

Enable the `launcher` feature on `kor`. If the modules in your application already declare the work to run, this is your entire `main.rs`.

```rust
kor::main!();
```

Add a compatible reporting crate to `Cargo.toml` and leave `main.rs` alone. A direct dependency such as `acme-kor-reports` supplies its own module. At startup you see what loaded, including any modules that contributor brought along. Your reports can still write to standard output. KoR sends the list to standard error.

If your application already has a runtime, it can keep control of the clock, I/O and stop signal. Give KoR the work to run for the lifetime of the app.

```rust
let mut app = App::builder().with(inbox()).build()?;
app.launch(async |_| {
    monitor();
    stop.await;
    Ok(())
}).await
```

The app starts the declared work and finishes cleanup when the body returns, including on error. The same modules work in either host.

[Run your own operation](core/kor/README.md#start-an-application) · [Embed KoR in an existing runtime](core/kor/README.md#use-your-own-runtime) · [Publish a contributor](core/kor/README.md#publish-a-contributor) · [See what loaded](core/kor/README.md#see-what-loaded)

## Hear about new outages

With `watch` enabled, an ordinary function can describe which outages deserve a report.

```rust
fn monitor() {
    let required = Capability::watch(|c| c.required);
    let missing = required.watch(|c| c.unavailable());

    missing.when(report_outage).otherwise(clear_report);
}
```

Call `monitor()` in the body of `kor::main!` or inside an operation. The function returns. The [enclosing scope](core/kor/README.md#who-owns-the-reaction) keeps listening. Existing outages stay quiet. If one resource leaves the list, `clear_report` gets its last matching value. Your own [jobs, posts and events](core/kor/README.md#follow-your-own-data) use the same vocabulary.

Suppose mail can go through either of two relays. One failed relay is worth recording. What deserves a page is a team losing every relay it can use for ten seconds.

```rust
let blocked = app.of::<Relay>().all_unavailable();
blocked.for_at_least(Duration::from_secs(10)).when(page);
```

The handler gets the affected input. A team pinned to one relay can lose service while another keeps sending. The [host supplies time](core/kor/README.md#report-an-outage-only-when-every-route-fails) and the relay contributor decides [when to retry](core/kor/README.md#retry-a-temporary-failure).

## Why is this relay open?

You can ask while the app is running and keep the answer after shutdown.

```rust
let facts = app.explain();
println!("{}", facts.why("mail/relay")?);
```

If you take that relay away, which declared consumers lose their last route? `facts.without("mail/relay")?` follows the choices the app already made. [Explore the answer with LinqR](core/kor/README.md#explain-what-is-running) without opening a connection or running a health check.

## Save the first ticket

Declare the [support model](poc/0/domain/src/support.rs) and work with tickets in memory. The host in the [relational experiment](poc/0/relational/tests/tickets.rs) supplies a database. The application model stays the same for SQLite and PostgreSQL. Here’s the part a ticket author writes.

```rust
use kor::prelude::*;
use kor_data::Record;

#[value]
pub enum Stage { Triage, Assigned, Resolved }

#[entity]
pub struct Ticket {
    pub subject: String,
    pub stage: Stage,
    pub priority: u8,
}

let ticket = new!(Ticket {
    subject: "Webhook retry delay".into(),
    stage: Stage::Triage,
    priority: 7,
}).save().await?;
```

KoR gives a new ticket a UUIDv7 identity. You can declare your own key instead. `save` writes the ticket by key in the current scope. If the key is new it creates the record. If the key exists it replaces the stored value. Use `insert` when a duplicate should fail.

Load the ticket, change its subject and save it again. The result of the read is a `Ticket`. If this editor needs to detect competing edits, that’s a separate [application decision](docs/architecture/ownership.md#who-asked-for-this-behavior).

`ticket.delete().await?` removes the record by key. An application can add [Archive](poc/0/archive/README.md) to keep deleted tickets for restore.

## Give the team a live queue

> Show us tickets still in triage with priority eight or higher.

```rust
#[entity]
impl Ticket {
    pub fn needs_attention(&self) -> bool {
        self.stage == Stage::Triage && self.priority >= 8
    }
}
```

You can ask about a ticket in a unit test or use the same method to [query a store](poc/0/relational/tests/tickets.rs). The queue needs only three fields.

```rust
#[view(Ticket)]
struct AttentionItem {
    id: Id<Ticket>,
    subject: String,
    priority: u8,
}

assert!(!ticket.needs_attention());

let queue = Ticket::query(|t| t.needs_attention())
    .select(AttentionItem::project)
    .await?;
```

To [require an owner](poc/0/domain/src/support.rs) on assigned tickets, mark the check with `#[must]`. A failed save returns the proposed ticket for correction. A contributor can add another requirement without editing this model.

When branch is part of the business, give tickets a `branch` field. A team asks for its queue with `Ticket::query(|t| t.branch == user.branch)`. A supervisor can ask about several branches. [Serving another customer](docs/architecture/scope-and-destinations.md) is a separate decision that belongs to the solution's contributors.

The next step in the design is to keep the answer live.

```rust
let urgent = Ticket::watch(|t| t.needs_attention());
urgent.when(add_to_queue).otherwise(remove_from_queue);
```

The query answers a one-time question. Declaring the watch opens nothing. The first `when` establishes the starting queue. The [scope running this code](docs/architecture/capability-graph.md#who-owns-a-reaction) keeps listening after the helper returns. Only a subsequent entry calls `add_to_queue`.

A customer reports that deliveries have stopped altogether.

```rust
let mut ticket = Ticket::get(ticket.id).require().await?;
ticket.priority = 9;
ticket.save().await?;
```

After the save commits, *Webhook retry delay* enters the queue. The writer has no listeners to call. [LinqR](https://github.com/sylin-org/LinqR) lets the queue, a live feed and a future reporting crate use the same predicate. When the last listener leaves, KoR releases work held solely for that watch. See [how a watch starts and stops](docs/architecture/capability-graph.md#from-a-declaration-to-a-live-answer).

## Let the application grow

A ticket moves from West to East. If area belongs to the business, change `ticket.area` and save. Its identity stays the same.

Keeping a second copy is a different request. In the [partition experiment](poc/0/partitions/README.md), the same key can identify separate records in separate partitions. The temporary destination applies to the work in the block.

```rust
use kor_data::{partition, with};

with(partition("archive"), async {
    ticket.save().await?;
    Ok(())
}).await?;
```

The original remains where it was. For a transfer, see [scope and destinations](docs/architecture/scope-and-destinations.md).

A [staffing application](poc/0/relational/tests/transaction_limits.rs) uses a different ticket model. Its authors chose to enforce an assignment limit. To release a slot and lower capacity in one commit, they can use ordinary saves.

```rust
use kor_data::transaction;

transaction(async {
    ticket.assigned = false;
    ticket.save().await?;
    agent.capacity = 0;
    agent.save().await?;
    Ok(())
}).await?;
```

If the declared limit fails at commit, the database rolls back both changes. The caller still owns the edited Rust values. See [how to handle a recoverable error](pillars/kor-data/README.md#save-edits-together). [Publishing the supervisor API](docs/plans/delivery.md#the-entitycontroller-test) is planned.

| The team needs | What you decide |
| --- | --- |
| A supervisor dashboard and an assistant | Publish the ID, subject and priority to supervisors over the web and through the Model Context Protocol (MCP). Keep private correspondence out of both answers. |
| A draft reply for each new urgent ticket | Choose the rule that starts the work and the model allowed to read the request. Decide what to do if the customer adds information while the draft is being written. |
| A night shift that shares the queue | Define how many assignments an agent may hold. A supervisor and a worker competing for the last slot must respect the same limit. |
| A daily report by branch | Give the reporting contributor the existing rule, the grouping and the audience. |

Adding a capability publishes nothing on its own. You choose what runs and who may use it. Defaults fill in the rest. For instance, a generated REST answer can mask a protected phone number. If your partner directory supplies the branch number for that field, the recipient gets exactly that value.

[Follow the support desk through its first race](docs/guides/support.md#enforce-a-rule-across-write-paths) · [Explore a one-line REST resource](docs/study/serving.md) · [Who controls the answer?](VISION.md#developer-sovereignty-in-practice)

## Build something another team can use

“Keep the artwork. Let me try a different headline.”

A [Poster](poc/0/poster/README.md) has a title and a picture. With a picture and an artwork catalog in the current app, its caller can write the following.

```rust
let mut poster = Poster::new("Night Market", picture);
let work = poster.artwork.save().await?;
poster.title = "After Hours".into();
let proof = poster.render().await?;
```

The original picture now has its own catalog entry. In the [design](docs/architecture/ownership.md#what-changed), an edited picture gets its own identity when saved. The new headline and the proof stay in memory. To save the composition as well, give the app a store for `Poster` and call `poster.save().await?`.

[Marketing](poc/0/marketing/README.md) combines those operations. It renders a page first and saves the original picture. [Press](poc/0/press/README.md) can use the result after the host shuts down.

```rust
let campaign = Campaign::new("Night Market");
let release = campaign.render_and_save_original(picture).await?;
let figure = press_copy(&release, "A yellow sun over the water.")?;
```

That prepares an HTML figure. The application decides where to send it. To keep the finished print instead, see [which picture survives a restart](poc/0/exhibit/README.md). See the [complete host](poc/0/exhibit/src/main.rs) for a version with a local model and SQLite. The [Sound contributor](poc/0/sound/README.md) uses the same field and storage capabilities to query the duration of recordings.

Our eighth founding law is [make intent executable](VISION.md#make-intent-executable-in-practice). Could you have guessed the call from the request? Reading it back, could you tell what got saved? [Our first-use review](docs/study/2026-12-31-intent/README.md) asks both questions of the current code.

Apply the same test to the person writing a storage adapter. If the library can already copy an object by reading and writing it, a new store gets that behavior for free. A store that can copy the same object on the server can supply a faster implementation. [Capability families](docs/architecture/capability-families.md) describe how we want that reuse to work across KoR.

A gallery can move to a private database without changing a line of Marketing. The operator adds a destination and selects it at sign-in. Existing records need a separate transfer. See how [a registry](poc/0/registry/README.md) and [training exercises](poc/0/rehearsal/README.md) compose around the same [checklist](poc/0/checklist/README.md). Both use [ordinary configuration](docs/architecture/configuration.md).

## Six months later, change one decision

> Include priority-seven tickets in the supervisor queue. Leave the backlog alone when generating drafts.

Change `8` to `7` in `Ticket::needs_attention`. Before deploying, a developer or coding agent should be able to ask `kor diff` which registered consumers the edit affects. For the team that added the report, we'd expect something like this.

```text
Ticket::needs_attention     priority >= 8  →  priority >= 7
Newly eligible example      Triage, priority 7
Readers                     Supervisor dashboard, MCP tool, live feed, branch report
Work on future entries      Prepare a draft reply
Historical drafts queued    0
```

The dashboard and report now include older priority-seven tickets. Only tickets that enter the queue through a subsequent save get a new draft.

## Explore KoR

- [Vision and founding laws](VISION.md#founding-laws) explain what belongs to the author, the contributor and the core.
- [Documentation](docs/README.md) separates the adopted design, proposed experiments and earlier reviews.
- [Contributing](CONTRIBUTING.md) explains how to challenge a design with a concrete example. See the [agent guide](AGENTS.md), [Claude entry point](CLAUDE.md) and [compact index](llms.txt) for assisted work.

[Security](SECURITY.md) · [AI disclosure](AI-DECLARATION.md) · [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE)
