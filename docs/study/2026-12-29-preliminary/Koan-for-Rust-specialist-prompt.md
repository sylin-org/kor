# Independent specialist review · Koan for Rust

Please review a proposed Rust meta-framework as a principal Rust engineer, framework designer and skeptical application developer. Assume you have no prior conversation with me. I need a decision about what is worth pursuing, what should change and what could disprove the idea. You have permission to recommend a different direction or no framework at all.

This is a design review. Save your Markdown review beside this brief and link it from the [study index](README.md). No implementation, builds, deployments, lab access or contact with running services is needed. Treat earlier reports as evidence to check. Their historical implementation instructions and test commands belong to those assignments.

## The question

Could a Rust application preserve one concise expression of a business decision as it grows across storage, live observations, background work, tenancy, HTTP, MCP and AI? Could contributors make those capabilities cooperate while keeping application code comprehensible to both humans and coding agents?

My hypothesis is that much of the recurring cost of Rust application development comes from having to reconstruct infrastructure decisions. I want to know whether that cost can genuinely be removed, how much would merely move into macros or runtime behavior, and whether the result would be worth maintaining.

## Materials and method

The notes are in `docs/study/2026-12-29-preliminary/` alongside this prompt. The four independent checkouts are under `../` (sibling `sylin-org` checkouts). **Koan in the evidence means the .NET project `koan-framework`. Koan for Rust is the proposal under review.** Keep those distinct from any similarly named repository.

| Project | Baseline used in this discussion |
|---|---|
| [LinqR](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/README.md) | 0.4.0 · `50987378` |
| [Koi](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/README.md) | 2.3.3 · `b1a47571` |
| [S²](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/README.md) | Study at 0.6.1 · `72686ff`. Later checkout at 0.6.2 · `d518157` |
| [.NET Koan](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/README.md) | 2.0 · `c7dd101a8` plus working documentation |

Read the relevant local instructions in each checkout. Record the revisions you actually inspect. If a checkout has advanced, distinguish current behavior from historical evidence. If you only have the attached notes, review them and state which claims you could not independently verify. Prefer a short decisive source trace over an exhaustive file inventory.

Follow the reading order below. Form a provisional judgment from the projects before reading our interpretation. Keep a list of facts each host must supply that a framework could never safely guess.

### 1. LinqR — what a question means

Read the [vision](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/VISION.md), [architecture](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/ARCHITECTURE.md) and relevant parts of [QUERY.md](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/QUERY.md). Trace [one policy across intake, a feed and SQL](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/examples/eligibility/README.md), then [one permitted selection from snapshot to incremental delivery](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/examples/review_queue/examples/follow.rs).

Separate a rule, an ordered plan, a question, a binding and a particular run or subscription. Identify what can be reused safely. Check the difference between arrival filtering, following an answer and maintaining visible membership. Identify what LinqR deliberately leaves to its host.

### 2. Koi — what counts as a fact

Start with the [intent ledger](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/intent.rs#L1021), [fact store](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/store.rs#L11) and [caller grants](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/grant.rs#L285). Follow [OfferDemand](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/query.rs#L533), where rules help determine which probes and publications should exist. Contrast [keyed watches](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/query.rs#L603) with [operational events](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/activity.rs#L15).

Ask what a changed generation, stale evidence, incomplete coverage or an identical repeated occurrence means. Which parts could be shared without embedding Koi's discovery model in the framework?

### 3. S² — what an observation can cause

Read the [resource catalog](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-spec/src/catalog.rs#L20). Trace [shared inventory acquisition and per-caller projection](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/watch/inventory.rs#L524). Compare [selecting targets](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/select_exec.rs#L111) with [checking and acting on a service](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/select_exec/services.rs#L135).

Explain when an observation can be shared, when authority must be rechecked, and why a complete selection cannot guarantee atomic effects. Consider the case where the first successful action intentionally invalidates its selection predicate.

### 4. Compare your reading with the prior analysis

Read [LinqR design reference](LinqR-0.4.0-design-reference.md), especially sections 2, 5, 6, 9 and 10, then [What Koi and S² build on LinqR](LinqR-Koi-S2-architecture.md). Identify at least one assumption worth challenging.

Use the [S² ordering report](S2-0.6.1-specialist-review.md) as a historical counterexample. A final merge lost a typed ordering and a service disappeared from paged results. Release `8d16535` introduced a [typed resource merge](https://github.com/sylin-org/s2/blob/8d16535174400bf243278162a5327f9c9263b83b/crates/s2-spec/src/catalog.rs#L42) with [coordinator use](https://github.com/sylin-org/s2/blob/8d16535174400bf243278162a5327f9c9263b83b/crates/s2-engine/src/fleet_exec.rs#L607) and [regression cases](https://github.com/sylin-org/s2/blob/8d16535174400bf243278162a5327f9c9263b83b/crates/s2-engine/src/fleet_exec.rs#L707). Extract a lesson for preserving meaning across boundaries. Do not assume the old defect is still present.

### 5. .NET Koan — what composition buys

Read the [product objective and architectural laws](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/CLAUDE.md?plain=1#L6). Start with [FirstUse](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/FirstUse/Domain/Approval.cs#L10). Compare [GardenCoop](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/GardenCoop/README.md) chapters two and three, then inspect [PulseDesk's AI workflow](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/applications/PulseDesk/Domain/Workloads.cs#L37).

Trace [AddKoan](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/ServiceCollectionExtensions.cs#L62), [activation](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Semantics/SemanticActivationCompiler.cs#L65), [LINQ predicate lowering](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Filtering/LinqFilterCompiler.cs#L7), [tenancy's scope contribution](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Tenancy/Initialization/TenancyModule.cs#L29) and [tenancy with soft deletion](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Tenancy/Koan.Tenancy.Tests/TenantSoftDeleteSpec.cs#L31).

Then read our [Koan analysis](Koan-2.0-design-reference.md). Which benefits come from the Active Record experience? Which come from common enforcement points, module participation and explanatory evidence? Which mechanisms reflect .NET specifically? Account for existing .NET reactive and asynchronous queries when assessing LinqR's advantage.

### 6. Review the actual proposal

Read [Koan for Rust · Founding philosophy](Koan-for-Rust-foundations.md) in full. Treat the syntax as a proposed developer experience. Challenge the philosophy as well as the mechanisms. Preserve a distinction between an important outcome, a preferred spelling and one possible implementation.

## Questions to pressure-test

1. **Feasibility.** Can `#[derive(Entity)]` arrange LinqR participation without duplicate implementations? Can `ticket.save().await?` and `Ticket::needs_attention().watch().await?` work cleanly under Rust's method resolution, coherence, lifetimes, cancellation and async execution? Check LinqR's existing detached `all` and `count` terminals. How should host binding work when two hosts coexist, a future changes tasks or a test has no host?
2. **Desirability.** Read the proposed ticket code as a newcomer. Mark every token that repeats an existing fact and every missing decision that makes the code misleading. Show your preferred version of one entity, rule, job and typed AI call together. Explain where more explicit syntax earns its cost.
3. **Contributor design.** Walk through an independent branch-scope contributor spanning Data, Cache, Storage, Jobs and streaming. Where is each invariant enforced? How does a new adapter establish conformance? Distinguish compile-time evidence, host validation and runtime checks. What should a developer see when composition fails?
4. **Failure modes.** Two tickets exchange eligibility while the count stays constant. A subscriber loses access during an in-flight refresh. The worker restarts after inference but before recording a result. A rule deployment admits 10,000 existing tickets. For each, specify permitted observations, effects, recovery and who makes the decision. Include at least one case in which the framework must refuse.
5. **Strategic opportunity.** Compare this direction with conventional Rust crates, a narrower LinqR host library and a generated application template. Consider adoption, interoperability, editor support, contributor cost and lock-in. Challenge the assumption that AI is driving Rust adoption. Would the value remain if that assumption were false?
6. **Evidence.** Design a small experiment comparing the same first feature and a later rule change across approaches. Hold the correctness and delivery requirements constant. Include human comprehension, agent context read, files touched, compilation, debugging and failures hidden by superficially short code. What result would make you abandon the idea?

## What I want back

Lead with a clear recommendation and confidence level. State what you would keep, change, defer or reject, with reasoning. Include the strongest argument against your own conclusion.

Give me a prioritized list of risks with concrete failure examples and remedies, a short revised application example, and the smallest experiment that would resolve the most important uncertainty. Identify the one strategic opportunity you would pursue first and the capabilities you would deliberately leave out.

Separate observed behavior, inference and proposed design. Cite decisive local paths or symbols. Be candid about missing evidence. I want an independent technical judgment before committing to an implementation.
