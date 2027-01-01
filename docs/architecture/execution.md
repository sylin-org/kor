# KOR-ADR-021 · Choose execution from the requested guarantees

**Accepted direction.** Extends [ADR-019](contribution.md) and [ADR-020](operations.md) under [laws two, three, six and ten](../../VISION.md#ten-founding-laws). The [mandates](../plans/execution.md) separate this decision from the evidence for individual strategies.

## The operator chose one operation

```rust
Todo::query(|t| t.completed)
    .with(partition("prep_for_cold"))
    .save()
    .with(store("cold_storage"))
    .await?;
```

The operator chose a selection, independent endpoints and create-or-replace. An insert must refuse an occupied key. Neither operation removes originals. The caller left the number of statements, sessions, acknowledgements and commits open. The previous [513-session implementation](../study/scoped-operations/flow.md) made one commit per input and then tested that choice. This decision supersedes that default for composed writes.

Preserve the logical request until the responsible provider can assess it. Give each contributor just the decisions it owns. Data checks scope, eligibility and submitted proposals. The family understands common execution and invariants. An adapter understands native limits. An independent contributor can refine an eligible choice without changing the caller. Use ordinary Rust, LinqR and existing composition before proposing an optimizer or a new Core contract.

## What remains observable

* Success covers every requested input, including the effect of repeated keys in a defined order. Preserve any declared ordering, visibility, membership, authorization, destination rules, retention, revision handling, content ownership and required effects. A faster implementation has to prove equivalent behavior for these obligations.
* A transaction explicitly requests one commit across its participants. Refuse an unsupported combination before doing the affected work. An internal transaction cannot silently relax an invariant to a final-state check. Do not claim atomicity across providers because a destination used one transaction.
* For ordinary composed writes, a failure can leave earlier commits. On an insert conflict at input 34, individual writes could confirm 33, two completed groups of 16 could confirm 32, and a single rolled-back statement could confirm zero. Each refused the conflict. No particular prefix length is promised. Preserve the order of acknowledged groups. Stop on failure and distinguish rollback from uncertainty.
* Only count confirmed effects. A lost reply can cover a whole submitted group. Report the scope of uncertainty as precisely as the provider can establish. Never replay uncertain work or infer identities for removal from a count. A dropped future cannot revoke submitted I/O.
* If the next action depends on the confirmation of an individual write, the author can await that write directly. Preserve those boundaries. Keep [incremental removal](../study/scoped-operations/removal.md) explicit.

## Consequences

A managed query may use native set execution, a bounded stream into native groups, transactional groups or ordinary writes. A provider may decline before execution. An error after submission is an outcome to report. It cannot trigger a speculative retry on another path. Read-ahead must respect producer dependencies and resource bounds. A source may be slow, unbounded or waiting for a downstream effect.

The [original plain SQLite export](../study/scoped-operations/flow.md#what-the-faster-statement-changes) bypassed managed rules. Its different rollback granularity alone would be acceptable. Keep that distinction when evaluating future specializations.
