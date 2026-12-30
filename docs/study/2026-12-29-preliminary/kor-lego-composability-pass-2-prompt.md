# Resume the Lego review at Pass 2

[Study index](README.md) · [Saved Pass 1](kor-lego-composability-review.md) · [Original Pass 2 brief](kor-lego-composability-review-prompt.md#pass-2-challenge-our-findings-and-expand-the-design-space)

Your independent review of .NET Koan is already on disk. Continue from it. Read [your saved findings](kor-lego-composability-review.md) first. Preserve that text exactly and append `## Pass 2` to the same file. If a finding changes, explain the correction in Pass 2. There is no need to rerun Pass 1.

## Read next

1. Read the [original Pass 2 assignment](kor-lego-composability-review-prompt.md#pass-2-challenge-our-findings-and-expand-the-design-space) and its references. Keep its questions about contributor experience, the third contributor test and new opportunities.
2. Compare [KoR through the Lego lens](../composability.md) with [the six proposed common conventions](kor-lego-composition-and-minimal-studs.md). Both are proposals open to challenge.
3. Read [Contributor sovereignty and composability in KoR](../contributor-sovereignty.md). Check the material claims against the linked Koan sources at `c7dd101a8e28` and LinqR at `8b8c472ad254`. Identify any relevant revision changes.

## Extend the review with these questions

**Could someone outside Sylin build the same experience?** Use GardenCoop's `GardenSteward.InSession(...)` to trace one actual use of privileged access. Also revisit the generator finding. Separate introducing an annotation, carrying it, reading its compiled meaning and acting on it. Identify the smallest public capability an outside author needs. Challenge whether contributor sovereignty follows from the sixth law, needs a separate design principle or is already adequately covered.

**Can a contributor consume another framework as naturally as an application can?** Let Poster use Storage for persistence and Marketing use Poster. Show what each author writes, which choices remain local and what a new storage adapter can improve transitively. Ask whether pillars and contributors need different architectural privileges.

**Can the result become someone else's input?** Follow SnapVault's stored original through Media, a smaller copy, AI understanding, an embedding, vector storage and retrieval of the original photo. A contributor may recur in different roles. Distinguish the existing text embedding path, a proposed direct image embedding path and a later retrieval-augmented answer. Identify where the application currently joins APIs by hand.

Now introduce a third-party OCR package after all those pieces ship. Can it consume the same transformed image without making the application copy bytes or repeat a MIME type? Show what can stay ordinary Rust, what the receiving package needs to know and where an explicit integration is justified. Consider branching and ownership of a one-pass source. Can the composition itself become a reusable semantic media library that a fourth team extends?

**What can we remove?** Test whether the proposed core conventions, typed registries, bridge activation and shared selection types each buy a combination that simpler public Rust or LinqR surfaces cannot provide. A small common vocabulary should also let outside authors create vocabularies of their own.

## What to leave behind

- Contrast your independent findings with what changed after the second reading. Separate source observations, test expectations and proposals.
- Include at least three **new** composability opportunities beyond the examples supplied. For each, name the smallest commonality, its owner, the experience it enables and a case that would disprove its value. Include a new third-party vocabulary adopted by two unrelated frameworks.
- Rank the opportunities by useful combinations enabled per added convention. Recommend one next design question and name what to leave out. Keep the review at the level of framework authors and application experience.
- Append to [the existing review](kor-lego-composability-review.md), update its existing [index entry](README.md) to indicate completion and verify relative links. Leave the original Pass 1, laws, ledgers, other studies, product code and sibling repositories unchanged.
