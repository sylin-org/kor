# KoR documentation

KoR is in [Prelude](../VISION.md#prelude). The [current library](../core/kor/README.md) lets you compose modules and run them in a command, an existing application or a service.

[Four stars, one entity operation](architecture/capability-graph.md#four-stars-one-entity-operation) follows a single ticket from an Active Record edit through branch scope, dynamic adapter choice and the Data pipeline to a proposed REST resource. Compare what works today with the [M0.3 trials](plans/delivery.md#composition-in-m03) and [M1 EntityController test](plans/delivery.md#the-entitycontroller-test).

## Write an application

| What do you want to do? | Start here |
| --- | --- |
| Run some work | [Call a Rust function](../core/kor/README.md#run-a-rust-function), [launch an application](../core/kor/README.md#start-an-application) or [use your own runtime](../core/kor/README.md#use-your-own-runtime). |
| Choose what loads | [Choose Cargo contributors](../core/kor/README.md#choose-what-participates), [compose modules](../core/kor/README.md#reuse-a-definition) and [inspect the startup report](../core/kor/README.md#see-what-loaded). |
| Supply an input | [Bind a consumer](../core/kor/README.md#bind-a-consumer), [keep inputs local](../core/kor/README.md#keep-inputs-local) or [resolve settings](../core/kor/README.md#resolve-a-setting). |
| Manage a resource | [Own it for a call or at startup](../core/kor/README.md#own-work-for-a-call-or-at-startup), [share it across tasks](../core/kor/README.md#share-a-resource) or [give a guard to the scope](../core/kor/README.md#let-the-scope-keep-a-guard). |
| React to a change | [Watch a changing answer](../core/kor/README.md#watch-a-changing-answer), [follow your own data](../core/kor/README.md#follow-your-own-data) and [choose who owns the reaction](../core/kor/README.md#who-owns-the-reaction). |
| Keep a service running | [Carry context](../core/kor/README.md#run-work-in-context), [report sustained loss](../core/kor/README.md#report-an-outage-only-when-every-route-fails) and [retry a temporary failure](../core/kor/README.md#retry-a-temporary-failure). |
| Review a decision | [Explain a running app](../core/kor/README.md#explain-what-is-running), [ask about removal](../core/kor/README.md#ask-about-a-change) or [compare rules on one capture](../core/kor/README.md#compare-two-rules-on-one-capture). |
| Stop a service | [Finish cleanup](../core/kor/README.md#let-the-host-finish-cleanup) or [give shutdown a deadline](../core/kor/README.md#give-shutdown-a-deadline). |

The following application stories describe proposed capabilities.

- [Save a Todo and build a support desk](guides/support.md). Follow a ticket from a local save to a live queue. See what happens when a supervisor and a worker both try to take the last slot.
- [Maintain a subscription service](guides/application-experience.md). Change an automatic renewal rule three years later and check that staff can still renew a membership by hand.

## Build a framework on KoR

A contributor can use other frameworks and make the result available to the next author. Start with [what a module author needs](architecture/capability-graph.md#what-a-module-author-needs).

| Question | Start here |
| --- | --- |
| Can a newcomer guess the call and its effects? | [Make intent executable](../VISION.md#make-intent-executable-in-practice) and the [review of F0 through P7](study/2026-12-31-intent/README.md) |
| Can another author extend an async operation? | [Ordinary futures and their limits](study/2026-12-31-intent/async-pipelines.md) and [three ways to keep a finished print](../poc/0/exhibit/README.md) |
| Can someone reuse my result after the app stops? | [Poster](../poc/0/poster/README.md), [Marketing](../poc/0/marketing/README.md) and [Press](../poc/0/press/README.md) |
| Can I add a new kind of field? | [Query the duration of a recording](../poc/0/sound/README.md) |
| How does an application find my crate? | [Direct dependencies and aliases](../core/kor/README.md#choose-what-participates) |
| Can one contributor offer several interfaces? | [Shared state and optional descriptions](../core/kor/README.md#publish-a-contributor) |
| How much do two crates have to agree on? | [Composing independently written capabilities](study/composability.md) |
| Can a third party offer the same experience as a built-in contributor? | [From stored photos to semantic search](study/contributor-sovereignty.md) |
| Does saving an image make it a separate record? | [Identity, ownership and storage](study/value-placement.md) |
| How much should one line of REST publication do? | [Serving a business capability](study/serving.md) |

## Find a decision

The [nine founding laws](../VISION.md#nine-founding-laws) guide the design. The [architecture and decision ledger](architecture/decisions.md#6-revision-8-decision-ledger) records what we've adopted.

[Open decisions, inherited composition](architecture/open-decisions.md) sets requirements for defaults, named resources, scoped placement and optional contributors. Follow the [dependency graph](architecture/capability-graph.md#from-availability-to-an-operation) and the [review through M0.3c](plans/delivery.md#review-before-m04) to see what already works and what needs a new proof.

- [Capability graph](architecture/capability-graph.md). See [how an app hosts modules](architecture/capability-graph.md#app-establishes-the-root-scope) and trace a declaration through selection and first demand to last release.
- [Capability families](architecture/capability-families.md). Follow a uniqueness requirement from Data through a family to an adapter, then see how one provider can have two adapters.
- [Developer sovereignty](architecture/developer-sovereignty.md) explains how application choices interact with defaults and why ADR-003 is deprecated.

## Development sequence

[Working goal](plans/delivery.md#working-goal) · [Recurring architectural review](plans/delivery.md#recurring-architectural-review) · [Author costs after subtraction](study/p8-author-cost.md)

The foundation closed its four waves. [PoC 0](plans/prototype.md#p7-observations-from-the-working-tree) has reached external contributors. [P7.1](plans/prototype.md#p71-results) compared direct calls with [composed futures](architecture/capability-graph.md#compose-one-result-at-a-time). [P7.2](plans/prototype.md#p72-results) checked how two contributors offer defaults without taking the choice away from a caller. [P7.3](plans/prototype.md#p73-results) lets [two hosts](../poc/0/studio/README.md) check that an operation has a writer before opening either catalog. [P8](plans/prototype.md#p8-architectural-review) removed the examples, caught an ambiguous rule binding and separated the PostgreSQL placement tests from SQLite. [M0.1](plans/delivery.md#m01-domain-evidence) separates the domain declaration from persistence and delivery. [M0.2](plans/delivery.md#m02-expression-evidence) checks one predicate on values and queries, binds model rules and projects only permitted fields. [M0.3a](plans/delivery.md#m03a-scope-evidence) lets independent consumers use a [branch declaration](../poc/0/partitions/README.md). [M0.3b](plans/delivery.md#m03b-routing-evidence) selects a store per operation and checks one transaction owner for [grouped edits](../pillars/kor-data/README.md#save-edits-together). [M0.3c](plans/delivery.md#m03c-pipeline-evidence) adds a [branch recycle bin](../poc/0/partitions/README.md#open-the-branchs-recycle-bin) without changing Ticket. [M0.3d](plans/delivery.md#m03d-evidence) removes the direct LinqR dependency from [model declarations](../poc/0/domain/README.md) and returns recycle bin methods to [Archive](../poc/0/archive/README.md). [M0 through M6](plans/delivery.md#what-each-author-should-be-able-to-say) carry the same test into delivery.

[F11.1](plans/foundation.md#f111-verification) lets one constructor declare the inputs shared by several roles. See [how contributors fit together](architecture/capability-graph.md#how-contributors-fit-together) and [what each feature costs](architecture/capability-graph.md#what-each-feature-costs). After the [F12.0 trials](plans/foundation.md#f120-verification) in a [separate command host](../core/kor/tests/extensions/Cargo.toml), [F12.1](plans/foundation.md#f121-verification) lets contributors [combine declarations](../core/kor/README.md#combine-declarations-before-startup) and hosts [review choices before installation](../core/kor/README.md#review-choices-before-installation).

1. [Application foundation, F0 to F12](plans/foundation.md). Progress in [horizontal capability waves](plans/foundation.md#capability-waves). Follow the [F0 dependency graph](plans/f0-root-scope.md#dependency-graph) from an empty host and reusable definitions to independent installations, reconcile nested addressing and scoped async resources, test [demand-driven watches](plans/foundation.md#watch-acceptance-cases), and prove cross-contributor connectors before introducing pillars.
2. [PoC 0](plans/prototype.md). Start with the [direct Rust comparisons](study/p0-direct-rust.md) and [P0 dependency graph](plans/prototype.md#p0-verification). Challenge the foundation with independent frameworks and [compare SQLite and PostgreSQL](plans/prototype.md#p1b--swap-sqlite-and-postgresql). Run the [first shared application](../poc/0/relational/README.md) with either database or both.
3. [Delivery plan](plans/delivery.md). Run the [branch and archive trials](plans/delivery.md#composition-in-m03) alongside the [Data acceptance cases](plans/delivery.md#m0-acceptance-cases). Then [publish operations independently](plans/delivery.md#the-entitycontroller-test) through Web and MCP.

## Check the evidence

[Independent review through M0.3c](study/m03c-specialist-review-prompt.md) walks the local checkpoints from the foundation through the branch recycle bin and asks what to keep, repair or reorder before M0.4.

- [Rust checks](../CONTRIBUTING.md#rust-checks) and [functional milestones](plans/foundation.md#functional-milestones)
- [Host results](plans/f0-root-scope.md#what-the-implementation-proved), [Wave 1A](plans/foundation.md#f61-verification), [Wave 1B](plans/foundation.md#f7-verification), [Wave 1C](plans/foundation.md#f11-verification) and [Wave 1D](plans/foundation.md#f123-verification)
- [F0 through F11 checkpoint and contributor review](study/f11-contributor-review.md) and [F11.1 import changes](../core/kor/README.md#imports-in-f111)
- [F0 through F7 API review](study/2026-12-31-bootstrap/README.md#review-of-f0-through-f7) and [Koan trace and Rust experiments](study/2026-12-31-bootstrap/evidence.md)

[Review the Prelude architecture](study/prelude-architecture-review-prompt.md) and read the [independent Prelude architecture review](study/prelude-architecture-review.md). Draw an independent dependency graph, compare it with F0 through F6 and recommend where to go next.

[Where a watch starts](study/linqr-watch.md) records six probes on two LinqR versions, including how a change can fall between subscription and the first read.

The [preliminary study](study/2026-12-29-preliminary/README.md) preserves earlier designs, compiler experiments and independent reviews. Reviewers sometimes disagree with each other or with a later decision. Use the ledger for the current contract. Source links point to the commits under discussion. Access to those repositories may be required.

[Contribute a counterexample](../CONTRIBUTING.md) · [Report a security concern privately](../SECURITY.md) · [How we use AI](../AI-DECLARATION.md)
