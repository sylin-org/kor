---
ai-declaration: "1.0"
scope: "KoR:Prelude"
architecture:
  - Gemini 4 Carbon
  - GPT-6.3 Astra
review:
  - AGENTS.md
implementation:
  - Codex
documentation:
  - Gemini 4 Carbon
  - GPT-6.3 Astra
---

# How we use AI in KoR

The maintainers use coding agents to explore designs, review each other's proposals, run small experiments and edit documentation. Maintainers choose the design, review decisions and commits, check license compatibility and take responsibility for what enters the repository.

KoR is in [Prelude](VISION.md#prelude). A successful experiment answers a particular question about that setup. It doesn't establish that a KoR application works end to end. There has been no external human security audit during Prelude.

## Work recorded so far

| Work | Tools named in the project records | What to inspect |
| --- | --- | --- |
| Preliminary study | GPT-6.3 Astra, Gemini 4 Carbon | [Source audits and compiler experiments](docs/study/2026-12-29-preliminary/README.md) covering LinqR 0.4.0, Koi 2.3.3, S² 0.6.2 and .NET Koan 2.0. The reviews include probes on Rust 1.89.0 and 1.100.1. |
| Architecture and planning | Gemini 4 Carbon, GPT-6.3 Astra | [Vision](VISION.md), [historical ADR ledger](docs/architecture/decisions.md#6-revision-8-decision-ledger), [capability study](docs/study/2026-12-29-preliminary/kor-capability-study.md) and [delivery plan](docs/plans/delivery.md). |
| Review and revision | Codex | [Revision 6](docs/study/2026-12-29-preliminary/kor-revision-6-findings.md) tested identity and policy dispatch. [Revision 7](docs/study/2026-12-29-preliminary/kor-revision-7-findings.md) examined managed reads and relationships. [Revision 8](docs/study/2026-12-29-preliminary/kor-revision-8-findings.md) separated synthetic dispatch tests from storage integration. |
| Application and contributor experience | Codex | [Maintenance exercise](docs/guides/application-experience.md), [developer sovereignty](docs/architecture/developer-sovereignty.md), [contributor composition](docs/study/contributor-sovereignty.md), [value placement](docs/study/value-placement.md) and [prototype experiments](docs/plans/prototype.md). |
| Repository and documentation | Gemini 4 Carbon, Codex | Application examples, contributor guidance, security reporting, documentation structure and offline link checks. |
| Portable workspace | Codex | [F0.0](docs/plans/f0-root-scope.md#f00-portable-workspace) established the library, checked a separate consumer on native Rust and WebAssembly and tested the dependency check against a deliberate change. |
| Foundation | Codex | [Composition and typed lookup](core/kor/README.md), [scope and inspection checks](docs/plans/f0-root-scope.md#what-the-implementation-proved) and [declaration tests](core/kor/tests/declarations.rs). |
| Typed settings | Codex | [F2 implementation and evidence](docs/plans/foundation.md#f2--resolve-configuration) cover portable resolution, an optional TOML reader, independent applications and diagnostics. |
| Independent modules | Codex | [F3](docs/plans/foundation.md#f3--compose-independent-modules) connects ordinary Rust functions, records their input choices and checks the [public behavior](core/kor/tests/binding.rs) across nested modules. |
| Application plans | Codex | [F4](docs/plans/foundation.md#f4--publish-an-inspectable-plan) validates fixed choices, checks deferred choices on demand and exposes [capability facts](core/kor/README.md#check-the-application-before-startup) to LinqR. |
| Resource ownership | Codex | [F5](docs/plans/foundation.md#f5--establish-demand-and-ownership) adds call and startup acquisition with [real file-lock tests](core/kor/tests/file_demand.rs) and [release-order checks](core/kor/tests/demand.rs). |
| Concurrent acquisition | Codex | [F6](docs/plans/foundation.md#f6--share-a-resource-safely) adds [shared owners and leases](core/kor/src/shared.rs). [Listener tests](core/kor/tests/shared_listener.rs) and [installation tests](core/kor/tests/shared.rs) cover cancellation, isolation and shutdown. |
| Nested composition | Codex | [F6.1](docs/plans/foundation.md#f61-verification) covers module-local inputs, settings, choices and removal previews. An [independent host](core/kor/tests/regions/tests/composition.rs) exercises the public API across three crates. |
| Scope and host shutdown | Codex | [F7](docs/plans/foundation.md#f7-verification) carries typed facts between tasks, [releases guards with their scope](core/kor/tests/ownership.rs) and gives private contributors a public lifecycle contract. The [independent host](core/kor/tests/regions/tests/lifecycle.rs) checks cancellation, readiness and cleanup with real loopback listeners. |
| Application startup and module roles | Codex | [F0 through F7 API review](docs/study/2026-12-31-bootstrap/README.md#review-of-f0-through-f7), [Koan trace and Rust experiments](docs/study/2026-12-31-bootstrap/evidence.md) and the [F7.1 implementation and tests](docs/plans/foundation.md#f71-verification) for discovery, module roles, inventories and application launch. |
| Live observation | Codex | [F8](docs/plans/foundation.md#f8-verification) uses LinqR to route occurrences and compare answers. The [running scope](core/kor/tests/scoped_watches.rs) owns reactions declared in ordinary functions. [Entry and departure](core/kor/tests/reactions.rs) share one observation. Tests cover initial reads, access changes, interrupted delivery and a [listener in an independent host](core/kor/tests/regions/tests/lifecycle.rs). |
| Recovery and shutdown | Codex | [F9](docs/plans/foundation.md#f9-verification) connects selected dependency edges to [availability](core/kor/tests/availability.rs), adds [explicit time](core/kor/tests/timed.rs) to keyed answers and checks [shared retries](core/kor/tests/recovery.rs) and [shutdown deadlines](core/kor/tests/shutdown.rs) with loopback sockets. |
| Explaining a running app | Codex | [F10](docs/plans/foundation.md#f10-verification) connects [module origins](core/kor/tests/launch/tests/explain.rs), [resource activity](core/kor/tests/resource_evidence.rs) and [selected inputs](core/kor/tests/explain.rs). Tests compare a LinqR prediction with a second app and check socket release while a capture survives. |
| Independent PoC 0 capabilities | Codex | [Entity declarations](poc/0/domain/README.md) and [Media](pillars/kor-media/README.md) run independently. The [prototype plan](docs/plans/prototype.md#p1-data-dependencies) tracks the remaining storage checks. |
| Direct Rust comparisons | Codex | [Two independent commands](poc/0/direct/README.md) test SQLite file persistence and PNG transformations. The [P0 notes](docs/study/p0-direct-rust.md) record which decisions each caller owns. |
| Independent extensions | Codex | [The command host](core/kor/tests/extensions/Cargo.toml) exercises [local declaration assembly and host review](docs/plans/foundation.md#f121-verification) through public contracts. |
| Contributor inputs and diagnostics | Codex | [F11.1](docs/plans/foundation.md#f111-verification) connects [ordinary constructors](core/kor/src/roles.rs) to the binder and records the [independent review](docs/study/f11-contributor-review.md). [External authors](core/kor/tests/regions/tests/roles.rs) exercise two installations through the public API. |
| Host and contributor independence | Codex | [F11](docs/plans/foundation.md#f11-verification) shares the [application lifetime](core/kor/src/compose/lifecycle.rs) across native and embedded hosts. The [subtraction check](scripts/check_subtraction.py) runs an independent [command and service](scripts/subtraction/retained.rs) with progressively fewer dependencies. |
| Retired experiment | Codex | An unpublished Rust prototype explored application composition, Active Record, SQLite and PostgreSQL. Its implementation was removed while the framework foundations were reconsidered. |

## How to assess a claim

Follow the cited source revision and look for the example that could prove the claim wrong. We compare proposals across independent sessions and check technical assumptions against source or a focused experiment. The [ADR ledger](docs/architecture/decisions.md) records past decisions. Check the [current responsibilities](docs/architecture/ownership.md) before reusing an earlier design.

The [Rust checks](CONTRIBUTING.md#rust-checks) cover the current workspace. Future releases will also need compiler diagnostics and conformance checks that deliberately break an implementation. The planned `linqr-conformance` and `kor-conformance` runs and deterministic simulations are separate from model review.

This is a record of how we worked. [Cargo.lock](Cargo.lock) records the resolved packages for `cargo audit`. Agent-assisted commits may carry a `Co-Authored-By` trailer in the Git history.
