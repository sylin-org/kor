# Independent review of KoR's architecture and Prelude

We propose a general-purpose Rust meta-framework. An application author expresses a decision once. Another author can use that decision in a framework the first author never anticipated. A third can compose the result through exactly the same public surface as our own contributors. What is the smallest set of things those authors need to agree on?

We are developing KoR by following a dependency graph. Each step should unlock something an independent author can do. Each edge should name a real prerequisite. A milestone earns its place when the capability survives deleting the example and a simpler Rust solution demonstrably falls short. Challenge the premise, the graph and the work so far. We want your judgment about where to go next.

Work from the **local KoR working tree**, including untracked files. Record the revision and what you actually inspected. Read [AGENTS.md](../../AGENTS.md) for repository conventions. Treat the current implementation, adopted decisions, proposals and historical reviews as separate sources of evidence. Save short conclusions after each pass in `docs/study/prelude-architecture-review.md` so another session can resume. Index that report in [the docs](../README.md). Leave the implementation and roadmap untouched.

## 1. Draw the graph you would build

Start with [the vision and seven laws](../../VISION.md), [the capability graph](../architecture/capability-graph.md), [the F0 dependency graph](../plans/f0-root-scope.md#dependency-graph) and [the foundation epic](../plans/foundation.md). Read the milestone goals and exits first. Reserve the implementation evidence for the second pass.

- Describe KoR in your own words for an application author and for a framework author. Where would either still be thinking about machinery? What should they be able to ignore safely?
- Draw your own minimal dependency graph. For each disputed edge, identify the operation that becomes impossible without it. Distinguish development order from dependencies that must exist in the running program. Which work can disappear, move to a contributor, proceed independently or wait?
- Challenge all seven laws, especially where they pull in different directions. What belongs to Rust, LinqR, a host, a module, an installation, a family, an adapter or the application? Separate what Cargo compiles, what a module makes available, what someone requests and what the application permits.

Save your provisional verdict before reading the code or our earlier reviews.

## 2. Review the framework we actually built

Read [the public guide](../../core/kor/README.md), [crate root](../../core/kor/src/lib.rs) and the modules and integration tests under `core/kor`, including [shared acquisition](../../core/kor/src/shared.rs) and its [socket tests](../../core/kor/tests/shared_listener.rs). Compare them with your graph and the evidence in the epic. Check the working tree again before concluding if F6 changed during your review.

| Milestones | Questions to investigate |
| --- | --- |
| F0–F2 | Can the same module stand alone and live in two hosts, or appear twice with different settings? Trace roots, names, provenance, defaults and explicit overrides. What survives removing the host? |
| F3–F4 | Can independent crates consume and offer ordinary Rust operations without special access? Trace a choice from a parameter to validation, selection and inspectable LinqR facts. Which facts are observations, which are declarations and what remains unknown? |
| F5–F6 | Compare one call, explicit startup and concurrent use. Who decides compatibility? Who owns acquisition if the first caller disappears? Trace a failed start, a slow waiter, retry, simultaneous releases, a newcomer during shutdown and a lease that outlives the app. What does dropping the last handle actually promise? Could less code deliver the same behavior? |
| F7–F11 | Which current choices constrain execution scope, cancellation, handoff, watching, recovery, explanation or removal of the examples? Identify the earliest expensive mistake we can still avoid. |

Try the [Rust checks](../../CONTRIBUTING.md#rust-checks) and a small external consumer or counterexample where it changes your verdict. Use real operations. Record exact commands, observations and limits. Mark deductions and unrun cases. Passing tests alone cannot tell us whether the abstraction deserves to exist.

## 3. Test the direction against the wider proposal

Read the [decision ledger](../architecture/decisions.md#6-revision-8-decision-ledger), [sovereignty amendment](../architecture/developer-sovereignty.md), [families](../architecture/capability-families.md), [prototype](../plans/prototype.md) and [delivery plan](../plans/delivery.md). Follow the [earlier studies](2026-12-29-preliminary/README.md) back to .NET Koan, LinqR, Koi and S² where they bear on a claim. Check primary sources where available. Revisit your [earlier Lego review](2026-12-29-preliminary/kor-lego-composability-review.md) in light of the running code.

Use these cases to find missing connections and unnecessary ones. Keep them as thought experiments where the implementation stops.

1. **Third-party composition.** Follow [Media, Storage and AI through Poster to Marketing](contributor-sovereignty.md). Swap an input, choose a different [destination for artwork](value-placement.md), then remove Poster. What can the next contributor still use? Compare with [our Lego study](composability.md).
2. **An application that grows.** Trace a [support rule](../guides/support.md) from a local save through relational adapters, [REST and MCP](serving.md), jobs and limited views. Compare the [three-year renewal change](../guides/application-experience.md). Who owns identity, invariants, concurrency, projection and explicit developer choices? Where does a human or coding agent have to rediscover context?
3. **No database.** Trace a bot or ETL pipeline filtering occurrences, then a watch over KoR's own availability. Use the [LinqR probes](linqr-watch.md). What work starts on declaration, refinement and the first `.when(...)`? Distinguish repeated events from changes to an answer. Who handles missed changes, recovery and last release?

## Give us a decision

Lead with a candid recommendation on whether to proceed to F7, revise an earlier layer or change the graph. Name the strongest reason you might be wrong.

Include your revised graph, the strongest part to preserve, the first thing you would delete or simplify, and the most important opportunity we missed. Rank findings by impact and reversibility. For each material finding, cite a file and symbol or test, describe the consequence for an author, give the smallest alternative and say what evidence would change your mind. Show the proposed public Rust expression wherever the experience would change.

Finish with the next capability you would prove, its actual prerequisites, one observation that would falsify the design and what remains when its example is removed. Spend your attention where you disagree with us. We want a direction we can act on.
