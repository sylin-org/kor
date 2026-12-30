# Independent review · The complete KoR application experience at 1 km

Imagine you own the application for three years. **Can you start with a useful Rust program, grow it into a dependable service and still change one business decision without relearning the whole system?**

Give us your independent answer. We want to understand what KoR should feel like to an application author, a maintainer and a coding agent. Challenge the premise where it fails. The most useful finding may be an obligation we forgot, a choice Rust already makes for us or an entire layer we can remove.

## Start from the outside

1. Read [AGENTS.md](../../../AGENTS.md), [README.md](../../../README.md), [VISION.md](../../../VISION.md) and the [study index](README.md). Record what a first-time author would expect to write, what they could safely assume and what is still unclear. Sketch your own first ten minutes before reading our proposed journey.
2. Read [the application experience study](../../guides/application-experience.md). Use the [support walkthrough](../../guides/support.md), [capability study](kor-capability-study.md), [Revision 8 decisions](../../architecture/decisions.md#6-revision-8-decision-ledger) and [delivery plan](../../plans/delivery.md) to check the promises. The ledger governs current decisions. You may challenge any of them.
3. Consult the [Koan design reference](Koan-2.0-design-reference.md), [LinqR reference](LinqR-0.4.0-design-reference.md) and [Koi and S² study](LinqR-Koi-S2-architecture.md) where they affect an experience. Check sibling sources for claims about existing behavior. All layers can evolve. Keep the experience native to Rust.

KoR is at the specification stage. Label proposed application code, imagined command output, observations of existing systems and measured results distinctly. A design review can be valuable without a build. Explore implementation details only when they change an author's experience or expose a concrete limit.

## Show us one application growing up

Tell one connected story from an empty directory to a running service, a difficult change and a handoff. Use the association renewals example, or choose a stronger example and explain why. Keep the late renewal change below as a common test. Show small Rust snippets, commands, configuration, visible results and edits at the points where the experience changes. Make the total setup visible, including whatever a template would generate.

Cover these eleven areas through user needs. For each, show what the author chooses, what KoR can infer, what carries forward and one consequence the user can observe. Name anything the application can leave out completely.

| Area | Question to answer |
| --- | --- |
| Domain modeling and data | How soon can I save, query, change and reopen something useful? |
| Composition and hosting | What do I install, configure and run? How do I learn why a capability is unavailable? |
| Business operations and workflows | What starts as a method? What changes when several steps or an outside service become involved? |
| Events, reactions and schedules | What happens on a committed change, on a new day without a write, after downtime and on replay? |
| AI capabilities and agents | How do I declare and use a capability, constrain its inputs and handle missing or obsolete output? Which actions may an agent take? |
| APIs, integrations and live experiences | How do a browser, partner and MCP client use the same decisions while receiving different answers? |
| Identity, tenancy and governance | What changes when another organization joins or access is withdrawn during a session? |
| Storage, files, caching and messaging | Where do receipts, cached answers and queued work live? What survives a crash or provider change? |
| Discovery and distributed operation | What works alone? What can optional Koi and S² participation add? Disconnect it and show the result. |
| Development, testing and operations | How do I test locally, understand a refusal, deploy, diagnose a failure and recover without guessing? |
| Contribution and extensibility | Can a new capability consume old declarations in two unrelated applications without editing KoR core or rewriting either domain? |

## Pressure-test the most important promises

**A late change with a fresh maintainer.** “Customers with an outstanding payment must stop renewing automatically. Keep them on the staff list. Existing authorized manual renewals must still work.” Show the smallest credible diff, the consumers affected and the behavior of queued work, a charge already accepted by a provider and a limited partner view. Identify where a confident explanation must stop. What must the developer still decide?

**A newcomer and a coding agent.** Give each the same ordinary project handoff. What would they need to read, ask, generate, run and repair? Compare with idiomatic Rust under equivalent guarantees. Account for setup, generated code, migration work, test coverage, tool output and debugging. Separate authoring context from what an AI assistant using the live application sees. Describe a reproducible comparison if measurement is unavailable. Avoid invented timings or token savings.

**A capability that arrives a year late.** Pick one valuable extension the original author never anticipated. Show how it can use existing declarations, what the application must still authorize, what its contributor owns and what happens when it is removed. Reverse the experiment by adding one new domain rule to the existing application. Which installed capabilities can use it immediately? Which require an explicit connection, and why?

**Apply the fifth law to the whole product.** Identify where KoR asks for information it already has, where it assumes something only the developer can know and where hidden machinery increases maintenance cost. Find one tempting feature to cut, one missing experience worth prioritizing and one strategic opportunity we have overlooked. Explain what evidence would change your recommendation.

## Deliver the review

Lead with your verdict and the strongest objection to it. Show the application journey, then rank the highest-impact improvements by benefit to authors and cost to contributors. End with the smallest end-to-end demonstration that could falsify the product thesis and the one product decision you would settle next. Keep any adapter or compiler investigations in an appendix.

Save the report as `docs/study/2026-12-29-preliminary/kor-application-experience-1km-review.md` in KoR. Link it beside this brief in the [study index](README.md). Leave other documents, product code and sibling repositories unchanged. Keep any disposable probes inside KoR's ignored scratch directories and clean up your own files. No commits or publishing.
