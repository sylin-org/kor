# Revision 8 findings · What did the developer depend on?

> Historical evidence. The [sixth-law amendment](../../architecture/developer-sovereignty.md#adr-003-is-deprecated) retired ADR-003 after this review. Its protected-value experiments remain here for context. The [current ledger](../../architecture/decisions.md#6-revision-8-decision-ledger) governs application behavior.

A supervisor sees ticket 43 in triage at priority 9. A customer corrects a private detail while a worker prepares a reply. The database must keep that correction. The worker must discard the draft based on the old description. The queue should stay quiet. Can the supervisor still raise the priority to 10?

The [Revision 7 review](kor-revision-7-review.md) demonstrated a way to attach a storage revision to a permitted view and reject a stale command. That solves one problem and creates another. A supervisor who sees exactly the same three fields can now discover a private edit just by comparing tokens or submitting a conditional command. Whether the supervisor should care about that edit depends on the guarantee the operation actually needs.

The [Revision 8 ledger](../../architecture/decisions.md#6-revision-8-decision-ledger) keeps complete observation checks for tracked saves and reactions. A plain view conveys neither authority to write nor a storage revision. [Semantic concurrency](kor-revision-8-review-prompt.md) is the next investigation. The earlier [Revision 7 record](kor-revision-7-record.md) preserves the prior decisions.

## One declaration and three responsibilities

| When ticket 43 changes | What must happen | Owner |
| --- | --- | --- |
| The customer corrects the description | Preserve the entire record and advance its revision. An edit from an older complete observation must fail. | The data adapter, at commit |
| The ticket still needs attention | No new entry into the queue and no second entry job. Recheck the worker's full observation before applying the old draft. | LinqR membership comparison and the reaction owner |
| The visible selection is identical | No supervisor delta, revision or change hint. | The exposure and its authorized selection |
| A newly authorized priority edit commits | Preserve the current description and draft. A supervisor still watching sees one modified priority. | The managed write and the subscriber's current view |

The [fifth law](../../../VISION.md#seven-founding-laws) argues for one entity declaration. A Todo can implement the ordinary query surface directly. A Ticket may need private generated mappings. An author declares a separate view only when a consumer has a distinct output contract. These responsibilities do not require three maintained schemas or three copies of every row.

**Evidence from the specialist.** The [two-crate probe](kor-revision-7-review.md#smallest-design-we-would-ship) used explicit Rust implementations, real SQLite and LinqR 0.4.0 at `50987378`. For a projection, it composed a scoped, permit-restricted table with `.select(Ticket::from_store_proxy).ask(&question)`. That query omitted protected columns. Complete reads fetched the private data and stamp together. The [torn-read counterexample](kor-revision-7-review.md#2-editable-results-and-native-linqr-execution) paired priority 9 with a later stamp for priority 10 and then overwrote the 10. One consistent snapshot prevents that pairing.

**Decision.** Require the snapshot and inspect the actual SQL. A fixed column prefix or new plan converter still needs a case where existing composition fails. [Checking column use](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/permit.rs#L319) alone does not install the [mandatory row filter](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/restricted.rs#L157). Apply scope and row restrictions before ordering, limits and aggregation. Refuse incomplete editable reads.

## Native execution

The specialist correctly identified that a generic downstream implementation for every receiver `R` fails Rust's orphan rules. Adding another blanket implementation constrained by an `AsyncFamily` marker also risks overlap with [`F: Ready`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec.rs#L242). A reduced pair of blanket implementations produced `E0119` on Rust 1.89.0 and 1.100.1.

**Executed locally.** A smaller experiment used the existing [`QuestionAsync`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec.rs#L158), [`Answer`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec.rs#L213), [`Reporting`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/monitor.rs#L207) and [`Dispatch::new`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec/futures.rs#L20). The two receiver types below are sufficient for the tested paths. These are implementation headers with bounds and bodies omitted.

```rust
impl<T: Queryable, K> Answer<Data<T>, K, Managed> for () { /* ... */ }
impl<T: Queryable, K, M> Answer<Data<T>, K, Managed> for Reporting<M> { /* ... */ }
```

Each implementation delegated to `Dispatch::new`. A `QuestionAsync` implementation for `AllOp<Todo, WholeRow>` supplied a synthetic tracked Todo. On Rust 1.89.0, ordinary `.all()`, `.measure().all()` and `.observe(&mut monitor).all()` delivered the tracked result and the observer saw the item. This checks real LinqR dispatch with a simulated source. It leaves database hydration, other terminals, composition, streams and stability of doc-hidden entry points to integration tests.

Two result boundaries still matter.

- [`distinct()`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/query/source.rs#L511) preserves the output type while switching to projected mode. An untracked Todo from a managed query would save as a new record. A partial Ticket could lose private data. Require a compile-time refusal for projected entity materialization. Keep distinct scalar values, supported tuples and views. A `ProjectedResult` bound is one candidate. Test saved questions and lower-level terminals too.
- [`SeekOp<Out>`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec.rs#L378) drops the mode. Follow the [terminal](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec/terminals.rs#L231) and [seek implementation](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/seek.rs#L599) through cursor construction and decoding. Keep managed paging unavailable until a complete entity and a projection remain distinguishable throughout.

## A stamp cannot vouch for a mutable field

**Executed locally.** In a reduced Rust example, two editable tracked tickets held opaque strings. The release function checked A's stamp and borrowed the field currently in A.

```rust
std::mem::swap(&mut a.description, &mut b.description);
// A still has A's stamp. Its description now came from B.
```

The function returned B's text. No raw accessor on the wrapper was necessary to move it. A release must bind the actual immutable source, field, lifetime, version, scope and purpose under current authority. A trusted read of that field at the expected observation is another option. Check transfers on writes as well, or a save and reload can disguise the substitution. Keep the output of inference protected until separately authorized.

Dropping `Default` from `Pii<T>` helps only with a required field. `Option<Pii<DraftReply>>::default()` is still `None`. A [skipped field](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr-macros/src/derive/struct_derive.rs#L219) can silently erase a stored draft during reconstruction. Preserve protected values through trusted reads, copies and writes. Reject public plaintext callbacks and reusable clearance handles. Fixed destinations for protected writes and readers that return wrapped values are candidates for the adapter.

## Two places where a valid check expires

**Watch delivery.** The specialist tested refusal before a refresh. [Keyed refresh](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-stream/src/keyed.rs#L696) can invoke `ExecAsync` directly, and a [pending refresh](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-stream/src/changes.rs#L127) can outlive a grant. Recheck before the read and before delivery. Discard a pending payload on revocation, terminate on total loss of access and never report fabricated `Exited` changes. On a narrowed grant, recompute the allowed selection or safely reset. Exercise both timing windows.

**Writers sharing a store.** In a separate two-connection SQLite experiment, writer A cached an empty set of contracts. Writer B introduced a capacity rule and an assigned child. A then began an immediate transaction. Its cached answer allowed reducing capacity to zero with one active ticket. Reading the current requirements in that transaction exposed the missing rule. The stale path committed a violation with foreign keys enabled. A foreign key protects the referenced identity, while the capacity check depends on the population.

Require cooperating writers to verify applicable contract versions inside the protected write or behind a migration barrier that excludes stale writers. Names alone miss changed predicates. A `_kor_contracts` table is one option. Only database-enforced constraints cover arbitrary writers outside KoR.

## What a LinqR rule can tell us

**Executed locally against LinqR 0.4.0 at `50987378` on Rust 1.89.0, edition 2024.** This reduced example uses public fields to isolate the question of time.

```rust
use linqr::prelude::*;

#[derive(Queryable)]
struct Ticket { id: u64, triage: bool, priority: u8 }

fn main() {
    let expected = 9u8;
    let eligible = Ticket::rule(|t| t.triage && t.priority == expected);
    let mut row = Ticket { id: 43, triage: true, priority: 9 };
    assert!(eligible.matches(&row).unwrap());
    row.priority = 8;
    assert!(!eligible.matches(&row).unwrap());
    row.priority = 9;
    assert!(eligible.matches(&row).unwrap());
    row.triage = false;
    assert!(!eligible.matches(&row).unwrap());
}
```

The assertions passed. [`Rule::matches`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/query/plan_ext.rs#L477) answered true, false, true, false. It can test whether the current row is eligible at the expected priority. Both observations of 9 produce the same answer. A rule over this row has no evidence of the intervening 8. [`needed_fields`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/ir/plan.rs#L1111) describes plan inputs. It cannot reconstruct intervening commits or the dependencies of arbitrary Rust code.

This experiment used one in-memory value. It establishes neither atomic execution nor permission to edit. The simplest candidate to test is a managed command that reads the current authoritative ticket, checks the original business condition, changes only priority and enforces all mandatory rules in one transaction. If the requirement is continuity since the observation, identify the additional evidence or refuse the guarantee. Changing an expected 9 to a newly observed 8 during a retry would change the request.

## The command to try first

Here is a design sketch for the supervisor's operation. Assume the existing triage rule defines which queue the supervisor manages. The expected priority is a fact supplied by the caller. The permitted operation fixes the target priority at 10.

```rust
#[command]
pub fn escalate(ticket: &mut Ticket, expected: u8) -> Result<()> {
    let eligible = Ticket::rule(|t| t.needs_attention() && t.priority == expected);
    if !eligible.matches(ticket)? {
        return Err(TriageError::NoLongerEligible.into());
    }
    ticket.priority = 10;
    Ok(())
}

escalate::call(id_43, 9).await?;
```

This is illustrative KoR code. The experiment above exercises the LinqR predicate only. A trusted command receives current state inside the transaction. The supervisor receives only an authorized outcome. The host must separately enforce permission to execute this operation, the allowed mutation, scope and all mandatory invariants. Check whether the refusal itself is disclosable.

The call as written targets the current ticket at that key. If keys can be reused, neither argument identifies the lifetime the supervisor saw. A perfectly valid new ticket could have the same key and priority. This is the first counterexample to take to the review. Find the smallest way to carry the missing fact if the business needs it, or refuse that promise. A full revision would also detect the private correction.

## Delivery consequences

Keep the [Milestone 0 sequence](../../plans/delivery.md#m0-acceptance-cases). Construction can proceed independently. Bind concrete policies and exercise native dispatch early. Establish writer compatibility before shared writes. Add a transaction-bound SQLite worker submission when the first protected transaction needs it. The specialist used [`with_connection`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-sqlite/src/driver/mod.rs#L286) in place of that integration. Defer pagination and any new mapping hook until a specific failing case requires them.

Cases 8, 16, 22 and 23 cover revocation, substitution, tracked results and stale writers. They remain planned KoR conformance tests. No KoR runtime or upstream patch is implied by these experiments. The [next review](kor-revision-8-review-prompt.md) should tell us which requests can use ordinary commands and which genuinely require additional evidence.
