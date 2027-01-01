# Independent review of KoR

Use the existing KoR checkout, including uncommitted files. This is a design review. Leave the working tree and the paused implementation alone. Report in the conversation. The goal is a general-purpose Rust meta-framework with the fewest meaningful moving parts.

## First, form an independent view

Read [AGENTS.md](../../../AGENTS.md) and the [ten founding laws](../../../VISION.md#ten-founding-laws). Save the roadmap, ADRs, prior reviews and handoff for the second pass.

1. Start with an application author, then an author offering a capability to someone else. What would each try to write before learning KoR? Use a simple save and a workload with no database. What would they predict happens on success and on failure?
2. Inspect primary sources in the sibling repositories if available. Record revisions. In `../koan-framework/src` trace bootstrap in `Koan.Core`, scope in `Koan.Data.Core/Scope/DataScopePlan.cs`, a contributor in `Koan.Tenancy/Initialization/TenancyModule.cs` and a request in `Koan.Web/Controllers/EntityController.cs` or `Koan.Mcp`. Trace another combination through Media and Storage. In `../LinqR/core/linqr/src` trace a predicate and a subscription. Look for uses outside storage in `../s2` or `../koi`. State gaps in the evidence.
3. Draw the smallest dependency graph you would design in Rust. Follow one choice from its author to two independently written consumers. Change the active scope, override a default and remove an optional contribution. What should remain true? What can disappear?
4. If you ask fresh readers, give them one snippet without your interpretation. Ask what it does, what seems odd and how they would express their intent. Treat the answers as evidence of first impressions. They carry no architectural authority.

**Record your initial graph and predictions in the conversation before reading further.** Include something that would change your mind. Continue without waiting for a reply.

## Then test it against KoR

Read the [second-pass handoff](handoff.md), inspect the checkout and compare your graph with the [capability graph](../../architecture/capability-graph.md), [responsibility boundaries](../../architecture/ownership.md) and [delivery plan](../../plans/delivery.md). Use historical material only for specific questions.

For each issue name the author’s intent, actual behavior with file and line evidence, who should own it, the observable cost and the smallest change worth considering. Rank the findings. Include what you would keep and where you disagree with the previous diagnosis. Distinguish a broken experiment from a flaw shared across the design. End with the decisions that need Leo’s judgment. Stop before making changes.
