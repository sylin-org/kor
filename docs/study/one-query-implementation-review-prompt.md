# Independent review of KoR after Phase B

Please review `8189727` on `main`. Compare it with `c5c90e8`, the checkpoint after R0.1 through R3. Record the commit you actually examine. Keep the two passes separate so our design rationale cannot influence your first impressions.

## Pass 1. Start with the application

Imagine you know Rust and have just added KoR and SQLite to a checklist. Assume ordinary operations should read like your intent. Before opening the design notes or implementation, write the Rust you would try for these tasks.

1. Save a task on first launch and reopen it after a restart. What setup would you expect? Where would you look if the save failed?
2. Add a switch to show completed tasks. Keep the same alphabetical list of titles. Read one page, resume it, then export the list in batches.
3. Fetch tasks `[7, 2, 7, 4]` when 2 is missing. What would you expect back? Now suppose every requested task must exist, or you need to tell the operator which task is missing.
4. Add a contributor that stores a private model. What should the application author have to change? Remove the contributor and run the original application again.

Write your predictions down. Then try the public API using the [README](../../README.md), the [checklist](../../poc/0/checklist/src/lib.rs) and a small independent consumer. Keep your first attempt and first useful compiler or runtime diagnostic. Where did the framework make you learn something you did not need for the task? Which apparent inconvenience actually helped you make a decision?

Save your first impressions before starting Pass 2. Treat each surprise as evidence about cognitive load. A replacement spelling still needs to earn its place.

## Pass 2. Review the implementation

Read [AGENTS.md](../../AGENTS.md), the [eleven founding laws](../../VISION.md#founding-laws), the [capability graph](../architecture/capability-graph.md), the [delivery review](../plans/delivery.md#recurring-architectural-review), [One Query](one-query.md) and your [earlier assessment](one-query-review.md). Use the published LinqR 0.4.3 sources selected by the lockfiles. Distinguish your earlier recommendations from what actually shipped.

Phase A moved conventional model binding out of application startup. Phase B made `all()` and `query(...)` return the same LinqR query. KoR owns the selected source and checks its scope. LinqR owns traversal and prepares pages. Search reopens distinct winners through a mapped lookup.

Trace the decisions that matter most to an independent contributor. Try to disprove our assumptions with small, reproducible cases.

- Follow discovery through the [outside consumer](../../scripts/check_conventions.py) and [Data](../../pillars/kor-data/src/databases.rs). Does a private model work with only the host's adapter? What happens to a model-specific contribution with no owner? What costs remain after removal?
- Follow one [query](../../pillars/kor-data/src/query.rs) through a permit, a local choice, measurement, explanation and a [watch](../../pillars/kor-data/src/watch.rs). Which source actually supplies the answer? Can you remove any KoR machinery while preserving that behavior?
- Exercise [pages](../../pillars/kor-data/src/query/page.rs) with tied sort values and a projection that omits the key. Check navigation from a numbered page, an empty total, a pre-existing window and a restricted sort. Compare the count and the page under concurrent writes. Which claims depend on a provider snapshot?
- Interrupt a [pull](../../pillars/kor-data/src/rows.rs) with a row buffered. Resume in the original scope and in a different host. Check what the caller and observer receive and where traversal stops.
- Trace [lookup](../../pillars/kor-data/src/record/lookup.rs) into [search](../../poc/0/search/src/lib.rs). Remove a winner during inference. Does the next winner still correspond to its ranked text? Does narrowing by key preserve the earlier window?

Use real providers where available. Keep build output disposable and reclaim it. Report what you ran, what you inferred and anything you could not verify. The [recorded evidence](../plans/delivery.md#phase-b-evidence) includes two targeted fault checks. Choose an independent case that would catch something they missed.

## What to send back

Write both passes to `docs/study/one-query-implementation-review.md`. Leave code and existing documentation unchanged. Do not commit or push.

Lead with your verdict on whether KoR should advance. For each material issue, give the smallest reproducer, expected and actual results, evidence in source, who feels the cost and which layer owns the correction. Separate release blockers from preferences. Identify one thing you would remove, if justified, and one opportunity the current plan overlooks. Revisit the four stars and recommend the next dependency to tackle. What can another framework author build once the checklist disappears?
