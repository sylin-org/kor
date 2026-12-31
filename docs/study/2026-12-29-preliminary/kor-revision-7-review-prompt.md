# Independent review · Does KoR need three representations?

Your Revision 6 review made us reconsider what comes back from a query and what must survive a save. We adopted tracked entity reads and a small `new!` helper. The harder question is whether **persisted, queryable and permitted state** require three representations, or whether we can separate their responsibilities with less machinery.

Please challenge the framing itself. All layers, including LinqR, are ours to improve.

> **Fifth founding law · Architectural sufficiency.** Every responsibility belongs to the smallest layer capable of fulfilling it. Guarantees arise from types, structure, ownership and composition wherever possible. Every additional mechanism must justify the responsibility it introduces.

## Start with one edit

Before reading our implementation candidates, read the [application walkthrough](../../../README.md), [founding laws](../../../VISION.md#seven-founding-laws) and [contributor guidance](../../../AGENTS.md). Sketch your smallest design for this sequence.

1. A worker reads urgent ticket 43 at revision R and starts preparing a draft from its protected description. A supervisor watches the permitted ID, subject and priority.
2. An authorized editor corrects only the private description. The ticket stays urgent.
3. The worker tries to commit the old draft. A different editor loads the ticket, changes only priority and saves. Restart the process and reload.
4. Revoke the supervisor's access without modifying the ticket. Deliver the next watch update and attempt a stale write through a previously valid handle.

For each step, identify who knows what changed, which evidence survives, which checks must run, who can observe a difference and what must remain undisclosed. Distinguish a new storage revision, a membership transition and a change to a permitted result. Test the reverse case too, where authority changes without a write. Explain how a subscriber loses access without receiving fresh private data.

Then compare your design with the [Revision 7 separation](kor-revision-7-record.md#persisted-queryable-and-permitted-state), [decision ledger](kor-revision-7-record.md#6-revision-7-decision-ledger), [findings and reproductions](kor-revision-7-findings.md), [your previous review](kor-revision-6-review.md) and [M0 cases](../../plans/delivery.md#m0-acceptance-cases), especially 8, 13, 16, 19 and 22–25.

## Try to remove each mechanism

Compare a design that reuses one value wherever possible with the smallest alternative that gives storage a private representation. Consider borrowed views, existing LinqR plans and permits, generated mappings and any better alternative you discover. For every type, copy, conversion, trait, registration and runtime check, name the concrete failure if it disappears. Count work moved to application authors, generated code, contributors and the query engine. Show what a two-field Todo can leave out entirely.

Pressure-test these boundaries in order of importance.

1. **Completeness and confidentiality.** Can a normal query, clone, guarded edit and save preserve protected data without exposing it to a public scalar, custom decoder, filter, diagnostic or model echo? Try `#[linqr(skip)]`, `FromRow`, `Queryable::duplicate` and an application in another crate. Identify who is trusted to see plaintext. Show how an authorized operation gets precisely the access it needs. If you propose a token, show why another implementation cannot reuse it for a different field, tenant or purpose.
2. **Editable results.** Test the actual path from a managed SQLite row to `Tracked<T>` with its matching stamp. Force a competing write between any two reads. Compare `.all()`, `.first()`, `.find()`, a projection containing its ID, `.distinct()`, pagination and a watch. Our custom `Answer` probe establishes types only. Can a native LinqR binding preserve editability where justified and refuse the ambiguous cases? Name the smallest upstream change if needed.
3. **A shared rule under different authority.** Enforce capacity when the writer sees only some assignments. Try a protected-only edit, a now-hidden conflict, a tenant-local parent, a shared catalog and a second writer that registered only the parent. Can explicit domain composition and existing store constraints carry these guarantees without a central policy engine?

Prefer one end-to-end counterexample over a large collection of type stubs. Verify the sibling [LinqR](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/README.md) baseline (`50987378`) and record drift. Where it settles a dispute, use Rust 1.89.0 and installed stable with the managed SQLite adapter. Mark each claim as compiled, executed, source-inspected or proposed. Where KoR has no implementation yet, identify precisely what a probe substitutes.

## Return a decision we can act on

Lead with the smallest design you would ship and your strongest disagreement. Include a compact table tracing the private edit and revocation, the Rust a developer writes, the exact owner of each guarantee and one deliberately broken variant per essential boundary. Rank proposed ADR and acceptance-case changes. Identify one capability that falls out of this composition and the one decision to settle before M0 implementation.

Save the review as `kor-revision-7-review.md` beside this brief and link it from the [study index](README.md). Keep temporary probes under ignored KoR directories and remove them afterward. Leave the decision ledger and product code unchanged for the next synthesis.
