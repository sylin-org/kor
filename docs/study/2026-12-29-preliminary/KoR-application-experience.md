# KoR · From the first save to a growing application

29 December 2026 · Design discussion following Revision 5 · [Independent review brief](KoR-application-experience-review-prompt.md)

> Historical proposal. The [Revision 6 contract](kor-revision-6-record.md#saving-a-value) reserves replacement without a prior observation for explicit `.upsert()`. [Revision 7](kor-revision-7-record.md#identity-and-construction) adopts `new!` for fresh generated identities.

**Can I start with the simplest useful version of my application and keep that code when the application grows?**

That's the question KoR should answer for a developer choosing a framework. It's also a practical test for contributors. If adding a capability forces an application author to revisit unrelated business code, find out which decision the framework failed to carry forward.

KoR is at the specification stage. The examples below describe the proposed experience. They distinguish the direction the maintainer chose, candidate Rust syntax, and questions that still need evidence.

## 1. What we want a newcomer to experience

Call the project **KoR**, pronounced “core.” Let the name suggest the application core and the meaning shared by its capabilities. The family history can stay in the architecture notes.

The most persuasive moment in .NET Koan's quickstart comes when the reader restarts the app and the Todo is still there. The second comes much later, when the reader realizes the application still speaks in Todos. KoR should earn both moments.

### A possible opening for the README

> **KoR**
>
> Start with a Rust struct. Save it, query it, and give it new capabilities as your application grows.

You're making a list of things to do.

```rust
#[entity]
pub struct Todo {
    pub title: String,
    pub done: bool,
}
```

Add the first item. This is one candidate spelling for construction.

```rust
let mut todo = Todo! {
    title: "Ship something useful".into(),
    done: false,
}.save().await?;
```

Find the work that remains.

```rust
let pending = Todo::query(|t| !t.done).all().await?;
```

Finish it.

```rust
todo.done = true;
todo.save().await?;
```

Restart the app. Look up the same Todo. It's still done.

That's a complete first story. When the quickstart ships, include the actual Cargo dependency, the smallest working host, a run command and the observable result. A reader should be able to reproduce it from an empty directory. Leave the inner workings behind an expandable explanation.

### What happens six months later?

Keep the same application throughout. Show the change the developer makes, the behavior they get and the code they get to keep.

| The next request | What the walkthrough should demonstrate |
|---|---|
| “Don't let two people overwrite each other's work.” | Load a Todo twice. Save one copy. Show the stale copy receiving a useful conflict from the same `.save()` call. |
| “Organize work into projects.” | Add `project: Id<Project>`. Build the relationship before either object is saved. |
| “Keep the team's open list up to date.” | Use the same pending-work predicate for a list, a count and a live subscription. |
| “Let our website and an assistant complete tasks.” | Expose one authorized operation and a deliberate public view. Exercise both entry points. |
| “Several organizations now use this.” | Add tenancy. Show the original query and save respecting the active organization. Verify one attempted cross-tenant access. |
| “Find work by meaning.” | Add search to the existing model. Show that authorized search results respect the same tenant, deletion and visibility rules. |
| “We need a different database.” | Check guarantees, migrate the data and rerun the original example. Explain any capability the destination cannot support. |

The strongest demonstration of composition is a new capability inheriting earlier decisions. A team adds search once. Existing tenants, permissions, lifecycle policies and explicitly enabled surfaces must continue to agree. Adding a provider must never silently publish a new endpoint or broaden a caller's access.

Then revisit the two lines that finish a Todo. They should still be the right code.

The support desk belongs later in the story. It gives us a harder example for capacity, concurrent writers, durable reactions and `kor explain`. Lowering the triage threshold from eight to seven should give a human or coding agent one business edit and a way to inspect the consequences. Show the newly eligible ticket, the affected consumers and why the default deployment policy schedules zero historical AI jobs.

## 2. What declaring an entity buys you

**Identity comes with entityhood.** Omitting `id` from the source declaration asks KoR to supply it. A freshly constructed entity must already have a usable identity before any database call.

| Declaration | Intended meaning |
|---|---|
| No key or `id` field | Generate a public `id` field with a nominal, UUIDv7-capable type such as `TodoId`. Supply its value automatically. |
| Explicit `id` field | Honor the chosen representation. Specify generation policy for each supported representation. |
| A field marked `#[key]` | Use that field's value as the entity key. Suppress the conventional UUID field and generator. |

```rust
#[entity]
pub struct Country {
    #[key]
    pub code: String,
    pub name: String,
}
```

Saving Brazil under `"BR"` should address that key. Lookups, references, joins and wire schemas must all agree. Conflicting declarations, missing natural keys, mutable keys and composite keys need explicit decisions and diagnostics.

This is why identity must exist before the first save.

```rust
let project = Project! { name: "Launch KoR".into() };
let task = Task! {
    project: project.id,
    title: "Write the quickstart".into(),
};
```

The application can construct the relationship in memory. Persistence still has to respect reference integrity and atomicity. For non-`Copy` keys, the API needs a sound borrowing or cloning convention.

**Persistence provenance has a separate job.** The entity owns its identity. `Tracked<T>` remembers the identity, revision, route and scope observed by this particular instance. A plain `&Agent` can supply `agent.id` to a domain method. A revision stamp remains private to the persistence layer.

## 3. What save promises

Use `.save()` for ordinary persistence. Let a developer choose `.insert()` or `.update()` when existence itself is a business condition. A caller should never need to query existence just to pick a verb.

| Call or situation | Proposed contract |
|---|---|
| Fresh conventional entity, `.save()` | Use its generated UUIDv7. The ordinary result is a newly persisted, tracked entity with that same ID. |
| Intentional supplied key, `.save()` | Upsert within the authorized scope. Apply the permissions and invariants appropriate to the actual operation. |
| Previously loaded or saved entity, `.save()` | Honor the observed revision, route, scope and identity. A stale copy cannot overwrite a newer one or recreate a deleted row. |
| `.insert()` | Require absence atomically. |
| `.update()` | Require existence atomically. Preserve any observed revision condition. |

This table is a proposal for review. **A populated ID alone cannot distinguish these cases.** Once every fresh entity has a UUID, “has ID” tells us nothing about whether a row has been observed. Decide whether untracked saves share one upsert contract, how detached input obtains authority to replace existing data, and what a generated-key collision should do. A client-supplied ID carries no permission by itself.

The intended Rust shape is a first `save(self)` returning `Tracked<Self>`, followed by `save(&mut self)` on that tracked value. Ask how callers recover their edits after a failed first save and how an uncertain commit can be retried without duplicating work. Include stale clones, rollback, soft deletion, key edits and simultaneous writers in that review.

Every governed write still shares one enforcement path. A useful counterexample from the support desk is an off-shift agent with spare capacity. A command-only check can be bypassed by a direct field edit. If every new assignment must target an on-shift agent, enforce that transition across all paths. An existing ticket may remain assigned after the agent clocks out. Capacity, in contrast, is a condition on the resulting state.

## 4. The Rust design question we have not settled

The preferred source expression remains an ordinary literal.

```rust
let todo = Todo { title: "Ship something useful".into(), done: false };
```

Once the expanded struct contains a real `id` field, that expression fails with `E0063`. An item attribute on the declaration cannot rewrite arbitrary literal expressions in other modules. The goal is to spend as little application syntax as possible while preserving identity, required-field checking, diagnostics and ordinary Rust use.

| Candidate | What to investigate |
|---|---|
| `Todo! { title: …, done: false }` | One extra character and named fields. Check imports, hygiene, explicit IDs, diagnostics and editor support across crates. |
| `Todo { title: …, ..Default::default() }` | Familiar syntax when all omitted fields have meaningful defaults. Check whether it masks newly required fields. |
| `Todo::new(…)` or a domain constructor | Natural for meaningful creation verbs. Check positional ambiguity, evolution and optional fields. |

Keep any better alternative open. The generated ID must survive moves, clones and saves. A fresh construction must receive a fresh identity. Command retries must respect the managed ID sequence.

Two other possible simplifications deserve independent review. A generated trait in scope can provide `ticket.needs_attention()` while an inherent associated function provides `Ticket::needs_attention()` for queries and exposures. Generated dispatch on argument tuples can support both `assign(&mut ticket, &agent)?` and `assign(ticket_id, agent_id).await?`, with preview and submission on the managed call.

## 5. Evidence and limits

- **.NET Koan at `c7dd101a8`.** In `koan-framework/src/Koan.Data.Core/`, see `Model/Entity.cs:38–59` for the inherited key and lazy string UUIDv7, `Model/EntityDescriptor.cs:404–406` for `[Identifier]` before `Id`, `Pipeline/IdentityWriteStamp.cs` for write-time completion and `EntityModelExtensions.cs:599–603` for `Save` delegating to `Upsert`. KoR's `#[key]` is the proposed Rust convention. The .NET base property carries `[Key]`, while descriptor selection uses `[Identifier]`.
- **LinqR 0.4.0 at `50987378`.** `core/linqr-macros/src/derive/struct_derive.rs:444–474` chooses explicit keys before a conventional `id` and emits `HasKey`. A real generated identity field preserves that route. Nominal typing for natural keys and composite relationships still needs a design.
- **Rust 1.89.0 and 1.100.1.** Isolated probes type-checked a helper macro supplying a field, two save receiver shapes, rule method resolution and command dispatch. The ordinary literal missing the generated field failed. These probes did not implement a complete KoR macro, generate real UUIDs in the construction example or exercise a persistence engine end to end.
- **[Revision 5](kor-revision-5-record.md).** Review ADRs 004, 005, 007, 011 and 012, the [KoR README](../../../README.md) and [M0.1–M0.5](../../plans/delivery.md) against this discussion. Distinguish proposed changes from settled decisions.

For a first acceptance test, build two related values before opening storage, save them, reload them, race two edits, and prove the stale write fails. Then add a contributor and run the same application code again. Record what a developer or coding agent actually had to read, change and debug.
