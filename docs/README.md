# KoR documentation

Start with the [application story](../README.md) or the [founding laws](../VISION.md#founding-laws). The deliverable is the framework an independent author can reuse.

**Starting a fresh architecture review?** Follow the [two-pass brief](study/2027-01-01-architecture-review/README.md) before opening earlier assessments. The brief describes the checkout before the contributor epic.

## Design

**Architectural north star** · [KOR-ADR-019 · Compose decisions from ordinary Rust](architecture/contribution.md), [KOR-ADR-020 · Compose operations before execution](architecture/operations.md), [KOR-ADR-021 · Choose execution from the requested guarantees](architecture/execution.md) and [KOR-ADR-022 · Make effective decisions understandable and replaceable](architecture/understanding.md). Start here when designing a contributor, a pillar or a new Core mechanism.

- [Who decides?](architecture/ownership.md) traces a request from the author to a native operation. [Developer sovereignty](architecture/developer-sovereignty.md) separates a default from an explicit choice.
- [Capability graph](architecture/capability-graph.md) follows a module from definition through installation, demand and release. [Capability families](architecture/capability-families.md) explain what adapters inherit.
- [Configuration as a composable capability](architecture/configuration.md) explains how a control plane can present another view of the same setting. See the [R3 review](plans/realignment.md#r3-review).
- [Open decisions](architecture/open-decisions.md), [scope and destinations](architecture/scope-and-destinations.md) and [tenancy](architecture/tenancy.md) explain how contributors can change where work happens.
- [Work and outcomes](architecture/work-and-outcomes.md) covers transactions, scope, failure and cleanup. [KOR-ADR-023](architecture/observation.md) assigns observation to interested contributors.
- [Support walkthrough](guides/support.md) and [application experience](guides/application-experience.md) follow one application as it grows.

## Plans and verification

Start with the [realignment waves](plans/realignment.md). The [Rust specialist brief](study/rust-specialist/README.md), [prompt](study/rust-specialist/prompt.md), [two-pass review](study/rust-specialist/review.md) and [original proposal](study/rust-specialist/realignment-and-ablation.md) record the evidence at `677f2f8`.

[Semantic search](architecture/semantic-search.md) ranks an authorized selection from an independent crate. The [study](study/semantic-search/README.md) follows the [mandates](plans/semantic-search.md) through delivery, reuse, vector storage and durable maintenance.

The [observation study](study/observation/README.md) follows the [mandates](plans/observation.md) from installation through login to a confirmed or uncertain effect.

[Three author tasks](plans/understanding.md) test whether another author can explain an operation, add semantic search and change an established business rule.

The [provider execution review](study/provider-execution/README.md) follows the [execution mandates](plans/execution.md) from a composed write to native statements, transaction boundaries and recovery after a lost acknowledgement.

The [contributor epic](plans/contributors.md) records the first implementation and its limits. The [scoped operations study](study/scoped-operations/README.md) follows the [implementation mandates](plans/operations.md) through Data, Media and Storage, with provider results, failure cases and remaining costs.

[Foundation](plans/foundation.md) starts with [one host](plans/f0-root-scope.md). The [prototype](plans/prototype.md) asks how far independent frameworks can compose. The [delivery plan](plans/delivery.md) lists the remaining questions and the [recurring review](plans/delivery.md#recurring-architectural-review). A milestone records an experiment. A past result alone cannot establish the current build status.

[Engineering and checks](../CONTRIBUTING.md) · [Security reporting](../SECURITY.md) · [AI disclosure](../AI-DECLARATION.md)

[One query, with or without a predicate](study/one-query.md) shows the same operations after `Todo::all()` and `Todo::query(…)`. It records Phase A’s [standalone startup check](../scripts/check_conventions.py) and Phase B delivery on LinqR 0.4.3. The [independent review](study/one-query-review.md) records Pass 1 and Pass 2 findings on `R0.1` through `R3` and query unification. The [implementation review brief](study/one-query-implementation-review-prompt.md) asks a fresh reader to try the application before examining the code.

## Research and history

Use a study to answer a specific question about what was tried. Earlier recommendations, interview snippets and ADR statuses belong to their original checkpoints. The pre-review plans are available locally with `git show 2cbbd8b:docs/plans/delivery.md` and the corresponding paths for Foundation and Prototype.

- [Contribution and reuse](study/composability.md), [contributor sovereignty](study/contributor-sovereignty.md), [value placement](study/value-placement.md) and [serving](study/serving.md)
- [Bootstrap](study/2026-12-31-bootstrap/README.md), [LinqR watches](study/linqr-watch.md), [F11 review](study/f11-contributor-review.md) and [foundation review](study/prelude-architecture-review.md)
- [Direct Rust](study/p0-direct-rust.md), [first-use cost](study/2026-12-31-intent/README.md) and [prototype cost comparison](study/p8-author-cost.md)
- [First impressions](study/2026-12-31-blind-api/README.md) and [follow-up interviews](study/2026-12-31-blind-api/second-pass.md)
- [Preliminary research and earlier ADRs](study/2026-12-29-preliminary/README.md), [historical ADR ledger](architecture/decisions.md) and [specialist evidence at M0.3c](study/m03c-specialist-review.md)
