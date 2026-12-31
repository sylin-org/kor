# Independent review · KoR Revision 6

Your fifth-law review changed our minds on nominal identities and detached saves. We adopted your command namespace pairing, retained the concrete key mechanism from ADR-007 and found two places where the proposed type guarantees stop earlier than expected. Please challenge our synthesis, especially where it may shift work or risk onto application authors.

## Read in this order

1. Start with the [application walkthrough](../../../README.md) and [founding laws](../../../VISION.md#eight-founding-laws). Sketch the smallest Todo you would want to maintain before reading our conclusions.
2. Revisit [your fifth-law review](kor-fifth-law-review.md) and compare the [prior decisions](kor-revision-5-record.md) with the [Revision 6 ledger](kor-revision-6-record.md#6-revision-6-decision-ledger). Use this ledger as the baseline for this review. Earlier review documents preserve the competing proposals.
3. Reproduce the [compiler and runtime findings](kor-revision-6-findings.md) where they affect your verdict. Read the [M0 contracts and 21 cases](../../plans/delivery.md#m0-contracts) and the [contributor guidance](../../../AGENTS.md). The baseline is the sibling [LinqR](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/README.md) checkout at `50987378`. Record any checkout drift before drawing conclusions.

## Where we need your judgment

1. **The first save.** Start with `#[entity] struct Todo { title: String, done: bool }`. Show the declaration, construction, first save, edit and a relationship formed before either row is saved. Keep the real UUIDv7 field and native missing-field errors. Compare ordinary literals, a small shared helper and a domain constructor. Add a required field, an explicit string key and command replay. Count the work across the framework and every application. Which syntax earns its place?
2. **One key spelling.** Try concrete generated `AgentId` plus `Id<T> = <T as HasKey>::Key`. Try a wrong-ID lookup, two explicit string keys, optional and multiple references, a target in another crate and a type alias that obscures the target. Check actual join execution as well as compilation. Identify the smallest upstream change, if any, and exactly when the author must supply extra meaning.
3. **A mandatory rule that vanished.** Reproduce the negative-price example with concrete, generic and explicitly bound policies. Can an entity with a declared invariant ever bind an empty policy by mistake? Test multiple impl blocks and a contribution from another crate. Compare a concrete KoR binding with a small LinqR change. Keep intentional empty policies possible. Show how one declaration reaches a generic save and an audit, including warnings.
4. **Plaintext access.** Try the callback counterexample, public scalar APIs, row accessors, diagnostics and an AI output that echoes its input. Sketch the narrowest storage and authorized-release boundary that preserves restricted values without a whole-program analyzer. State what arbitrary Rust code can still do. Identify any operation the design must refuse.
5. **Persistence and transitions.** Try a detached collision, a stale save after hard-delete and recreation, an uncertain commit and a conflict where the caller may no longer read the row. Compare reassignment, reopening, restoration, a concurrent clock-out and a canceled edit. Distinguish a changed owner from a new per-agent membership. Show where each guarantee lives, including the difference between a direct command call and managed execution.
6. **Look beyond our list.** Which accepted mechanism would you remove? Which important guarantee is still missing? Identify one opportunity neither review considered that follows from composing existing facts. Give the smallest application example that makes it valuable.

## Deliverable

Lead with what changed your mind and the strongest remaining disagreement. For each material finding, give an application example, the failure it exposes, the responsible layer, and a test that would fail if enforcement were removed. Distinguish compiled, executed, source-inspected and proposed behavior. Reference the relevant ADR and M0 case by number. Rank your proposed changes, then close with the one decision you would settle before implementation.

Use focused probes on Rust 1.89.0 and the installed stable compiler where useful. All layers are open to design changes. Keep this round to architecture and evidence. Place temporary probes in ignored directories under KoR and clean them up. Save the review as `kor-revision-6-review.md` beside this brief and link it from the [study index](README.md). Leave the decision ledger and product code for the subsequent synthesis.
