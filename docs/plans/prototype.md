# KoR prototype epic · What must contributors share?

[Study index](../study/2026-12-29-preliminary/README.md) · [Saving artwork and placing values](../study/value-placement.md) · [Contributor sovereignty](../study/contributor-sovereignty.md) · [Delivery plan](delivery.md)

```rust
let poster = campaign.poster().generate().await?;
let poster = poster.save().await?;
```

The application author wants a poster they can find again. Whoever builds Poster needs a way to transform and save an image from another crate. A Marketing author should be able to use Poster without learning how it produces an image.

How much do those authors need to agree on? This proposed experiment starts with ordinary Rust and asks what KoR needs to add. None of the examples has been implemented or verified.

## Why start with a document?

If the first example uses images, it's easy to put a storage decision in Media by accident. A document with a title and a binary field lets us test that decision before anyone writes a line of image processing code.

- Start with two independent examples. An entity can persist without Media. An image can change without Data. Compare each with a direct Rust implementation.
- Bring Data and Storage together early using a document. A change of physical layout should be invisible to its author. A change of ownership should be visible in the model.
- Introduce scoped execution when a second library creates a real choice. Introduce pipelines when a second consumer needs the same decoded image. Let those experiments tell us which conventions deserve reuse.
- Reserve Poster for an independent contributor who has to live with the public APIs. Keep one later consumer outside the initial design.

The [delivery milestones](delivery.md#m0-acceptance-cases) keep their existing acceptance cases. These experiments borrow questions from cutover, AI, storage and author effort early. They do not certify any provider, replace the ticket contention proof or make a media stack a prerequisite for M0.

## Working discipline

Apply the [six laws](../../VISION.md#six-founding-laws), the [Revision 8 ledger](../architecture/decisions.md#6-revision-8-decision-ledger) and the [repository rules](../../AGENTS.md). Give an external author the same public operations as a Sylin author. Keep each business decision with the author who can explain it.

For each experiment, save the smallest working example, the dependency graph, the test that exposes a missing capability and the simpler alternative tried first. Disable the relevant check or deliberately break the handoff and show that the test fails. Record an unresolved question when the evidence runs out. A working example that needs no new KoR abstraction is a successful result.

## P0 · Establish the cost of doing it directly

Write a short Rust program that saves a titled document and one that makes an image smaller. Pass collaborators directly. Record what each caller and contributor has to know, which facts are repeated and which decisions can be changed independently. Give both programs the same observable requirements as their later KoR equivalents.

Keep these baselines through P8. Count the files, imports, concepts and business decisions a new human or coding agent must recover to make the same change. A shorter application call that forces every contributor to learn a second programming model is a poor trade.

## P1 · Separate the two small beginnings

Run both branches after P0. They should build independently.

| Data alone | Media alone |
| --- | --- |
| Create a Todo, query it with LinqR, edit the tracked result and save. Reject a stale edit. Keep the proposed value on a create conflict. | Resize caller-supplied pixels, inspect the dimensions and hand the result to a second ordinary Rust function. Keep the original available. |
| Use the conventional key with `kor::new!` and repeat with a business key. Require no Storage, Media, AI or web host. | Require no catalog, persistent identity, provider registration, database, AI or running KoR host. |

Inspect the actual Cargo dependencies. Preserve the pure domain build with defaults off on `wasm32-unknown-unknown` and `unsafe_code = "forbid"` in KoR crates. Keep driver dependencies behind their adapters and consumer vocabulary out of LinqR. Explain every shared dependency that remains.

## P2 · Persist one field two ways

Use the Data branch of P1. Keep the domain source identical for both hosts.

```rust
#[entity]
pub struct Document {
    pub title: String,
    pub content: Blob,
}

let document = document.save().await?;
```

First persist the bytes in SQLite. Then bind the content field to a separate local object store while keeping the record in SQLite. A file store gives the experiment a real second failure boundary without requiring a cloud provider. A later S3 adapter must prove its own behavior.

Restart each host. Find the document by title without opening the content, reopen the exact bytes, edit the title and show that the bytes survive. A projected title must never become an editable document. Replace the content and prove that a stale tracked save fails even when the title did not change.

Record the mapping and every dependency required by each host. Reject a design that exposes a bucket key on `Document`, makes inline users install Storage, or requires Media to understand a binary field. If a database backs Storage, trace the write down to a native operation and rule out recursion through the same managed save.

## P3 · Interrupt a save across two stores

Interrupt P2 at the boundaries where different owners can disagree. Test the [proposed publication sequence](../study/value-placement.md#what-happens-when-a-save-fails) against a real restart.

| Interruption or competing action | Observation required |
| --- | --- |
| Inline write rolls back | The previous metadata and bytes remain together. |
| External content is prepared, then the record fails validation or loses a race | Readers still see the old complete version. The unused preparation can be reclaimed safely. |
| The record commits and the caller loses the reply | Recovery protects the published bytes. An ordinary save cannot infer success from a duplicate key. |
| Two records share content and one is deleted | The surviving record can still open it. A retained or pending reference prevents premature cleanup. |
| A copy is interrupted before or after a layout switch | Restart finds a complete version. A newer edit defeats a stale switch. Cleanup can resume. |

Measure object reads, copies, time under the database write lock and remaining orphans. Distinguish a logical content replacement from relocation of identical bytes. Relocation alone must not manufacture a domain transition or repeat an AI side effect. Record how active readers and tracked observations survive or conflict safely.

Reject an indivisible cross-store promise the selected adapters cannot keep. Keep the native inline path free of external staging and cleanup.

## P4 · Save an image as a field, an asset or a reference

Combine the Media branch with P2 and P3. Run each case with inline and external content.

1. A small test entity owns an `Image`. Saving the entity preserves the image's dimensions and bytes. The image needs no independent catalog entry.
2. An author saves the image itself. The library returns enough identity to find it by name or dimensions and reopen it after restart.
3. An exhibition selects an existing `Id<Artwork>`. Replacing the selection leaves the original work intact.

Give two works identical bytes and different titles. Change one title. Check the other, then query their dimensions without fetching either payload. Inspect what LinqR can query and what a particular answer may include. Repeat with two binary fields on one entity and move only one to external storage.

Decide whether the second case can reuse a managed asset or needs a smaller public reference. Compare both against actual reads and edits. Reject an additional universal identity if the existing ones suffice.

## P5 · Give authors control over destination

```rust
let first = cover.save().await?;
let second = sketch.save().to(&library).await?;
let third = library.scope(async { proof.save().await }).await?;
```

Compare a pending operation with the direct `.save_to(&library)` alternative. Try a scope with two related saves and one explicit exception. Record which form is easiest to discover, explain and compose. Retain one explicit spelling. If a scoped form buys nothing over passing a library to the composition, leave it out.

Test explicit, nested, application and conventional choices in [selection order](../study/value-placement.md#one-verb-a-choice-of-destination). Cancel one scope while another task saves elsewhere. Verify restoration, isolation, retry behavior and a useful error for a missing binding. Neither a database connection nor a model choice should follow an unrelated artwork preference.

Change the default and restart. New work follows the new choice. Earlier work still opens through its recorded binding. An attempted route change on a tracked edit must fail. A destination cannot turn a create into an upsert, grant permission or silently group saves into a transaction.

## P6 · Let another author use the intermediate result

Run one Media recipe on a supplied image, an AI-generated image and a reopened image. Run the first two with Storage absent. Branch a single decode into a thumbnail and a smaller analysis image. Count opens, decodes, copies and peak memory. Let the caller keep the thumbnail, replace the analysis step or stop before saving.

Follow the [SnapVault path](../study/contributor-sovereignty.md#an-image-can-travel-through-the-same-contributor-twice). Ask AI for a typed description, select searchable facts, embed the text and retrieve the original by ID. Record when indexing can lag or fail independently. A deterministic model fixture can prove the handoffs. Retrieval quality and direct image embeddings require separate evidence.

Start with functions and typed results. Add a reusable operation only where two consumers repeat knowledge or a resource limit fails. A requirement to share a decode belongs first with Media. It gives no reason by itself to put a workflow engine in core.

## P7 · Give the public surface to outsiders

Freeze the upstream packages. Use separate downstream crates with ordinary published interfaces and no private registration route.

- Poster combines generation, transformation and persistence. Accept supplied artwork too. Save just `poster.artwork`, then render the whole poster again. Check for a partial move, an unnecessary clone or an unintended write to the poster.
- Marketing consumes Poster and supplies a campaign default. Swap the image producer or the library without editing Marketing. Let the application replace the campaign choice for one operation.
- Apply the [third contributor test](../study/composability.md#the-third-contributor-test). A later author might extract text from a saved document or image. Give them only the public contracts. Have them package the result for another author, then remove their crate.

Then reverse the test. Have an outsider supply a new field type, such as a sound recording with duration and encoded bytes. It should be possible to query duration and use either placement from P2 without teaching Data, Storage or `#[entity]` about audio. See whether a value composed of a duration and a `Blob` already suffices before adding a field extension point.

Record every upstream edit, duplicated fact and pair-specific conversion. A legitimate new requirement may deserve a small public operation from its owner. Repeat the exercise after that change. Reject a privileged hook, a core switch naming the new contributor or a macro that must know every consumer.

## P8 · Remove the examples and account for the machinery

Delete Poster, Marketing and the late extension from the test assembly. Repeat P1 and P2. Remove each proposed shared mechanism in turn and name the independently reproducible failure that returns.

| Candidate responsibility | First place to try it | Question before sharing it |
| --- | --- | --- |
| Name an operation and expose a reusable result | Receiver's contributor, ordinary Rust functions and types | What useful composition fails without an extra trait? |
| Choose compatible implementations | Application composition and typed bindings | What actual choice requires runtime lookup? |
| Propagate an applicable default | Existing execution scope | Which unrelated owners need identical behavior? |
| Describe fields and answer queries | Domain declaration, contributor facts and LinqR | Which fact would otherwise have to be declared twice? |
| Commit an aggregate and its owned state | Data and the selected adapter | Which decision requires the authoritative observation? |
| Store, reopen and retire content | Storage plus the owner of committed references | Who can prove a particular version is no longer needed? |

A universal `Saveable`, an artifact envelope, a global type registry and a general pipeline scheduler each start outside the design. Retain a mechanism only when a smaller composition fails. Place it with the narrowest owner that can solve the problem for all demonstrated consumers.

The closing review should return a dependency diagram, a short list of surviving public operations and their owners, failed alternatives, runnable counterexamples, the author-effort comparison with P0 and any proposed amendments to the delivery plan. Separate what worked, what failed and what still needs evidence. The decisive result is whether the next contributor can build something we never designed for without asking us to change KoR.
