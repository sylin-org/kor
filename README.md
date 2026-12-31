# KoR

KoR is a general-purpose Rust meta-framework for building applications and frameworks, currently in [Prelude](VISION.md#prelude). A bot following posts, a pipeline processing files and a support desk watching tickets can all describe what interests them and let KoR manage the observation.

Suppose you've written a Rust method that says which support tickets need attention. You'd like to use it to fill a live queue. A colleague needs the same rule for a daily report. Six months from now, when the team changes the cutoff, you'd like to edit that method and know who'll see the difference.

That's the experience we're designing for KoR. It also gives the person writing the reporting crate a way to work with rules from applications they've never seen.

> In the [current library](core/kor/README.md) you can compose modules, borrow their values, [resolve settings](core/kor/README.md#resolve-a-setting) and query the installed structure. You can [connect Rust functions](core/kor/README.md#bind-a-consumer), [keep inputs local](core/kor/README.md#keep-inputs-local), [ask who depends on a provider and what happens if you remove it](core/kor/README.md#ask-about-a-change), [carry a choice across tasks](core/kor/README.md#run-work-in-context), [share a resource](core/kor/README.md#share-a-resource) and [let the host finish cleanup](core/kor/README.md#let-the-host-finish-cleanup). The `watch` feature supports [events and live answers](core/kor/README.md#watch-a-changing-answer). In PoC 0 you can also [give a Todo an identity and query a collection](core/kor/README.md#give-a-model-an-identity), save and edit it on [SQLite or PostgreSQL](poc/0/relational/README.md) or [MongoDB](poc/0/document/README.md), [protect a shared limit](families/kor-data-relational/README.md#protect-the-last-slot), [copy immutable files](pillars/kor-storage/README.md), [keep a document's bytes in SQL or in a directory](poc/0/placement/README.md), [save a picture independently](pillars/kor-media/README.md#save-the-picture-or-the-work-that-owns-it), [make two previews from one image](poc/0/assets/recipe.md) or [follow the live preview queue](poc/0/live/README.md). The ticket and storage APIs below are proposals. [Build and test KoR](CONTRIBUTING.md#rust-checks).

[Run a function today](core/kor/README.md#run-a-rust-function) · [Start with a Todo](docs/guides/support.md#save-a-todo) · [Build a capability](#build-something-another-team-can-use) · [Vision](VISION.md) · [Documentation](docs/README.md)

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

If you take that relay away, which teams lose their last route? `facts.without("mail/relay")?` follows the choices the app already made. [Explore the answer with LinqR](core/kor/README.md#explain-what-is-running) without opening a connection or running a health check.

## Save the first ticket

With a store configured, the support team starts here.

```rust
use kor::prelude::*;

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

If you've used Active Record, this should feel familiar. The ticket gets an ID before the first database call. Saving a new ticket creates the record. You can load it later, edit a field and save again. If someone else got there first, you get a conflict and keep your proposed edit.

You can supply a business key instead. An explicit `.upsert()` asks for replacement when a record already exists. [See what each save means.](docs/architecture/decisions.md#saving-a-value)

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

The same method works in a unit test, a query and a subscription.

```rust
assert!(!ticket.needs_attention());

let count = Ticket::query(|t| t.needs_attention()).count().await?;
let urgent = Ticket::watch(|t| t.needs_attention());
urgent.when(add_to_queue).otherwise(remove_from_queue);
```

The count answers a one-time question. Declaring the watch opens nothing. The first `when` establishes the starting queue. The [scope running this code](docs/architecture/capability-graph.md#who-owns-a-reaction) keeps listening after the helper returns. Only a subsequent entry calls `add_to_queue`.

A customer reports that deliveries have stopped altogether.

```rust
let mut ticket = Ticket::require(ticket.id).await?;
ticket.priority = 9;
ticket.save().await?;
```

After the save commits, *Webhook retry delay* enters the queue. The writer has no listeners to call. [LinqR](https://github.com/sylin-org/LinqR) lets the queue, a live feed and a future reporting crate use the same predicate. When the last listener leaves, KoR releases work held solely for that watch. See [how a watch starts and stops](docs/architecture/capability-graph.md#from-a-declaration-to-a-live-answer).

## Let the application grow

| The team needs | What you decide |
| --- | --- |
| A supervisor dashboard and an assistant | Publish the ID, subject and priority to supervisors over the web and through the Model Context Protocol (MCP). Keep private correspondence out of both answers. |
| A draft reply for each new urgent ticket | Choose the rule that starts the work and the model allowed to read the request. A draft based on an outdated description must never overwrite a correction. |
| A night shift that shares the queue | Define how many assignments an agent may hold. A supervisor and a worker competing for the last slot must respect the same limit. |
| A daily report by branch | Give the reporting contributor the existing rule, the grouping and the audience. |

Adding a capability publishes nothing on its own. You choose what runs and who may use it. Defaults fill in the rest. For instance, a generated REST answer can mask a protected phone number. If your partner directory supplies the branch number for that field, the recipient gets exactly that value.

[Follow the support desk through its first race](docs/guides/support.md#enforce-a-rule-across-write-paths) · [Explore a one-line REST resource](docs/study/serving.md) · [Who controls the answer?](VISION.md#developer-sovereignty-in-practice)

## Build something another team can use

Suppose you're writing a crate called Poster. You use Media to resize supplied artwork, ask an AI provider for an image when the caller has none, and use Storage to keep the original. To those contributors, you're an application developer.

Now someone writing a Marketing crate wants a poster for a campaign. Here's how little they should need to know about your dependencies.

```rust
let poster = campaign.poster().generate().await?;
let poster = poster.save().await?;
```

If they want just the picture, [Media already lets them choose a gallery](pillars/kor-media/README.md#choose-a-gallery).

```rust
let artwork = poster.artwork.save_to(&library).await?;
```

The library might store the bytes in a database on a laptop and in an object store in production. The Marketing code should stay the same. Our [prototype](docs/plans/prototype.md) tests whether a team outside KoR can [build and share a capability like Poster](docs/study/contributor-sovereignty.md) using the same public interfaces we use.

That promise extends to the person writing the storage adapter. If the library can already copy an object by reading and writing it, a new store gets that behavior for free. A store that can copy the same object on the server can supply a faster implementation. [Capability families](docs/architecture/capability-families.md) describe how we want that reuse to work across KoR.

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

- [Vision and seven founding laws](VISION.md#seven-founding-laws) explain what belongs to the author, the contributor and the core.
- [Documentation](docs/README.md) separates the adopted design, proposed experiments and earlier reviews.
- [Contributing](CONTRIBUTING.md) explains how to challenge a design with a concrete example. See the [agent guide](AGENTS.md), [Claude entry point](CLAUDE.md) and [compact index](llms.txt) for assisted work.

[Security](SECURITY.md) · [AI disclosure](AI-DECLARATION.md) · [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE)
