# Independent review of KoR through M0.3c

Welcome back. We paused development before M0.4. Please tell us whether we are building the right meta-framework, whether its current promises hold and what you would instruct the implementor to do next. You have standing to challenge every layer, including our plan, prior reviews and the division of work with LinqR.

Review the **local KoR checkout**. The implementation checkpoint is `d235c6ab83a0c6a9e920eb33302c206cd6c646bb`. Confirm it with `git show -s d235c6a`, record your actual HEAD and inspect any intervening changes. GitHub may be behind. If you cannot see this checkpoint, flag that before judging the implementation.

Read [AGENTS.md](../../AGENTS.md). Save your independent findings in `docs/study/m03c-specialist-review.md`. Write a short provisional verdict after the first pass and update the report after each subsequent pass. If interrupted, leave the next unanswered question and a source or command to resume from. Return a concise verdict to Leo in chat. Leave implementation, dependency versions, plans and Git history unchanged. Keep the development goal paused.

## 1. Start with the authors and draw your own graph

Read the [application story](../../README.md), [eight founding laws](../../VISION.md#eight-founding-laws), [capability graph](../architecture/capability-graph.md), [working goal and review discipline](../plans/delivery.md#working-goal) and [decision ledger](../architecture/decisions.md#6-revision-8-decision-ledger). Treat proposals, adopted decisions, compiled examples, test results and production readiness as distinct claims.

KoR should let independent Rust authors build capabilities that other authors can combine without prior coordination. Our test is recursive. Poster can be an application of Media, AI and Storage while supplying a capability to Marketing. An application can itself be a module. Someone building a bot, feed processor or ETL tool should be able to use the same foundation without taking Data, a server or even a running host for a pure operation.

Before reading our conclusions, write the smallest Rust you would expect to use as a first-time application author and as an outside contributor. Try saving a Todo, adding an outside rule, changing a destination, watching a condition and composing two contributors. Which words express intent? What should the author never have to learn? Then draw the minimum dependency graph you would build. Separate development prerequisites from runtime dependencies and optional cooperation.

Use the laws against each other. Where does a default overrule an explicit choice? Where does an ordinary Rust type or function already do enough? Where can a more permissive path bypass a guarantee the application selected? Which work starts before demand or outlives its owner? Explain the first place our graph differs from yours, including any capability you would remove.

## 2. Reconstruct what we built

Use this as a reading map. Verify claims in public consumers and source. Sample settled areas and spend the most time on the boundaries that could change the next decision.

| Checkpoint | What changed | Where to challenge it |
| --- | --- | --- |
| F0–F11.1, `f311e01` and `852d9fa` | App owns a root scope. Modules carry declarations, configuration, offers and requirements. Demand drives acquisition, shared use, execution, watches, recovery and shutdown. Startup and explanation expose what the host selected. Multiple roles can share constructor inputs. | [Foundation epic](../plans/foundation.md), [public Core guide](../../core/kor/README.md), [earlier review](f11-contributor-review.md). Trace one operation through cancellation, reuse in a second host and removal. Distinguish what Cargo compiled, what was installed, what is available and what a caller requested. |
| F12.0–F12.3, through `ec349d5` | External authors exposed gaps in composition. Contributors can assemble local declarations and a host can review choices before installation. A second host and removal tests challenge the result. | [Independent crates](../../core/kor/tests/extensions/Cargo.toml) and [Wave 1D](../plans/foundation.md#f120-verification). Does a first-party pillar enjoy any privilege unavailable to the third author? |
| P0–P3 | Direct Rust baselines, host-free Media, managed Data, SQL and document families, uniqueness, restricted queries, capacity, durable work, offline moves, immutable storage, field placement and recovery. | [Prototype evidence](../plans/prototype.md), [families](../architecture/capability-families.md). Which behavior is repeated in drivers? Where do SQL or storage assumptions leak into Data? What fails after interruption or a stale writer restarts? |
| P4–P6 | Artwork ownership, named destinations, one decode used twice, preview work, live answers, separate vector search and local inference. | [P4 onward](../plans/prototype.md#p4-ownership-evidence). Trace one value, its bytes, metadata and authority. Distinguish a sample of current state from an occurrence or durable obligation. Identify the limits of the inference and search evidence. |
| P7–P8, through `fda8241` | [Poster](../../poc/0/poster/src/lib.rs) supplies [Marketing](../../poc/0/marketing/src/lib.rs). We compared async composition, caller choices and contributor preferences, startup writer checks, then removed examples and injected faults. The eighth law and [recurring review](../plans/delivery.md#recurring-architectural-review) came from this work. | Repeat the [author cost comparison](p8-author-cost.md). Count dependencies, imports, registration, recovery and navigation. Give us a shorter valid Rust expression if it preserves the same meaning. What survives removing the whole example? |
| M0.1–M0.2, `5dc1bac` and `b06f808` | Generated and explicit keys, ordinary domain methods, protection hints, inherent rules on values and proxies, model invariants and projections over optional fields. | [Domain](../plans/delivery.md#m01-domain-evidence), [expression](../plans/delivery.md#m02-expression-evidence) and [developer sovereignty](../architecture/developer-sovereignty.md). Separate persisted, queryable, permitted and disclosed state. Follow generic and direct calls across crate boundaries. |
| M0.3a–b, `ff480a4`, `9a79ec4` and `9a00874` | Outside [Branches](../../poc/0/branches/src/lib.rs) supplies keys to independent consumers. Data selects a store per operation. A tracked edit retains the actual binding. Grouped edits need one transaction owner. | [Branch and routing consumers](../../poc/0/partitions/README.md). Try identical keys and revisions in two branches and two databases. Change the route between construction and polling, during a watch and before a save. Can a default or alias select the wrong owner? |
| M0.3c, `d235c6a` | An [outside Archive module](../../poc/0/archive/src/lib.rs) supplies independent inspection and restoration decisions. Data composes membership with scope and permits. Both SQL adapters inherit the family implementation. | Read [the external proof](../../poc/0/partitions/tests/archive.rs), [capacity cases](../../poc/0/partitions/tests/archive_capacity.rs) and [two watches](../../poc/0/live/tests/archive.rs) before [our conclusions](../plans/delivery.md#m03c-pipeline-evidence). Is Archive a genuine contributor? Which parts of its vocabulary and mechanics have we hardcoded too far down? |

**LinqR boundary.** KoR pins published 0.4.1. LinqR supplies expressions, questions, compilation and event filtering. KoR owns the database families and drivers. A count has a scalar terminal demand and no ordinary projected output list. The implementor and we also tried explicit declared policies and configurable macro paths in a disposable build. Distinguish those trials from the pinned dependency. Tell us which temporary KoR code can go away, the evidence needed to remove it, and which request, if any, belongs upstream. Leave the dependency unchanged.

For the original motivation, see [LinqR, Koi and S²](2026-12-29-preliminary/LinqR-Koi-S2-architecture.md), [Koan](2026-12-29-preliminary/Koan-2.0-design-reference.md), [composability](composability.md) and [serving](serving.md). Check sibling sources when a comparison affects your recommendation. The four stars are Entity with dynamic adapter choice, the scope contributor, the Data pipeline and the EntityController experience. Web and MCP publication are still design work.

## 3. Try to disprove the strongest claims

Trace calls from the application through [Data](../../pillars/kor-data/src/record.rs), [read lowering](../../pillars/kor-data/src/provider/managed.rs), [SQL execution](../../families/kor-data-relational/src/execute.rs), [writes](../../families/kor-data-relational/src/write.rs) and [related writers](../../families/kor-data-relational/src/limit.rs). Pick your own counterexample as well.

- Put another branch, a retained row and a private row ahead of the first allowed result. Compare lookup, split batches, projections, counts, windows and watches. Does opening the bin relax exactly one condition? Do hidden live assignments still consume capacity?
- Compare detached creation, tracked save, upsert, grouped edits, archive and restore. Try a dirty observation, stale revision after a round trip, a changed grant, a competing last slot and a failure during commit. Can an observation or effect escape a rollback? Who supplies write authority when a read permit exists?
- Retain only the parent, then only the child. Mount the other writer alone. Can a binary built before retention still accept a relationship it should refuse? Distinguish checking the bytes of a contract from actually exercising an older binary. What would a compatible deployment need?
- Remove Archive and Branches. Repeat a plain Todo operation and try reopening the existing tables. Check the limits for content, durable work, document stores and migrations. If another contributor wanted scheduling or legal retention, what would they have to change in Data? Resist designing a generic engine unless a second consumer demands it.
- Compare current evidence with [all 25 M0 cases](../plans/delivery.md#m0-acceptance-cases). Group them as proven, partial, planned or contradicted. Flag a later dependency separately from a defect in a promise already made.

Run the highest-value independent checks available. Use a single fresh absolute target under the repository’s `target/` for this review, with incremental compilation and dev and test debug info off. Follow [the local verification rules](../../AGENTS.md). Clean up only your own output. Use real providers and disposable data. Record commands, versions, observations and unrun cases. Here are starting points from the repo root.

```sh
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p1-partitions --no-default-features --features sqlite
python -B scripts/check_postgres.py cargo test --frozen --manifest-path poc/0/Cargo.toml -p p1-partitions -p p6-live --all-features --test archive --test archive_capacity --test assembly
python -B scripts/check_prototype.py --mutate --postgres --mongodb
```

The last command is the longer subtraction and fault suite. Our initial full run covered 34 mutations. We changed the relationship contract during that run and repeated all four archive faults on a fresh copy. A single full run against the final checkpoint would add evidence. If time is limited, prioritize one new counterexample and save the verdict before expanding coverage.

## 4. Give us a decision and instructions

Start your report with **proceed to M0.4**, **repair first** or **reorder the graph**, and explain the decisive evidence. Include the strongest case against your recommendation.

1. Show where the implementation aligns with the eight laws and the graph. Rank the most consequential deviations. For each finding give confidence, source locations, a reproducer or falsifiable scenario, the affected author and the smallest responsible owner.
2. Name what to keep, simplify, delete or defer. Include one piece of machinery you tried to remove and what happened. Give one strategic opportunity we missed outside the ticket or artwork examples.
3. Give the implementing agent a short, ordered brief for the next checkpoint. State the author’s intended sentence, the dependency it needs, the first failing outside test, the smallest change, subtraction and regression checks, and a stopping condition. Say what to leave alone. Separate instructions for KoR from any message to the LinqR implementor.
4. Reserve questions for Leo for genuine product or architectural tradeoffs. Offer a recommendation for each. Do not implement the next milestone.
