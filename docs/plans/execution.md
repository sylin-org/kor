# Provider-selected execution

[ADR-021](../architecture/execution.md) · [Prior operation study](../study/scoped-operations/README.md) · [Milestone review](delivery.md#recurring-architectural-review)

## Mandates

See the [implementation evidence and remaining limits](../study/provider-execution/README.md) for the first evaluation.

| Explore | Test | Implement |
|---|---|---|
| Identify the decisions in a composed save, insert, explicit transaction and confirmation-dependent loop. | A conflict, a validation refusal and a late read error may leave different confirmed counts. Inspect native data. | Keep the original call. Make confirmed work, known refusal and uncertainty actionable. Refuse unsupported explicit guarantees. |
| Ask the destination about the managed selection and its constraints before pulling rows. | Selecting a strategy must leave dormant stores unopened. Recheck required placement, changed defaults and authorization. | Preserve the logical question. Use ordinary checked proposals and a provider-owned opt-in. Keep independent producers live when their next item depends on the previous write. |
| Compare direct native pushdown, managed native groups, bounded transactions and ordinary writes. | Count statements, sessions, commits, outstanding records and bytes under backpressure. Check keys, revisions, duplicate inputs, scoped rows, policy, auxiliary work, membership and parent limits. | Specialize only eligible shapes. Keep a working fallback for an unchanged provider. Never collect an entire query to obtain a group. |
| Try an independent contribution using current public composition. | Compare the same call with and without it. Show that it cannot enlarge a provider limit or bypass a refusal. | Demonstrate a useful change of execution outside either endpoint. Justify each new public name. |
| Challenge partial failure and recovery. | Cancel during read and commit. Lose an acknowledgement for a group. Break accounting or eligibility in a disposable copy. Check native state independently. | Stop after failure, expose the range at risk, preserve confirmed work and leave source removal explicit. |
| Review cost and subtraction. | Reproduce on real providers and the minimum compiler. Compare against `6ceb05d` with the same payload. | Link observations, limitations, deferred candidates and the smallest remaining gap. Follow the [engineering checks](../../CONTRIBUTING.md#rust-checks). |

A faster benchmark earns no exemption from a chosen guarantee. A regression test for an earlier implementation choice needs an identifiable author requirement before it can exclude an alternative.
