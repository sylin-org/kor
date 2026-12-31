# Follow-up review · What can KoR leave out?

I'd like you to revisit your [first-save review](KoR-application-experience-review.md) in light of KoR's fifth founding law. I'm especially interested in ideas neither review has considered, and in places where a simplification would quietly cost us a guarantee.

> **Architectural sufficiency.** Every responsibility belongs to the smallest layer capable of fulfilling it. Guarantees arise from types, structure, ownership and composition wherever possible. Every additional mechanism must justify the responsibility it introduces.

The law is adopted. The proposed cuts are open to challenge. You have no obligation to defend your earlier recommendations or agree with ours.

## First, form your own judgment

Read [AGENTS.md](../../../AGENTS.md), the [founding laws](../../../VISION.md#seven-founding-laws), the [application experience note](KoR-application-experience.md) and your earlier review. Before reading our audit, sketch the smallest KoR application you would actually want to maintain. Start with a Todo that can be saved, reloaded and safely edited. Add one capability of your choice. Show the Rust the developer writes, which existing guarantees carry through and which components can stay entirely absent.

Reconsider each of your five ranked amendments in section 6 of your review. Would you keep, narrow, replace, defer or withdraw it? Name the concrete failure it prevents, who owns the facts needed to prevent it and what happens if the mechanism disappears. If a simpler design transfers work to application authors, other pillars or generated code, count that cost.

## Then challenge our conclusions

Compare your independent assessment with the [architectural sufficiency review](kor-architectural-sufficiency.md), [Revision 5 ledger](kor-revision-5-record.md#6-revision-5-decision-ledger) and [M0 acceptance cases](../../plans/delivery.md#m0-acceptance-cases). Give particular attention to these disagreements.

1. **Identity and construction.** Can a real UUIDv7 field by default, an explicit business key when supplied and separately declared relationships do the job? Which concrete failure justifies nominal typing? Recheck the proposed blanket `TransparentColumn` implementations for overlap and try passing an `Id<Currency>` to a country lookup when both keys use strings. Show your preferred construction syntax.
2. **Save semantics.** A fresh value and a detached replacement may carry the same key. Who can distinguish their intent? Revisit `.save()` and `.upsert()` using an import colliding with an edited natural key, a deleted and recreated record, and an uncertain commit. State which guarantees each contract can honestly offer.
3. **Transitions.** Reopen a resolved ticket whose retained assignee is now off shift. Compare that with reassignment, restoration and the agent simply clocking out. Which cases can the existing original and final values handle? What information, if any, is missing?
4. **Sensitive data.** A model echoes a private description into a public summary. Compare a restricted input view, a restricted output type and your proposed sensitivity analysis. Where can KoR enforce a guarantee when an arbitrary Rust helper transforms the text?
5. **Call syntax.** Try a command with three participants and a consumer in another crate. Do dual rule methods and tuple dispatch still earn their complexity? Include what the developer sees when a call is wrong.

## Look beyond both reviews

Where else have we duplicated knowledge or built an engine for something Rust, LinqR or an existing contributor can already do? Which capability could we gain by composing facts we already have? Where would you defend a more substantial mechanism against our attempt to remove it?

All layers are ours to improve. Check disputed claims in the sibling `LinqR` and `koan-framework` checkouts. Use focused compiler probes where they can settle a question. Distinguish inspected behavior, reproduced results and design proposals. Keep this round focused on architecture and evidence.

Save your response as `kor-fifth-law-review.md` beside this brief and link it from the [study index](README.md). Lead with what changed your mind, what you still defend and your most valuable new finding. Include the five verdicts, a small counterexample for each material disagreement and a ranked set of changes to the ADRs or M0 tests. Close with any genuine product decisions the maintainer needs to make.
