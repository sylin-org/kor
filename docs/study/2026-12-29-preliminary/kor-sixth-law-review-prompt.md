# Independent review of KoR under the sixth founding law

Review KoR as an application author, a framework contributor and a maintainer inheriting someone else's business decisions. Stay at the product and architectural level. Challenge our conclusions and show the smallest Rust an author should write. The goal is a judgment about responsibility and developer experience.

KoR has adopted [developer sovereignty](../../../VISION.md#developer-sovereignty-in-practice) as law six.

> Conventions fill the gaps left by developer intent. They never supersede it. The application author decides what the application does. KoR supplies defaults, explains their effects and honors the guarantees the author has chosen.

**KOR-ADR-003 is deprecated.** Keep that decision fixed. Test whether its assumptions survive elsewhere. Do not recreate mandatory protected-value wrappers, provenance tracking or release permissions under another name.

## First pass · Reach your own conclusions

Read [AGENTS.md](../../../AGENTS.md), [README.md](../../../README.md), the [six founding laws](../../../VISION.md#eight-founding-laws) and [study index](README.md). Before reading our sixth-law audit, write down your own answers to these cases.

```rust
#[entity]
pub struct Customer {
    pub name: String,
    #[protected]
    pub phone: String,
    #[protected]
    pub email: String,
}
```

1. **One ordinary REST publication.** A caller may see the resource but lacks phone access. The generated answer masks the phone. The developer supplies a branch number, their own last-four mask, an empty string, an omission or the original value intentionally. Show the experience for each case. Which fields retain defaults? How do you respect an assignment that changes no bytes? What tells a later encoder its job is finished?
2. **An edit and an answer.** Contrast changing the stored phone, changing its representation, accepting a write-only correction and deliberately showing it in an application-defined profile. Where does authority lie? Distinguish an explicit application decision from a caller submitting a value, requesting a format or naming a hidden field.
3. **A contributor arrives late.** Add MCP, CSV, logging or an AI integration to the application. Which choices travel with a shared representation? Which belong only to the original consumer? Test installation and removal, reversed order, a private correction, a visible suffix change, conditional reads, a pending stream and revocation. Describe what a human and a coding agent could learn from `kor explain`.
4. **Move beyond fields.** Pick two unrelated examples such as a typed key, a historical relationship, a nonrepeatable operation, an explicit backfill, an advisory index or an inference route. Find a convention that could wrongly become a veto and a promise that an apparently helpful fallback would break. State how an author changes each intentionally.

Record your preferred experience, the strongest objection and one strategic opportunity before comparing with our assessment.

## Second pass · Audit the decisions

Read the [amended ledger](../../architecture/decisions.md#6-revision-8-decision-ledger), [our assessment](../../architecture/developer-sovereignty.md), [support walkthrough](../../guides/support.md), [serving proposal](../serving.md), [representation review](kor-serving-pipelines-and-extensions-review.md), [delivery plan](../../plans/delivery.md) and [trust boundaries](../../../SECURITY.md). Older reviews document the reasoning of their time. Distinguish those records from current guidance.

- Give a verdict on each of the 18 IDs. For every active decision identify the smallest owner, the convention an author may replace, the guarantee the application actually chose and the first concrete failure if it disappears. Flag any requirement with no defensible owner. For 003, find residual dependencies and propose removals.
- Apply laws one, five and six together. What can authors omit? What can the framework omit? Who decides? Try removing every proposed override flag, additional trait, second schema or global policy mechanism before recommending one. Include one place where our interpretation of sovereignty goes too far.
- Explain where technical constraints genuinely limit an author's choice. Ground disputed claims in primary source paths when relevant, such as [LinqR presentation](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/src/present.rs#L50), [query access](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/permit.rs#L318) or [Koan's transform filter](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Transformers/EntityOutputTransformFilter.cs#L49). Distinguish evidence, inference and proposed behavior. All layers can evolve.
- Compare at least two opportunities we missed. Show the change a developer makes, the burden on contributors, the outcome for a runtime agent and a case that would disprove each claim. End with the single product decision you would settle next.

## Handoff

Lead with your verdict, the smallest convincing example and the strongest counterargument. Preserve the first-pass conclusions, then show where the comparison changed your mind. Rank proposed cuts and corrections by their effect on application authors. Keep this a documentation review.

Save the report as `docs/study/2026-12-29-preliminary/kor-sixth-law-review.md` in KoR and link it beside this brief in the [study index](README.md). Leave the adopted laws, ledger, existing studies, product code and sibling repositories unchanged. No commits or publishing.
