# KoR

KoR is a Rust meta-framework for business applications, currently in design.

Suppose you've written a Rust method that says which support tickets need attention. You'd like to use it to fill a live queue. A colleague needs the same rule for a daily report. Six months from now, when the team changes the cutoff, you'd like to edit that method and know who'll see the difference.

That's the experience we're designing for KoR. It also gives the person writing the reporting crate a way to work with rules from applications they've never seen.

> [KoR:Prelude](VISION.md#prelude) has no published runtime or Cargo workspace yet. The examples sketch the intended API for Rust 1.89 and later. The [prototype](docs/plans/prototype.md) and [delivery plan](docs/plans/delivery.md) describe how we'll test them.

[Start with a Todo](docs/guides/support.md#save-a-todo) · [Build a capability](#build-something-another-team-can-use) · [Vision](VISION.md) · [Documentation](docs/README.md)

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

let queue = Ticket::query(|t| t.needs_attention()).all().await?;
let changes = Ticket::query(|t| t.needs_attention()).watch().await?;
```

A customer reports that deliveries have stopped altogether.

```rust
let mut ticket = Ticket::require(ticket.id).await?;
ticket.priority = 9;
ticket.save().await?;
```

After the save commits, *Webhook retry delay* enters the queue. [LinqR](https://github.com/sylin-org/LinqR) gives the supported predicate a form that a query, a live feed and a future reporting crate can all understand.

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

If they want just the artwork for their own library, they can save it separately.

```rust
let artwork = poster.artwork.save().to(&library).await?;
```

The library might store the bytes in a database on a laptop and in an object store in production. The Marketing code should stay the same. Our [prototype](docs/plans/prototype.md) tests whether a team outside KoR can [build and share a capability like Poster](docs/study/contributor-sovereignty.md) using the same public interfaces we use.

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

- [Vision and six founding laws](VISION.md) explain what belongs to the author, the contributor and the core.
- [Documentation](docs/README.md) separates the adopted design, proposed experiments and earlier reviews.
- [Contributing](CONTRIBUTING.md) explains how to challenge a design with a concrete example. See the [agent guide](AGENTS.md), [Claude entry point](CLAUDE.md) and [compact index](llms.txt) for assisted work.

[Security](SECURITY.md) · [AI disclosure](AI-DECLARATION.md) · [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE)
