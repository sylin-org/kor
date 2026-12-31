# Where a watch starts

[Capability graph](../architecture/capability-graph.md) · [Foundation acceptance cases](../plans/foundation.md#watch-acceptance-cases)

The LinqR implementor exercised six focused Rust probes against [0.4.0](https://github.com/sylin-org/LinqR/tree/50987378027fc9f9a2c9c3369c6a391656bdfc83) and the [0.4.1 development checkout](https://github.com/sylin-org/LinqR/tree/2f93f7b0bbbe509c491b3c59e177bca6d7afea76). All twelve runs passed, including a test that reproduced a lost signal. The temporary harness used a small host to test ownership and was removed. These observations cover LinqR primitives. The KoR API is still a proposal and its acceptance tests remain to be written.

## What the probes established

| Probe | Observation | Consequence for KoR |
| --- | --- | --- |
| Declaration and refinement | `Ticket::rule(\|t\| !t.resolved)` produced a reusable rule. `open.query(\|t\| t.critical)` refined it without changing the parent. | Use LinqR's rule composition for nested watches. Keep source acquisition out of the declaration. |
| Registration ownership | A host retained demand while listeners remained. Dropping a returned registration immediately removed that listener. | At `when` the [current scope](../architecture/capability-graph.md#who-owns-a-reaction) retains both branches until it ends. The explicit `.on(...)` and `.subscribe(...)` forms give the caller the handle. |
| Occurrences and batches | Two equal routed events both survived. A batch replacing one key at capacity one fit. A same-key entry and exit canceled. | Choose occurrence delivery or net state comparison according to the source contract. |
| Projections and a late join | An edit changed one listener's answer while another stayed silent. Both advanced their revisions. A new listener established its own baseline. | Share compatible acquisition. Keep each subscriber's comparison and starting boundary independent. |
| Refresh during a read | Three signals during a pending read produced one follow-up read. | A refresh follows current state. Require an ordered source for every intermediate change. |
| Initial subscription | The first read could start before the signal stream was first polled. A stream that registered on first poll missed a change. | Establish observation before reading or obtain a snapshot with a replayable cursor. |

## The startup race

1. The owner registers interest. The source has value A.
2. Start a read of A and suspend the read before it returns.
3. Change the source to B and issue the only invalidation.
4. Finish the read of A. Keep the source quiet.

With a receiver attached before step 2, the pending signal causes a refresh and the answer converges to B. A receiver attached only when the signal stream is polled can remain stuck on A. Reproduce both orders with a barrier. A test that issues another change after step 4 can hide the bug. If B was already visible in the first snapshot, it belongs to the baseline. No entry handler should fire for it.

This is an acquisition contract for the source and host. LinqR's [`KeyedView::follow`](https://github.com/sylin-org/LinqR/blob/2f93f7b0bbbe509c491b3c59e177bca6d7afea76/adapters/linqr-stream/src/keyed.rs#L629-L642) explicitly asks the caller to subscribe first. A cursor gap or buffer overflow needs a declared recovery path.

## Division of work

Keep `Ticket::watch(predicate)` and its handler registration on the KoR side. LinqR's [query `.when(condition, filter)`](https://github.com/sylin-org/LinqR/blob/2f93f7b0bbbe509c491b3c59e177bca6d7afea76/core/linqr/src/query/source.rs#L473-L481) already means conditional filtering. Keeping a distinct watch receiver preserves that meaning. [F8](../plans/foundation.md#f8-verification) now exercises all three ownership paths with LinqR 0.4.1. A module installs a listener, a standalone caller keeps the returned handle and both receive registration errors.

Use LinqR's [shared observation test](https://github.com/sylin-org/LinqR/blob/2f93f7b0bbbe509c491b3c59e177bca6d7afea76/integration/tests/keyed_changes.rs#L1430), [two projections of one edit](https://github.com/sylin-org/LinqR/blob/2f93f7b0bbbe509c491b3c59e177bca6d7afea76/integration/tests/keyed_changes.rs#L1645), [atomic advancement](https://github.com/sylin-org/LinqR/blob/2f93f7b0bbbe509c491b3c59e177bca6d7afea76/adapters/linqr-stream/src/keyed.rs#L480) and [delivery example](https://github.com/sylin-org/LinqR/blob/2f93f7b0bbbe509c491b3c59e177bca6d7afea76/examples/review_queue/src/delivery.rs#L1-L22) as references for F8.

One possible upstream improvement is a typed selection that applies identical projection and membership semantics to snapshots and edits without constructing a wire query. Look for duplication in two independent consumers before proposing that API. The existing primitives suffice to start the foundation work.
