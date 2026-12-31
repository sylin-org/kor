# Could I have guessed that call?

[Law eight](../../../VISION.md#make-intent-executable-in-practice) · [Capability graph](../../architecture/capability-graph.md#what-a-caller-can-predict) · [Foundation](../../plans/foundation.md#revisit-the-foundation-from-the-call-site) · [PoC 0](../../plans/prototype.md#p71-write-the-first-attempt) · [Delivery](../../plans/delivery.md#what-each-author-should-be-able-to-say)

**31 December 2026.** Source review of Prelude through the local P7 work. The F12.3 and P6c checkpoints are `ec349d5` and `2088975`. The local P6d and P7 examples are still under review. P8 remains open. The guesses here are design exercises. We have yet to measure what newcomers actually type.

> I want to try a different headline. Keep the original artwork.

```rust
let work = poster.artwork.save().await?;
poster.title = "North & South".into();
let proof = poster.render().await?;
```

With a mutable poster in an app that can save artwork, the subject tells the story. [Media](../../../pillars/kor-media/src/library.rs#L69-L100) borrows the picture, gives the independent work an identity and returns it. [The caller](../../../poc/0/poster/tests/ownership.rs) can still render the poster. Saving that composition is a separate choice.

Now read `campaign.publish(picture).await?`. Would you expect to find the poster in a catalog tomorrow? Would you expect the page to have gone out to readers? [Marketing](../../../poc/0/marketing/src/lib.rs#L38-L56) renders a page, saves **only the original picture** and returns all three results. Even a caller who guessed the exact spelling can be wrong about the effect. This is the first question to settle with an outside author.

## Try it without the answer

1. Give a human and a fresh coding agent the same short request, relevant domain types and starting project. Leave out the target snippet. Keep their first Rust attempts, including the manifest changes they expect.
2. Ask a different reader to predict the result of the real call. What opens? What gets written? What remains usable? Who can see it? What can be recovered on refusal? Compare with a public caller and observable effects, including a restart where persistence matters.
3. Change one decision. Supply an existing picture instead of generating one, choose another library for one call or run inside an existing host. Count changes outside the deciding author's code. Check imports, features, setup, diagnostics and error recovery along with the pleasant line in the middle.
4. Keep a word when it distinguishes two real intentions, carries Rust semantics or prevents a plausible wrong inference. Try a familiar name, an ordinary function, a better example or a diagnostic before adding a new abstraction. Remove the example and repeat with another author.

A newcomer who types the wrong name and immediately understands a helpful compiler message has a smaller problem than someone whose first attempt compiles and silently does the wrong thing. Record those outcomes separately. The [later benchmark](../../plans/delivery.md#milestone-6--measure-the-cost-of-change-and-assess-10-readiness) can measure the cost of finding and repairing each mismatch.

## What the foundation already lets us say

| Request | Where it works today | Where to push next |
| --- | --- | --- |
| F0–F1 · Use Accounting in two apps. | One [module definition](../../../core/kor/README.md#reuse-a-definition) can live under different roots. An author names an installation when a distinction matters. | Start the story with the function and its caller. An author using the second installation should learn about its local choice before encountering plans or paths. |
| F2–F3 · Let this function supply the address. | A [parameter](../../../core/kor/README.md#bind-a-consumer) names the need. `.with(provide(address))` offers its result. `.with(RETRY.offer())` exposes a setting. | `.with(address)` can register a function **as a value**. `.with(RETRY)` can register the setting itself. Both are legitimate. Can we explain the missing result at the unresolved input while preserving deliberate function values? |
| F4 and F6.1 · Who uses this ledger? Can I remove Storage? | [`app.of::<Ledger>().consumers()` and `app.if_removed("storage")?`](../../../core/kor/README.md#ask-about-a-change) start with the author's question. | Keep a candidate distinct from the selected provider. Repeat under two installations with different settings. An answer about removing one branch must leave its sibling alone. |
| F5–F7 · Run this calculation with a borrowed document. | [`app.run(words)?`](../../../core/kor/README.md#own-work-for-a-call-or-at-startup) lets the caller reuse a function. Scope and leases already own cleanup. | Change the function to borrow across an await. The [binding](../../../core/kor/src/compose/signature.rs#L108-L116) requires one output type across short borrows. A returned future also needs [scope while polled](../../../core/kor/README.md#run-work-in-context). Try an ordinary scoped async block first. Verify cancellation and release before promising a shorter call. |
| F7.1 · Run the modules I chose. | [`kor::main!();`](../../../core/kor/README.md#start-an-application) runs participating modules. An embedder can retain its executor. | Show exactly what changes in Cargo and in `main.rs`. A direct dependency that publishes no module, like Poster, is still usable as a library. Never infer a store, network call or grant from its name. |
| F8–F9 · Tell me when a route goes missing and clear the report when it leaves that list. | [`missing.when(report_outage).otherwise(clear_report)`](../../../core/kor/README.md#who-owns-the-reaction) gives both branches to one owner. | Leaving the set can mean readiness became unknown. Confirmed recovery needs positive evidence. Test an outage present at startup, silence during baseline, explicit time, cancellation and a failed registration before relying on the next statement. |
| F10–F11.1 · Explain a choice and offer several operations from one owner. | [`app.explain()`](../../../core/kor/README.md#explain-what-is-running) is passive. [`from Journal::new;`](../../../core/kor/tests/regions/regions/src/journal.rs) shares inputs. F11 proved the caller can remove the launcher. | Keep this true with a renamed dependency, an embedded app and reporting disabled. Ask for the selected input without making the reader reconstruct the role graph. |
| F12.0–F12.3 · Extend a command menu in another crate. | [The host](../../../core/kor/tests/extensions/tests/combined.rs) accepts `commands::table()`. Its author can assemble zero or more contributions and preserve origins. | The example lists two route names to find explicit choices. That list is reasonable for two host-owned warnings. To ask which destination won in general, try a third independent provider without extending a list. Keep the distinction between inferred, explicit and deferred choices. |

## What changes as contributors compose

| Request | What another author can reuse today | What still takes explanation |
| --- | --- | --- |
| P0 and P1 · Make a smaller image. | Compare the [direct program](../../../poc/0/direct/thumbnail/src/main.rs) with [`thumbnail(&image, 320)?`](../../../pillars/kor-media/src/lib.rs). Borrowing a value already expresses reuse. | The Poster designer needs layout, compositing and lettering. Keep those choices with Poster. An extra pipeline vocabulary needs an independent reason. |
| P1 · Use my pending rule here. | The [domain](../../../poc/0/domain/src/lib.rs) supplies a conventional ID or a business key. The [caller](../../../poc/0/records/src/lib.rs#L82-L95) reuses a LinqR rule in memory and in managed questions. | Compare `pending.test()`, `pending.first()` and `Todo::records().ask(&pending.first())`. Preserve the choice of terminal and observation. Find out whether switching sources makes the author restate a predicate or learn an avoidable conversion. |
| P1a–P1b · Apply the staffing rule to either store. | [Staffing](../../../poc/0/staffing/src/lib.rs) names the counted tickets, owner and capacity. [The host](../../../poc/0/relational/tests/capacity.rs#L28-L35) gets related tables, splits them and installs each one. | Can the host use the relationship it already chose as a unit? Keep approval to create or change a schema explicit. Check a stale host, an unauthorized row competing for capacity and an ordered set of requested keys. |
| P1b–P1c · Implement my provider's differences. | [Relational](../../../families/kor-data-relational/src/lib.rs) shares mappings, checks and write semantics. [Document](../../../families/kor-data-document/src/lib.rs) supplies its own operations. [MongoDB](../../../poc/0/document/README.md) can run independently of SQL. | [Data's read boundary](../../../pillars/kor-data/src/provider.rs#L109-L143) carries several facts including `tracked: bool`. Can an outsider tell a projection from a complete observation and apply visibility before the window? Try the existing types first. Keep migration, handoff and deletion explicit. |
| P2 · Keep the same document and put these bytes elsewhere. | [Placement](../../../poc/0/placement/README.md) changes at the binding. The [Storage author](../../../pillars/kor-storage/src/lib.rs) can inherit streaming copy or supply a native one. | `Library::open` yields a reader. `Library::read` and [`Blob::open`](../../../pillars/kor-data/src/blob.rs#L79-L95) materialize bytes. Ask a caller to predict allocation before opening a large object. Check that editing a title never needs the payload. |
| P3 · Move a field and retire unused content. | [Relocation](../../../families/kor-data-relational/src/content/relocate.rs) and [reclamation](../../../families/kor-data-relational/src/content/maintenance.rs) belong to administrators. The original domain author changes nothing. | Trace an actual nonempty policy through installation, `ensure_with`, `relocate_with` and `reclaim_with`. Can the operation use the already approved contract? Keep authority to upgrade it, conflict detection and explicit cleanup separate from that reuse. |
| P4–P5 · Save this picture here by default. | [A picture](../../../pillars/kor-media/src/library.rs) can be an owned value, an independent artwork or the source of an explicit copy. The [caller](../../../poc/0/marketing/tests/publish.rs) can override one publication. | Marketing has to inspect `Gallery::scoped()` to keep a campaign preference weaker than the caller's choice. A fallback and a forced destination have different meanings. Test both in two independent contributors. |
| P6a–P6b · Reuse a decode, finish the current preview and watch only filenames. | The [recipe](../../../poc/0/assets/src/lib.rs) borrows pixels. [Preview work](../../../poc/0/previews/README.md) survives a restart without a listener. A [live queue](../../../poc/0/live/README.md) can come and go. | A [watch](../../../pillars/kor-data/src/watch.rs) still needs a permitted whole record. A local `select` cannot narrow the read grant. Test a genuinely restricted projection before advertising that promise. Polling can miss intermediate states. Every transition needs a different source. |
| P6c–P6d · Find the original I may see. | [Colors](../../../poc/0/colors/README.md) and [captions](../../../poc/0/captions/README.md) use independent features, permitted IDs and the same ranking boundary. AI's `describe` and `embed` name separate operations. | Both callers select candidates and reopen permitted hits. Preserve ranking and gaps on revocation if they share code. The [caption path](../../../poc/0/captions/src/main.rs) also decodes again to validate a picture. Reuse work only when validation survives. A typed answer can still pick the wrong color. |
| P7 · Add an entirely new kind of field. | [Sound](../../../poc/0/sound/README.md) combines duration with a blob, queries the duration and decodes actual PCM samples. Existing Data and Storage suffice. | This is the control. Introducing an image registry, a field plug-in interface or a universal save trait would give the next contributor another concept without enabling this operation. |

## Follow one application all the way down

These are excerpts from the [exhibit](../../../poc/0/exhibit/src/main.rs#L19-L46). The application has already chosen a model.

```rust
let icon = draw(&artist, "a vivid red circle").await?;
let picture = Picture::encode("Signal", &icon)?;
let campaign = Campaign::new("Shape & Color");

let home = p1_relational::scratch()?;
let db = p1_relational::sqlite(home.path());
let works = db.table::<Artwork>()?;
works.ensure().await?;
let app = App::builder().store(works).build()?;
let release = app.scope(campaign.publish(picture)).await??;
drop(app);
```

The first three lines are the application's choices. The scratch directory is test setup. Choosing SQLite and authorizing a schema change are real host decisions. Knowing that Marketing requires Media's `Artwork` table, finding its import and rebuilding that connection manually are costs worth challenging. The two question marks distinguish failure to run in scope from failure of the operation. A shorter path must preserve that distinction for recovery.

| Author | Decision they own | Machinery to challenge |
| --- | --- | --- |
| [Illustrator](../../../poc/0/illustrator/src/lib.rs) | Ask the selected model for instructions and draw them in a bounded palette. | Do callers already holding pixels have to encode and reopen a PNG just to pass it on? |
| [Poster](../../../poc/0/poster/src/lib.rs) | Own a title and a picture, choose the lettering, lay out the page. | The [manifest](../../../poc/0/poster/Cargo.toml) needs `linqr` for generated code. Compare that indirect requirement with `image`, which the renderer uses directly. Keep fresh identity distinct from supplied identity. |
| [Marketing](../../../poc/0/marketing/src/lib.rs) | Render before saving. Return the poster, page and independent work. | Preserve a proposed poster after rendering fails and the exact artwork and ID after a refused save. Test whether the same recovery needs manual boxing and error forwarding in a second contributor. |
| [Press](../../../poc/0/press/src/lib.rs) | Reuse the page and headline, accept an editor's description, emit an escaped figure with a source ID. | The host is already gone. No extra model, read, save or render should be needed. Publication to an external audience remains a separate application choice. |

### Where a guess is still a proposal

| Request | First attempt to test | Current public path |
| --- | --- | --- |
| Keep just the picture in the corporate library. | `poster.artwork.save_to(&corporate).await?` | Already available. A deliberate destination overrides surrounding preferences. The poster remains usable. |
| Make a smaller proof. | `poster.render().await?.thumbnail(640)?` | `thumbnail(&poster.render().await?, 640)?` uses the existing free function. Try it before adding a second spelling. |
| Generate a poster from a headline. | `Poster::generate("Night Market").await?` or `campaign.poster().generate().await?` | The host supplies an [existing PNG](../../../poc/0/marketing/tests/publish.rs#L138-L155) or calls `draw` and `Picture::encode`. Decide whether the request is for artwork, an editable composition or a finished page. |
| Ask for a vintage illustration from our studio. | `AI::illustrate(&headline).style("Vintage").using(studio).await?` | This is a sketch. The current illustrator asks a selected model for structured instructions and draws a small set of shapes. Style and route are independent choices. |
| Start my app with the contributors I chose. | `#[kor::main]` | The conventional launcher is [`kor::main!();`](../../../core/kor/README.md#start-an-application). It cannot infer the effects of an arbitrary Rust function. |

For this documentation change, the five working excerpts in the [vision](../../../VISION.md#make-intent-executable-in-practice), [front page](../../../README.md#build-something-another-team-can-use), [prototype opening](../../plans/prototype.md) and opening of this review compiled in an outside crate on Rust 1.89.0 and stable. The check supplied imports, parameters and a fallible async function around each excerpt. It checked spelling, types and ownership. See [Poster](../../../poc/0/poster/tests/ownership.rs), [Marketing](../../../poc/0/marketing/tests/publish.rs) and [Press](../../../poc/0/press/tests/publication.rs) for behavior. The proposed calls above were excluded.

## Could one await be enough?

The next first attempt is `Campaign::require(id).generate_poster().render().save().await?`. The last verb asks to keep the finished print. [Read the proposed chain one step at a time](async-pipelines.md#stop-at-any-verb) and compare it with the application above. [Two outside experiments](pipeline-probe.md) use existing operations to test the Rust mechanics without changing the framework. [Other candidates](async-pipelines.md#where-else-does-the-pattern-fit) include document reads, audio, search and tracked edits.

## What to try first

Follow the [dependency order](../../plans/prototype.md#p71-write-the-first-attempt). Settle the observable meaning of the verbs first. Try a second consumer of the same fallback and recovery behavior. Use the existing foundation to express what selected contributors need and let the host authorize provisioning. Return to Core only with a failing independent case. Keep a direct Rust caller as the control throughout. [P8](../../plans/prototype.md#p8--remove-the-examples-and-account-for-the-machinery) asks which parts are still worth keeping.
