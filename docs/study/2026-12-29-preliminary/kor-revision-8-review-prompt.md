# Independent review of Revision 8 · Semantic concurrency

Start with ticket 43. A supervisor sees **Login failure after SSO rotation**, priority **9**, in the triage queue. The supervisor can raise its priority but cannot read customer details. A customer corrects the private description. A worker has already drafted a reply from the old text.

**Which of the supervisor's edit, the worker's draft and a full tracked save should still be allowed to commit, and why?** Show the Rust an application author would write first. Let the answer determine whether KoR needs any new mechanism.

## Read in order

1. Read [AGENTS.md](../../../AGENTS.md), the [application walkthrough](../../../README.md), the [founding laws](../../../VISION.md#eight-founding-laws) and the [study index](README.md).
2. Read [Revision 8 findings](kor-revision-8-findings.md), [semantic concurrency under review](../../architecture/decisions.md#semantic-concurrency-under-review) and the [decision ledger](../../architecture/decisions.md#6-revision-8-decision-ledger). Focus on ADRs 003, 004, 006, 010–016 and 018.
3. Challenge the previous [`Observed<View>` proposal](kor-revision-7-review.md#emergent-capability-optimistic-concurrency-on-permitted-views) against the [M0 cases](../../plans/delivery.md#m0-acceptance-cases). The demonstrated ability to return a revision leaves open whether a caller should learn it.
4. Inspect sibling [LinqR](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/README.md) 0.4.0 at `50987378`. Record the actual commit and any relevant drift. Read the implementation before proposing a change. Every layer can evolve. Keep business vocabulary in KoR.

> **Architectural sufficiency.** Every responsibility belongs to the smallest layer capable of fulfilling it. Guarantees arise from types, structure, ownership and composition wherever possible. Every additional mechanism must justify the responsibility it introduces.

## Separate the promises

Use the same visible ticket and the same desired priority 10 throughout. Give a verdict and required evidence for each request.

| Request | Distinguishing history |
| --- | --- |
| “Save the ticket I edited.” | A different field changed after a complete read. |
| “Raise this ticket to 10 if it is in triage at 9 when I act.” | Priority changed from 9 to 8 and back to 9 in separate commits. |
| “Raise it only if its priority has never changed since I looked.” | Compare that history with 9 throughout and with 9 → 8 → 9 inside one transaction. Define which changes count. |
| “Apply the reply prepared from what the customer wrote.” | Only protected input changed. Queue membership and all visible fields are identical. |
| “Give this agent the last available slot.” | A concurrent assignment, a capacity reduction or a new member of a previously empty set changes the answer. |

Include an intervening triage exit, a deletion and recreation under the same key, a scope change and loss of authority. Distinguish targeting the current occupant of a key from acting on the same lifetime. Identify whether the caller ever needs to prove an earlier observation or is simply supplying a condition. A caller may invent an expected value. It must never stand in for authorization.

## Start with what already exists

1. **Try to remove the feature.** Keep `Tracked<T>::save()` and reaction checks on the full revision. Can an ordinary `#[command]` load authoritative state, apply an existing LinqR rule and change only priority in one protected transaction? Show the smallest working expression and the first example it cannot satisfy. Keep `Todo` unchanged. Compare it with a full-revision command and only then consider a narrower mechanism. Give a reason to reject your own preferred design.
2. **Locate the evidence.** Trace [`Rule::matches`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/query/plan_ext.rs#L477), [`needed_fields`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/ir/plan.rs#L1111), [`Permit`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/permit.rs#L319), [row restrictions](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/restricted.rs#L157) and [keyed refresh](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-stream/src/keyed.rs#L437). What can KoR derive safely from a predicate, projection or observed delta? What does it miss about opaque code, history, protected inputs, relationships, time and absence? Can the same named rule serve preview, execution and explanation? Identify where it cannot.
3. **Show the atomic step.** Compare a transaction that checks current state with a conditional write. Trace identity, tenant, lifetime, eligibility, invariant scope, authoritative pre-image, mutation, outbox and commit. Protect reads through commit. A narrow write must preserve the latest private data and never reconstruct an entity from a view. Mandatory guards apply even if the caller omits the predicate. Explain zero affected rows without disclosing hidden facts. If a provider cannot keep the promise, specify a typed refusal.
4. **Preserve the original request.** On contention, preview, submission and retry, identify what stays fixed and what must be read again. Never silently replace the caller's expected 9 with a fresh 8. Show when a retry would duplicate an effect or apply to a replacement record. Address revocation between observation and execution, including queued work.
5. **Test what the caller can learn.** Compare two histories differing only by a private correction. Write out the supervisor's HTTP, MCP and stream observations, including token changes, success or refusal, conflict details and pending deliveries. Can a revision, opaque ETag or stale response disclose that correction? What additional authority, if any, would make that acceptable? Compare plain views with `Observed<View>`. Give a concrete failing case before proposing per-field versions, a new attribute, a second expression language or a policy engine.

## Evidence and handoff

- Run a small real LinqR probe on Rust 1.89.0 and installed stable where available. Run SQLite races with two independent connections and explicit interleavings. Include a stale full save, a concurrent private edit, 9 → 8 → 9, a lost eligibility check, same-key recreation and contention over an empty population or final slot. Record actual outcomes and remaining gaps.
- Deliberately break one check at a time. Show which test catches a stale read before the transaction, refreshing the caller's expectation, replacing unrelated fields or exposing hidden activity. Distinguish code compiled against LinqR, executed experiments, source inspection, simulated KoR behavior and proposals. Cite paths and lines. State precisely what [`with_connection`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-sqlite/src/driver/mod.rs#L286) substitutes for if used.
- Give a ranked recommendation, the smallest ADR and acceptance-case changes, one opportunity beyond the example and one decision worth settling next. Compare costs to application authors, generated code and maintainers. A recommendation to add nothing is welcome if it holds.
- Keep the work architectural. Place disposable probes under an ignored `.tmp/` or `target/` subdirectory in KoR and clean up your own files. Write your review to `docs/study/2026-12-29-preliminary/kor-revision-8-review.md` and link it beside this brief in the [study index](README.md). Leave product code, sibling repositories, existing decisions and prior reviews untouched. No commits or publishing.
