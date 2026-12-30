# Independent review · KoR's first save

I'd like your judgment on the next design decisions for **KoR**, pronounced “core.” Please work as an independent Rust framework designer and as someone deciding whether to build an application with it. Be candid about what you would keep, challenge, simplify or replace. I'm particularly interested in opportunities we haven't seen.

Save your Markdown review as `KoR-application-experience-review.md` beside this brief and link it from the [study index](README.md). Summarize your findings in your response. If you run compiler probes, use a disposable subdirectory of KoR's `target/` or `.tmp/` and clean it up afterward. Distinguish source evidence, experiments, proposed behavior and unverified assumptions.

## Start with the experience

This brief lives in the KoR checkout. The .NET reference (`koan-framework`) and query engine (`LinqR`) are sibling checkouts. Follow the relevant local instructions and record the revisions or working-tree state you actually inspect.

1. Read the [KoR README](../../../README.md) and [.NET Koan README](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/README.md) as a newcomer. Look at the [single-file quickstart](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/quickstart/app.cs). Before reading our conclusions, jot down what each opening promises, how quickly you could verify it and what you would still worry about six months later.
2. Read KoR's [vision](../../../VISION.md) and the [study index](README.md). Inspect [Revision 5's decision ledger](kor-revision-5-record.md#6-revision-5-decision-ledger), the [capability study](kor-capability-study.md) and the [Milestone 0 gates](../../plans/delivery.md). KoR was a specification at the time of discussion.
3. Read the companion [design note](KoR-application-experience.md). It captures the newer discussion and points to source evidence. Where it differs from Revision 5, flag the change explicitly.

## What we're trying to preserve

A developer should be able to start with safe Active Record, add capabilities progressively and keep the original business code useful. The first successful save, a restart and a later feature addition matter more to that promise than a tour of advanced tooling. Both people and coding agents should need little context to make an ordinary change.

```rust
#[entity]
pub struct Todo {
    pub title: String,
    pub done: bool,
}
```

Omitting the ID declaration should give the entity a real, typed UUIDv7 identity usable before persistence. An explicit business key supplies the identity instead. We want `.save()` to be the everyday verb, with upsert semantics for supplied keys and preservation of observed concurrency guarantees. Reserve strict `.insert()` and `.update()` for cases where existence matters. Challenge any inconsistency in these goals.

## Questions for you

1. **Would you choose KoR?** Write the first screen of the README you would want to read. Keep the public name KoR. Show one small application growing through two useful capabilities, including one example where the second inherits a guarantee from the first. What can we remove from the developer's work?
2. **How should construction feel?** Check .NET Koan's actual identity precedence and timing. Compare the desired Rust literal, generated construction macro, defaults, constructors and your own best alternative. Show the exact call you recommend. Check required fields, cross-crate use, editor diagnostics and whether `&Agent` can supply `agent.id` before save. Test the decisive claim against stable Rust and 1.89 where available.
3. **What does save guarantee?** Give a compact decision table covering a fresh generated ID, natural key, detached supplied ID, tracked edit, stale clone, soft-deleted row, changed key and strict insert/update. What information justifies each decision? Can an ordinary save lose someone else's changes, resurrect a deletion, cross a scope or duplicate a retry? Include one short failure trace and the smallest fix.
4. **Where should the machinery live?** Trace one UUID key and one string business key through LinqR's `HasKey`, `.find()`, `Id<T>`, optional relationships and wire schemas. Identify any necessary upstream changes. We own all the layers. If changing LinqR removes recurring complexity for application authors or contributors, say so.
5. **What opportunities are still hiding in the design?** Consider the distinction between an invariant, a transition guard and a command. Try assigning directly to an off-shift agent with spare capacity. Also consider how earlier permissions should follow a new capability, such as a generated summary derived from a private description. Suggest at least one simplification or new capability of your own.

## What I'd like back

Lead with your verdict and the decision you think we should make first. Include the proposed README opening, your recommended Rust examples, the save table and the most important counterexample. Close with a ranked list of changes to Revision 5 or the M0 gates, plus any questions that genuinely require a product decision. Cite source paths and lines for disputed claims. Keep observations about shipping code separate from suggestions for KoR.

If you disagree with a premise, show the smallest application where it breaks and what the developer would write instead. You don't need to defend our current choices.
