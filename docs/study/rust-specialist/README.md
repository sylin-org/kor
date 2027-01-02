# Rust specialist review

[Prompt to send](prompt.md) · [Founding laws](../../../VISION.md#founding-laws) · [Delivery review](../semantic-search/delivery.md) · [Tested patch](winner-delivery.patch) · [Completed review](review.md) · [Realignment and ablation plan](realignment-and-ablation.md) · [One-query review](../one-query-review.md)

The handoff uses a source snapshot based on `677f2f8`, with the law eleven documentation revision. Search is one test of a broader effort. Judge what independent authors can do after the examples disappear. The maintainer wants design advice and observable counterexamples before adopting the delivery prototype.

## Pass one · Form an independent view

Imagine a small Rust application with open tasks, a branch field and records visible to particular users. A second team ships a reusable library. A third team installs a new provider. Their consumers include ordinary developers and agents. Core should stay portable. Use stable Rust with a 1.89 minimum and forbid unsafe code in KoR.

1. A person saves a task. At login the operator can allocate a different database. Another operation copies completed tasks from a partition to a named store. Predict which details each author should choose and what happens if some writes succeed before failure.
2. A separate team wants up to ten open tasks relevant to “Air travel”. A record can become private while the model is busy. A closer record may arrive. Decide what the request promises, which facts need refreshing and who may see a failure. Show the easiest Rust you would expect to work.
3. An image can come from memory, a file or another contributor. A print shop needs a resized proof. Later an independent extension wants to retain it or react to its publication. Explain what a solution with no storage should have to learn.

Write your first impressions and minimal dependency graph. Include one design you would reject and a specific observation that would change your choice. Record these before looking at any answer, including our code. If you consult the laws, record your first Rust before seeing the examples. Continue directly to the second pass.

## Pass two · Inspect the implementation

Paths below are relative to the repository root in `snapshot/`. Read selectively. Follow at least two paths end to end, one outside Data. Prefer a few well-supported findings over coverage by directory.

| Evidence | Question |
| --- | --- |
| [Host](../../../core/kor/src/lib.rs), [assembly](../../../core/kor/src/compose/assembly.rs), [Scope](../../../core/kor/src/scope.rs), [discovery](../../../core/kor-macros/src/discovery.rs) | What can the compiler check? Which choices or errors reach runtime? What is the cost to an independent author? |
| [Allocation](../../../poc/0/allocation/src/lib.rs), [resource names](../../../pillars/kor-data/src/resource.rs), [copy](../../../poc/0/streaming/tests/streaming.rs), [outcomes](../../../pillars/kor-data/src/outcomes.rs) | Where does a choice become binding? Follow replacement, cancellation, partial completion and removal. |
| [Actual app](../../../poc/0/search/app/src/main.rs), [search](../../../poc/0/search/src/lib.rs), [index](../../../poc/0/search/src/index.rs), [lookup](../../../pillars/kor-data/src/record/lookup.rs), [races](../../../poc/0/search/tests/delivery.rs) | Which component needs access to rows, identities, scores, policy and final answers? What does a limit really cost? |
| [Preview](../../../poc/0/previews/src/lib.rs), [Media](../../../pillars/kor-media/src/previews.rs), [poster](../../../poc/0/poster/src/lib.rs), [campaign](../../../poc/0/marketing/src/lib.rs) | Does knowledge transfer? Can another author reuse or replace the middle step without privileged access? |

Then read the [capability graph](../../architecture/capability-graph.md), [contribution](../../architecture/contribution.md), [operations](../../architecture/operations.md), [execution](../../architecture/execution.md), [understanding](../../architecture/understanding.md), [observation](../../architecture/observation.md) and [semantic search](../../architecture/semantic-search.md) as needed. The study folders include earlier diagnoses and obsolete briefs. Use them only after recording your own view. The .NET Koan lineage is a source of experience. Design for Rust.

Finally compare the separate `experiment/winner-delivery.patch` with the baseline. It changes two implementations and two tests in a disposable copy. The [experiment notes](../semantic-search/delivery.md) give the observed results. Try to break both approaches. Is there a defensible simpler contract using the public API already present? Should there be any new API? Look for lost restrictions, excess guarantees, hidden costs and obligations that the ranking contributor cannot delegate.

### What a useful review contains

* A verdict on feasibility and a before-and-after account of your reasoning. Identify the most valuable idea to keep. Include a concrete case where the current design beats your first idea.
* Rank findings by user impact. For each, name the author and expected effect, show source evidence, give a counterexample and compare the smallest viable alternatives. Include a falsifiable acceptance test. Show an application call and enough contributor code to expose real bounds and lifetimes.
* Apply Rust judgment to the boundaries you actually encountered. Consider coherence, associated types, lifetime capture, object safety, `Send`, cancellation across polls, type erasure, macro diagnostics, feature unification and the costs of allocation, compilation and I/O. Distinguish measured costs from suspected ones.
* Consider one unfamiliar contributor of your own choosing. What does it teach us beyond the supplied examples? What can we delete? Which decisions are hard to reverse? Give a short next-experiment list and the questions for the maintainer.

### Optional verification

Inspecting source is sufficient when execution is unavailable. Report the exact commands, toolchain and omissions. If you run anything, use an isolated copy. Work from `snapshot/` with the guidance in [CONTRIBUTING](../../../CONTRIBUTING.md). The snapshot includes manifests and lockfiles. Build dependencies, toolchains and external models are separate. The deterministic default search suite uses local SQLite. Only use disposable provider infrastructure if available.

```sh
python -B scripts/check_docs.py
cargo test --locked -p kor-data --all-features
cargo test --locked --manifest-path poc/0/Cargo.toml -p p6-search
cargo run --locked --manifest-path poc/0/Cargo.toml -p p6-search-app
```

In a second copy, run `git apply --check ../experiment/winner-delivery.patch` and then `git apply ../experiment/winner-delivery.patch` from the copied snapshot root, keeping the archive layout. Repeat the search suite. For a disposable PostgreSQL service with pgvector, the [provider instructions](../../../poc/0/search/README.md#verify-without-a-model) give the additional command. No production credentials or user data are needed.
