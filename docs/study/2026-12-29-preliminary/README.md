# Preliminary architecture study · 29 December 2026

This study records how the design evolved. Some reviews recommend approaches that later decisions rejected. For current work, start with [KoR documentation](../../README.md), the [eight laws](../../../VISION.md#eight-founding-laws) and the [decision ledger](../../architecture/decisions.md#6-revision-8-decision-ledger).

Review prompts describe tasks at the time of each investigation. Their examples, names and proposed APIs can differ from the current design. Check the source revision before repeating an experiment.

## Studies and reviews

### KoR as a meta-framework · The Lego lens

| Document | Scope |
| --- | --- |
| [KoR through the Lego lens](../composability.md) | Traces how Koan contributors build on one another, explores what Rust and LinqR already supply and proposes [the third contributor test](../composability.md#the-third-contributor-test). |
| [Independent composability review prompt](kor-lego-composability-review-prompt.md) | Revisit Koan independently, then challenge the study and find new ways for third parties to build and extend frameworks on KoR. |
| [Independent composability review](kor-lego-composability-review.md) | Pass 1 is saved. The reviewer traces GardenCoop and examines what an independent contributor can access. |
| [Contributor sovereignty and composability](../contributor-sovereignty.md) | Follow Poster into Storage and a SnapVault image through Media, AI and vector search. Ask whether an outside author can reuse and extend each result. |
| [Resume the Lego review at Pass 2](kor-lego-composability-pass-2-prompt.md) | Continue the saved review with the new findings on contributor sovereignty, composable inputs and outputs, and reuse across frameworks. |
| [What does it mean to save artwork?](../value-placement.md) | Separate identity, ownership and physical placement. Follow a save through destination selection, a change of defaults and recovery across independent stores. |
| [KoR prototype epic](../../plans/prototype.md) | Test the minimum shared machinery with independent Data and Media examples, a document stored two ways and a chain of outside contributors. Remove the examples and account for what remains. |

### Developer sovereignty · Sixth-law amendment

The [eight founding laws](../../../VISION.md#eight-founding-laws) govern the current design. The [Revision 8 ledger](../../architecture/decisions.md#6-revision-8-decision-ledger) retains 18 IDs. Seventeen are active. [ADR-003 is deprecated](../../architecture/developer-sovereignty.md#adr-003-is-deprecated). Earlier reviews and prompts preserve their original context.

| Document | Scope |
| --- | --- |
| [Developer sovereignty in KoR](../../architecture/developer-sovereignty.md) | What happens when the developer supplies a custom answer, why the protected-value mandate was retired and how all 18 decisions fare under law six. |
| [Independent sixth-law review prompt](kor-sixth-law-review-prompt.md) | Ask a fresh reviewer to challenge the boundary between defaults and author decisions across the whole framework. |
| [Independent sixth-law review](kor-sixth-law-review.md) | The reviewer challenges the division of responsibility for classification, permissions and queries that need some local processing. |
| [Targeted LinqR prompt: capability elevation and `Note` lineage](linqr-capability-elevation-and-note-lineage-prompt.md) | Historical assignment. [Read the follow-up review first](kor-meta-framework-review.md#the-linqr-handoff-needs-revision). LinqR subsequently added [projection lineage and bounded completion](https://github.com/sylin-org/LinqR/commit/8b8c472ad254edb0a89b52cf4a7d5800fcc94c95). |
| [Meta-framework capabilities, relationship graphs, and posture lifecycle](kor-meta-framework-capabilities-and-lifecycle.md) | Explores relationships, settings, development identities and the conditions under which one contributor can extend another. |
| [Recursive composition and KoR's minimal stud geometry](kor-lego-composition-and-minimal-studs.md) | Examines how .NET Koan contributors share facts and proposes six small contracts for KoR. The [prototype](../../plans/prototype.md) tests what can be left out. |
| [Independent meta-framework evaluation prompt](kor-meta-framework-review-prompt.md) | Review how capabilities compose and where a proposed shared mechanism can stay local to its owner. |
| [Independent meta-framework review](kor-meta-framework-review.md) | Preserves the source-first assessment, [tests the proposals](kor-meta-framework-review.md#pass-2-what-i-would-keep-change-and-defer), explains [why the LinqR brief needs revision](kor-meta-framework-review.md#the-linqr-handoff-needs-revision) given work underway at review time and recommends [business commitments across deployments](kor-meta-framework-review.md#7-the-next-frontier) as the next design question. |

### The complete application experience at 1 km

How far can an application grow while the knowledge required to change one business decision stays small? This review looks across the whole product. Revision 8 remains the engineering baseline.

| Document | Scope |
| --- | --- |
| [The complete application experience](../../guides/application-experience.md) | Follow an association from local subscriptions to governed renewals, a new reporting capability and a change of maintainer. |
| [Independent review prompt](kor-application-experience-1km-review-prompt.md) | Test the end-to-end experience across eleven areas, including the cost of a late change for a human and a coding agent. |
| [Save a Todo and build a support desk](../../guides/support.md) | The detailed Active Record walkthrough, including assignment, protected drafts, publication and live updates. |
| [Serving a business capability in KoR](../serving.md) | A proposal for the application experience behind a task list and a supervisor's triage queue across Web, MCP and live updates. |
| [Independent EntityController and KoR review prompt](kor-serving-business-capabilities-review-prompt.md) | Trace .NET Koan's REST and MCP behavior, record an independent KoR design, then compare strategic opportunities. |
| [Independent EntityController and KoR review](kor-serving-business-capabilities-review.md) | Compares the .NET Koan and LinqR sources, then challenges the proposed REST and MCP syntax, representation choices and defaults. |
| [Custom methods and representation pipelines review prompt](kor-serving-pipelines-and-extensions-prompt.md) | Follow-up brief challenging custom capability methods, `Accept` view/codec negotiation, dry-run CSV batch triage, and `Vary`/`ETag` caching under the fifth founding law. |
| [How far should a one-line publication take you?](kor-serving-pipelines-and-extensions-review.md) | Custom operations and format choices, including [developer control over protected fields and masks](kor-serving-pipelines-and-extensions-review.md#a-protected-field-can-have-a-custom-value), two Rust compiler checks, a 5,000-contact import and a proposal to compare what each audience can observe. |

### Revision 8 and its supporting evidence

Start with [one entity and three responsibilities](../../architecture/decisions.md#persisted-queryable-and-permitted-state). A customer corrects private text. Storage must keep it, a worker must discard a stale draft and a supervisor's queue should stay quiet. [Can the supervisor still change the priority?](../../architecture/decisions.md#semantic-concurrency-under-review) The [independent review](kor-revision-8-review.md) tests this question against LinqR and the fifth law. Tracked saves and reactions retain full observation checks.

| Document | Scope |
| --- | --- |
| [Architectural constitution and decision ledger](../../architecture/decisions.md#6-revision-8-decision-ledger) | Current contracts for managed reads, authored answers, shared writers and revocation. The row for KOR-ADR-003 preserves its deprecated status. |
| [Revision 8 findings](kor-revision-8-findings.md) | What the specialist demonstrated, where smaller mechanisms work and what a current predicate can establish about history. |
| [Revision 8 review prompt](kor-revision-8-review-prompt.md) | Independent review of semantic concurrency. Can an ordinary command and LinqR rule express the business guarantee? |
| [Independent Revision 8 review](kor-revision-8-review.md) | Records a SQLite race and LinqR experiments. The reviewer questions whether M0 needs additional concurrency APIs. The later sixth-law amendment supersedes the protected-value examples. |
| [Capability study](kor-capability-study.md) | Mapping of .NET Koan's 36 assessed claims to KoR, LinqR and optional pillars. |
| [Delivery plan](../../plans/delivery.md) | [25 Milestone 0 acceptance cases](../../plans/delivery.md#m0-acceptance-cases) and [case 26 on provider index advice](../../plans/delivery.md#case-26-index-advice). These are planned tests. |

### Previous round · Revision 7

| Document | Scope |
| --- | --- |
| [Revision 7 record](kor-revision-7-record.md) | The previous ledger and examples of identity, managed reads, persistence and permitted results. |
| [Revision 7 findings](kor-revision-7-findings.md) | Compiler and SQLite probes for construction, observations and scoped relationships. |
| [Revision 7 review prompt](kor-revision-7-review-prompt.md) | Independent review brief on persisted, queryable and permitted state. |
| [Independent Revision 7 review](kor-revision-7-review.md) | Two-crate SQLite and stream probe, followed by proposals for execution, protected values, shared writers and revision-bearing views. See Revision 8 for the adopted decisions. |

### Previous round · Revision 6

| Document | Scope |
| --- | --- |
| [Revision 6 record](kor-revision-6-record.md) | The prior decision table and the key construction, save and transition examples. |
| [Revision 6 findings](kor-revision-6-findings.md) | Compiler and runtime probes for identity, policy binding and protected callbacks. |
| [Revision 6 review prompt](kor-revision-6-review-prompt.md) | Questions about construction, concrete policies, private storage and transaction guarantees. |
| [Independent Revision 6 review](kor-revision-6-review.md) | The specialist's join, scope, tracked-read and index findings. Revision 7 distinguishes the proposed mechanisms from the decisions adopted. |

### Application experience after Revision 5

These earlier proposals explain the alternatives considered. The [Revision 5 record](kor-revision-5-record.md) preserves the original ledger and two examples that motivated revisions.

| Document | Scope |
| --- | --- |
| [KoR-application-experience.md](KoR-application-experience.md) | A Todo walkthrough, progressive capabilities, UUIDv7 identity before persistence, explicit business keys and the guarantees of `.save()`. |
| [KoR-application-experience-review-prompt.md](KoR-application-experience-review-prompt.md) | Independent review of the README, Rust construction syntax, save semantics and opportunities to simplify the application experience. |
| [KoR-application-experience-review.md](KoR-application-experience-review.md) | Specialist review findings: provenance-split `.save()` vs `.upsert()` contract, `rustc 1.89.0`/`1.100.1` probes on `new!(Todo { ... })` and generic `Id<T>`, upstream `LinqR` `TransparentColumn` and nullable-FK join recommendations, transition invariants, and `#[pii]` taint provenance. |

### Follow-up under the fifth founding law

These documents reassess the first-save proposals and Revision 5 mechanisms against KoR's fifth founding law.

| Document | Scope |
| --- | --- |
| [kor-architectural-sufficiency.md](kor-architectural-sufficiency.md) | Initial audit of all 18 decisions. Revision 6 revisits its recommendation on nominal IDs. |
| [kor-fifth-law-review-prompt.md](kor-fifth-law-review-prompt.md) | Follow-up review brief challenging both the first-save recommendations and the architectural sufficiency cuts. |
| [kor-fifth-law-review.md](kor-fifth-law-review.md) | Reconsiders nominal keys, transition guards, version reuse and command dispatch. The later sixth-law amendment supersedes the protected-value recommendations. |

### Initial proposal and review brief

These documents framed the original hypothesis and the multi-agent specialist review.

| Document | Scope |
| --- | --- |
| [Koan-for-Rust-foundations.md](Koan-for-Rust-foundations.md) | Original founding philosophy and early developer-experience sketches before the `Tracked<T>`, `#[command]`, and declarative `#[must]` revisions. |
| [Koan-for-Rust-specialist-prompt.md](Koan-for-Rust-specialist-prompt.md) | Independent review brief, cross-repository reading sequence, and six pressure-test dimensions (feasibility, desirability, contributor design, failure modes, strategic positioning, and falsifiable evidence). |

### Sibling baseline studies

These notes capture the state of the four sibling baselines evaluated on 29 December 2026 (`LinqR 0.4.0`, `Koi 2.3.3`, `S² 0.6.1`/`0.6.2`, and `.NET Koan 2.0`).

| Document | Scope |
| --- | --- |
| [LinqR-0.4.0-design-reference.md](LinqR-0.4.0-design-reference.md) | `LinqR` 0.4.0 (`50987378`) design reference covering detached rules, plans, questions, permits, verification, and incremental observations. |
| [LinqR-Koi-S2-architecture.md](LinqR-Koi-S2-architecture.md) | Comparative study of what `Koi` (`b1a47571`) and `S²` (`72686ff`) build on `LinqR`, separating query semantics from host-owned evidence, authority, and operational consequences. |
| [Koan-2.0-design-reference.md](Koan-2.0-design-reference.md) | `.NET Koan` 2.0 (`c7dd101a8`) design reference separating durable Active Record and module-composition wins from CLR-specific mechanisms. |
| [S2-0.6.1-specialist-review.md](S2-0.6.1-specialist-review.md) | Historical counterexample from `S² 0.6.1` (`72686ff`, resolved in `8d16535`) demonstrating how losing typed ordering across a merge boundary silently drops rows from paginated results. |
