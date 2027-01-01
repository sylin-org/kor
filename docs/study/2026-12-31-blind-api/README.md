# Where a new author has to stop and think

31 December 2026 · Prelude · [First readings and repeatable prompt](readings.md) · [Calls and reader suggestions](mismatches.md) · [Public API inventory](surface.md) · [Earlier first-use study](../2026-12-31-intent/README.md)

**Most reviewers could read a single operation. The trouble began when they tried to predict the next one.** Save the picture again. Add a second store. Wait ten seconds. Change the name of a row already on screen. Add a third record to a transaction. Each changes something an author cares about. Several require knowing how KoR was assembled to predict the result.

This review records the 31 December 2026 working tree based on `2cbbd8b`, including unfinished M0.4c work. The [inventory notes](surface.md#what-changed-after-the-review) distinguish the scope and writer APIs reviewed here from their successors. Fifteen fresh agent sessions supplied first impressions. Three started with the purpose alone. The [inventory](surface.md) covers all 15 framework crates with all features on the local target. Readers worked from selected calls and signatures. These are qualitative observations from models, with no estimate of how often a human will make the same mistakes.

[Subsequent design decisions](../../architecture/scope-and-destinations.md) cover the [placement, partition and scope examples](mismatches.md#application-and-host). [Setting origins belong in the log](../../architecture/open-decisions.md#where-did-this-setting-come-from). The original readings below remain evidence of the API that readers saw. The [second blind review](second-pass.md) tests transactions, scope cleanup, moving records and the proposed stack. See the [snippets and prompts](second-pass-snippets.md) for the follow-up.

## What to take from a wrong answer

| Signal | Example | Design judgment |
| --- | --- | --- |
| I was sure this would happen. | A second SQLite location should leave the old default in place. | Keep the ambiguity check. Expose the change in effective defaults where the owner adds the location. |
| I understood it once shown, but I could not write the next case. | I can create two records. How do I create one and edit another together? | Revisit the public operation. A better example alone cannot express the missing combination. |
| I had to understand the host before I could do my job. | Why am I extracting and cloning the database registry, then reentering the same app? | Put the example inside the scope the host already supplies. Check what machinery is still left for the owner. |
| My preferred spelling is different. | I tried `find` for a required record. | Keep `require`. The missing-record behavior became clearer when the author saw it. |

## The most revealing pair

```rust
let first = cover.save().await?;
let second = cover.save().await?;
```

```rust
let mut work = Artwork::require(id).await?;
work.save().await?;
work.save().await?;
```

Two readers hesitated over whether the first pair produced one work or two. One expected a stable identity. A [Picture](../../../pillars/kor-media/src/library.rs#L68-L99) can be saved as an independent artwork. The second example [loads an Artwork](../../../pillars/kor-data/README.md#read-and-edit-a-record) and saves by its existing key. The design gives changed image bytes a new identity. A change to the catalog entry is a separate decision.

The useful question for the next design is **what gets an identity and whose identity survives the call?** Keep the simplicity of `poster.artwork.save()` in view. A reviewer proposed `create()` for new entities. That would make the reader classify a new Todo before saving it, even though KoR already knows what it is. The harder case is where the object saved and the object created are different things.

## Where an ordinary guess changes the outcome

These findings deserve the next design conversations. A confident mistake about a persistent effect deserves attention even when only one reviewer made it.

| What the author wants | What the reader expected or could not predict | What the reviewers observed then | Test for a lower barrier |
| --- | --- | --- | --- |
| Page me after ten seconds of trouble. | C expected an elapsed interval. I looked for the clock driver. | [`WatchClock::new()`](../../../core/kor/src/watch/time.rs#L10-L40) stands still until advanced. A [missing clock](../../../core/kor/tests/timed.rs#L64) is a separate failure. | Can the host author tell whether time will pass? Keep explicit replay. Avoid forcing each rule to drive a timer. |
| Put a work in the intended gallery. | G predicted exhibition, archive, exhibition. H predicted archive, archive, exhibition for the same three saves. L wondered about failover. | [A scoped choice wins over a preference](../../../pillars/kor-data/src/blob/destination.rs#L33-L54). [`save_to`](../../../pillars/kor-media/src/library.rs#L75-L92) picks the destination for one save. A [preferred database](../../../pillars/kor-data/src/route.rs#L212-L228) also yields to an explicit choice. A failed selected write does not go elsewhere. | Can an author distinguish a default, an override and a requirement? Ask where the write goes and whether a failure can change that answer. |
| Keep a pending list up to date. | L wanted existing rows and edits. C expected future entries and asked what happens on a rename. | [`when…otherwise`](../../../core/kor/src/watch/source.rs#L308-L354) takes a silent baseline. A matching key changing filename stays a member. Exit uses its last matching value. [Data watches](../../../pillars/kor-data/src/watch.rs#L9-L20) require permission for the full record even when the listener projects one field. | Ask separately for a screen and for a notification. Include an existing row, a rename, two equal titles and an exit. A scope can own either job. |
| Keep serving the same default when adding a database. | K assumed the existing SQLite store stayed the default. | The [sole eligible location](../../../pillars/kor-data/src/databases.rs#L247-L279) is an inference. Two eligible locations from the winning provider require a choice. A [retired default](../../../pillars/kor-data/src/databases.rs#L344-L365) stays unavailable until replaced. | Can the owner see which existing unqualified calls will become ambiguous before changing the list? Keep refusal and respect explicit defaults. |
| Count assignments against the right capacity. | D and F both read `shared_parent()` as a possible way to say many children can share a parent. | [Sharing](../../../pillars/kor-data/src/limit.rs#L102-L110) makes the parent unscoped relative to scoped children. [The capacity example](../../../poc/0/partitions/tests/shared_capacity.rs) counts across branches. | Ask whether East and West can each take the last slot. The declaration should name the parent’s scope. [Compare the proposed names](mismatches.md#what-exactly-is-shared). |
| Move a catalog without losing writes. | F could not tell whether transfer copied, removed or redirected the source. | [Handoff](../../../families/kor-data-relational/src/handoff/mod.rs#L172-L220) retires managed writes at the source **before** copying. The source stays readable. Resume an interrupted handoff with the same pair. Deployment routing is separate. | An operator should be able to say which side can write after interruption. A longer verb is justified if it reveals permanent retirement. |

## Where authors have to reconstruct KoR

### One change, several records

J wrote an ordinary transaction twice before seeing any code. D and J both read the [two calls available then](surface.md#grouped-writes) as atomic.

```rust
let (mut ticket, mut agent) = create_together(ticket, agent).await?;

// Later, after editing both records
save_together([&mut agent, &mut ticket]).await?;
```

The problem appears when an author asks **how do I assign a new ticket to an existing agent and change that agent at the same time?** One helper took exactly two owned values. The other took an array of mutable references to existing observations. Several readers questioned whether the heterogeneous array even type-checks. [Its element type was `&mut dyn Edit`](surface.md#grouped-writes). Neither call expressed the mixed operation. The native transaction interface in that study addressed the provider author.

J’s first guess suggested that one way to ask for a single commit would be easier to discover. Could a child come first? Did related checks see the proposed final state? Did the caller still own the rejected value? Those questions helped distinguish the request from the two helpers.

**After the review.** Authors now use [ordinary saves in one transaction](../../../pillars/kor-data/README.md#save-edits-together). [New records](../../../poc/0/partitions/tests/drafts.rs) can arrive child first. The [relational family](../../../families/kor-data-relational/src/transaction.rs) checks the final state before commit. A refused write leaves the caller’s draft available. The [edit tests](../../../poc/0/partitions/tests/together.rs) also check retry after rollback and a refusal handled inside the transaction.

### Ordinary work inherits the environment

We overstated the barrier for ordinary work. Inside the environment established by the host, the application can already say `todo.save().await?`. Our first example crossed the host boundary for a single save. The [side-by-side review](mismatches.md#what-does-the-environment-supply) separates that choice from the friction in the owner operation below.

```rust
let db = app.run(|db: &Databases| db.clone())?;
let home = db.at(Store::named("sqlite"));
app.scope(home.make_available::<Todo>()).await??;
```

E asked why the registry leaves the app just to go back in. K wondered whether the clone was still live. Several readers stopped at the nested error boundary or the switch between `run` and `scope`. These examples repeatedly teach how to carry a future through the host. The [existing launch body](../../../core/kor/src/compose/lifecycle.rs#L62-L79) already gives its work one enclosing scope. Start there when the host owns the lifetime. Keep [embedding](../../../core/kor/src/scope.rs#L422-L432) viable when the caller owns it.

The reviewed host made the owner specify whether creating storage was allowed. The [first-use target](../../architecture/open-decisions.md#choose-a-provider-and-a-resource) supplies a default for an ordinary local application. [`make_available`](../../../pillars/kor-data/src/databases/catalog.rs#L108-L131) respects that grant. It does not promise to create a server, reconnect elsewhere or replace a lost prepared store. The [owner cases](../../../poc/0/databases/tests/choice.rs) distinguish these outcomes. An application author should not have to compare every family-level `ensure`, `verify` and `adopt` to understand them.

### An extension should state only what it adds

- **A direct contributor.** M expected `module()` to suffice. [Discovery](../../../core/kor/README.md#choose-what-participates) also depends on the local Cargo key. A dependency rename can change participation. A package descriptor supplies metadata. It cannot opt a library in. Show what loaded and why before teaching expansion details.
- **A capability with alternatives.** B and I both understood west and east. Both stopped at `defer` followed by `select…bind…run`. [Fixed selection, deferral and a choice for one call](../../../core/kor/src/compose/plan.rs#L83-L110) have different effects. The developer needs to distinguish “always west” from “let this caller choose”. Preparing an invocation for reuse is an independent decision.
- **A contributor that writes.** E read `writes::<Order>(restock)` as registering a callable operation. H and M saw a requirement but wondered who called the function. [The declaration](surface.md#writer-declarations) checked for a writable binding and used the function to identify the requirement. The caller still invoked it directly. The [current Studio test](../../../poc/0/studio/tests/hosts/choice.rs) recovers the picture and the diagnostic from the actual save.
- **A provider.** F and N found the right starting points in `Session` and the document `Provider`. Both hesitated at positional values and transaction responsibility. The [checked proposal](../../../pillars/kor-data/src/provider.rs#L230-L254) turns into a tuple. The reviewed [staging contract](surface.md#grouped-writes) made one participant coordinate the others. Today [Data](../../../pillars/kor-data/src/transaction.rs) owns the outcome and [Relational](../../../families/kor-data-relational/src/transaction.rs) keeps the session. A driver author should be able to identify the inputs, destination and transaction owner without reading a sibling driver.

## What survives the test

Reviewers could usually predict how to load a required record, edit a field, save, archive and restore. The [retention case](../../../pillars/kor-data/README.md#delete-the-record-i-read) qualifies that success. An ordinary delete removes the live record. Recoverability depends on the installed contributor. The separation of [domain methods](../../../poc/0/domain/src/support.rs) from storage worked. [Thumbnailing](../../../pillars/kor-media/src/lib.rs), [typed AI answers](../../../pillars/kor-ai/src/lib.rs), [ordinary event subscriptions](../../../core/kor/tests/events.rs) and [composing a campaign](../../../poc/0/marketing/src/lib.rs) each gave the next author useful work without importing the underlying machinery.

Keep those strengths. Scope ownership, an explicit permission boundary, a transaction refusal and a separate deployment decision can all reduce cognitive load. They let a developer predict what will **never** happen. The standard for another public concept is whether it helps the next author make or understand a decision they actually own.

A [fresh reading of the implemented calls](second-pass.md#reading-the-implemented-calls) tested a handled audit failure, a deliberate rollback and the difference between a temporary destination and a move.

## The next blind check

Pick a small change to a familiar example. Ask for the first line the author would type, then show the actual call. Record their prediction before explaining it. If they hesitate, ask for the smallest missing fact. If they confidently predict the wrong outcome, change the example, the API or the responsibility boundary and try it on a fresh reader. A second reading tests understanding after explanation. Only a new first reading tests discoverability.
