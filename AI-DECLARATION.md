---
ai-declaration: "1.0"
scope: "KoR:Prelude"
architecture:
  - Gemini 4 Carbon
  - GPT-6.3 Astra
review:
  - AGENTS.md
documentation:
  - Gemini 4 Carbon
  - GPT-6.3 Astra
---

# How we use AI in KoR

The maintainers use coding agents to explore designs, review each other's proposals, run small experiments and edit documentation. Maintainers choose the design, review decisions and commits, check license compatibility and take responsibility for what enters the repository.

KoR is at the [design stage](VISION.md#prelude). Some studies include compiler or SQLite experiments. A successful experiment answers a particular question about that setup. It doesn't establish that a KoR application works end to end. There has been no external human security audit during Prelude.

## Work recorded so far

| Work | Tools named in the project records | What to inspect |
| --- | --- | --- |
| Preliminary study | GPT-6.3 Astra, Gemini 4 Carbon | [Source audits and compiler experiments](docs/study/2026-12-29-preliminary/README.md) covering LinqR 0.4.0, Koi 2.3.3, S² 0.6.2 and .NET Koan 2.0. The reviews include probes on Rust 1.89.0 and 1.100.1. |
| Architecture and planning | Gemini 4 Carbon, GPT-6.3 Astra | [Vision](VISION.md), [decision ledger](docs/architecture/decisions.md#6-revision-8-decision-ledger), [capability study](docs/study/2026-12-29-preliminary/kor-capability-study.md) and [delivery plan](docs/plans/delivery.md). |
| Review and revision | Codex | [Revision 6](docs/study/2026-12-29-preliminary/kor-revision-6-findings.md) tested identity and policy dispatch. [Revision 7](docs/study/2026-12-29-preliminary/kor-revision-7-findings.md) examined managed reads and relationships. [Revision 8](docs/study/2026-12-29-preliminary/kor-revision-8-findings.md) separated synthetic dispatch tests from storage integration. |
| Application and contributor experience | Codex | [Maintenance exercise](docs/guides/application-experience.md), [developer sovereignty](docs/architecture/developer-sovereignty.md), [contributor composition](docs/study/contributor-sovereignty.md), [value placement](docs/study/value-placement.md) and [prototype experiments](docs/plans/prototype.md). |
| Repository and documentation | Gemini 4 Carbon, Codex | Application examples, contributor guidance, security reporting, documentation structure and offline link checks. |

## How to assess a claim

Follow the cited source revision and look for the example that could prove the claim wrong. We compare proposals across independent sessions and check technical assumptions against source or a focused experiment. The [decision ledger](docs/architecture/decisions.md) records the choices we adopted. An independent review can still argue for a different answer.

For future releases, [verification](CONTRIBUTING.md#checks-for-future-rust-changes) includes tests, compiler diagnostics and conformance checks that deliberately break an implementation. The planned `linqr-conformance` and `kor-conformance` runs and deterministic simulations are separate from model review.

This is a record of how we worked. Once the workspace exists, `Cargo.lock` and `cargo audit` will cover dependencies. Agent-assisted commits may carry a `Co-Authored-By` trailer in the Git history.
