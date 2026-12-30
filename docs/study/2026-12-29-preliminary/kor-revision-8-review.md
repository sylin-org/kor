# Independent review of Revision 8: semantic concurrency

Semantic concurrency does **not** need to exist as a separate framework capability in KoR. Add zero new attributes, zero per-field version columns, zero partial-save verbs, and zero revision-bearing views. We formally withdraw our Revision 7 [`Observed<View>` proposal](kor-revision-7-review.md#emergent-capability-optimistic-concurrency-on-permitted-views).

Every runtime and compiler check below ran against sibling [LinqR 0.4.0](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/README.md) at commit `50987378027fc9f9a2c9c3369c6a391656bdfc83` (clean working tree, zero drift) on `rustc 1.89.0` and `rustc 1.100.1` using bundled SQLite `3.53.1` (`rusqlite 0.43.0`, [`linqr-sqlite`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-sqlite/src/lib.rs)), [`linqr-stream`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-stream/src/keyed.rs), and [`linqr-wire`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/src/lib.rs). Claims are marked `[compiled]`, `[executed]`, `[source-inspected]`, `[simulated KoR behavior]`, or `[proposed]`. In our two-connection SQLite WAL harness (`probe_r8`), [`SqliteDriver::with_connection`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-sqlite/src/driver/mod.rs#L286-L292) executing explicit `BEGIN IMMEDIATE` / `COMMIT` / `ROLLBACK` substituted for the planned M0.4 `driver.immediate(|tx| ...)` worker operation.

[Review brief](kor-revision-8-review-prompt.md) · [Revision 8 constitution](../../architecture/decisions.md#semantic-concurrency-under-review) · [Revision 8 findings](kor-revision-8-findings.md) · [Delivery plan](../../plans/delivery.md#m0-acceptance-cases) · [Revision 7 review](kor-revision-7-review.md)

## Verdict and the Rust an author writes

On ticket `#43` (`"Login failure after SSO rotation"`, `Stage::Triage`, `priority = 9`), after a customer corrects only `description: Pii<String>` (advancing the stored revision from `R` to `R1`):

1. **The supervisor's priority escalation (`9 -> 10`) commits (`R1 -> R2`).** The supervisor never observed `description` and holds no permission to read it. Their business operation depends on current authority, active tenant scope, live ticket `#43`, current triage eligibility at priority `9`, and final-state invariants.
2. **The worker's AI draft from `R` fails (`StaleRevision`).** `DraftReply` is a causal derivative of `description` at `R`. Because `Pii<String>` is excluded from `Ticket::schema()`, no `LinqR` predicate over queryable columns can detect that `"Customer SSN 111"` changed to `"Customer SSN 222"`. Full-revision revalidation at `R` is mandatory (`KOR-ADR-015`).
3. **A full `Tracked<Ticket>::save()` from `R` fails (`StaleRevision`).** `Tracked<Ticket>` carries the complete record observed at `R` (including stale `description`), and its authorized holder observed the whole record (`KOR-ADR-004`).

The application author keeps `Todo` unchanged and writes an ordinary synchronous `#[command]` reusing `Ticket::needs_attention` `[proposed KoR surface, compiled and executed command body]`:

```rust
#[command]
pub fn escalate(ticket: &mut Ticket, expected_priority: u8) -> Result<()> {
    if !ticket.needs_attention() || ticket.priority != expected_priority {
        return Err(TriageError::NoLongerEligible.into());
    }
    ticket.priority = 10;
    Ok(())
}

// Direct in-memory unit test:
escalate(&mut ticket, 9)?;

// Managed atomic execution, dry-run preview, or durable background submission:
escalate::call(id_43, 9).await?;
escalate::preview(id_43, 9).await?;
escalate::submit(id_43, 9).await?;
```

Notice that calling `ticket.needs_attention()` directly on `&mut Ticket` avoids allocating a `PlanArena` inside the command body on every invocation while reusing the exact same method that `#[entity] impl Ticket` lowers onto `TicketProxy` for queries, views, streams, and reactions.

### Why we withdraw `Observed<View>`, and one reason to challenge plain commands

- **Why `Observed<View>` fails (`KOR-ADR-016`).** Attaching `__kor_rev` (or an opaque `ETag` derived from `__kor_rev`) to `AttentionItem` leaks private customer activity across two paths `[executed]`: polling `AttentionItem` reveals `rev: R` vs `rev: R3` on identical `(id, subject, priority)` payloads, and submitting `call_at(id_43, R, 10)` fails with `StaleRevision` when `priority` is still `9`, proving to an unauthorized caller that a hidden column changed.
- **Strongest argument against plain `escalate::call(id_43, 9)` (and why we accept its boundary).** `escalate::call(key, 9)` checks **current state at `key`**. It cannot distinguish (a) a reusable natural key (`WorkItem("T-43")` or `Country("BR")`) that was hard-deleted and recreated at `priority == 9`, or (b) a priority that moved `9 -> 8 -> 9` across two separate commits `[executed]`. Under the fifth founding law, neither edge case justifies hidden framework machinery: conventional UUIDv7 keys allocate a fresh ID per record lifetime, reusable-key domains that care about enrollment lifetime can include an explicit queryable `generation` or `created_at` field in their predicate, and regulated workflows requiring historical non-interference can query committed history explicitly via [`linqr_sqlite::HistoryTable`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-sqlite/src/history.rs#L30-L36).

## Separating the five concurrency promises

All five scenarios below use ticket `#43` visible in triage at priority `9`, target priority `10`, and tenant `"acme"`. A caller may invent `expected_priority = 9`; supplying an expected value never substitutes for `CallerAuthority`, mandatory row `Scope`, `Permit` visibility, transition checks, or `#[must]` invariants.

| Request | Distinguishing history | Verdict | Authoritative evidence & owner |
| --- | --- | --- | --- |
| **1. "Save the ticket I edited."** | `description` or `subject` changed after a complete read (`R -> R1`). | **Refuse** (`Conflict::Stale` if visible under current read `Permit`; `Conflict::Unavailable` if hidden). | Complete observation stamp `(id, route, scope, __kor_rev == R)` in `Tracked<Ticket>`, checked atomically by `Tracked<T>::save()` (`KOR-ADR-004`) `[executed]`. |
| **2. "Raise this ticket to 10 if it is in triage at 9 when I act."** | `description` changed (`R -> R1`), or `priority` moved `9 -> 8 -> 9` in separate commits while in `Triage`. | **Commit** (`priority = 10`, preserving latest `description` and `draft`). | Current authoritative row read inside `BEGIN IMMEDIATE` / locked transaction satisfies active `CallerAuthority`, tenant `Scope`, `!__kor_deleted`, caller row `Permit`, and `ticket.needs_attention() && ticket.priority == 9` (`KOR-ADR-011`) `[executed]`. |
| **3. "Raise it only if its priority has never changed since I looked."** | `9` throughout (including intra-tx `9 -> 8 -> 9` that never committed `8`) **commits**; separate commits `9 -> 8` then `8 -> 9` **refuses**. | **Refuse promise on current row alone**; require explicit committed history anchor `(since_rev)` if promised. | Uncommitted intra-tx `9 -> 8 -> 9` never enters committed history (`KOR-ADR-014`). Detecting committed `9 -> 8 -> 9` without rejecting private `description` edits requires querying committed history (`HistoryTable::query(\|h\| h.ticket_id == id && h.rev > since_rev).every(\|h\| h.priority == 9)`) `[executed]`. |
| **4. "Apply the reply prepared from what the customer wrote."** | Only `description: Pii<String>` changed (`R -> R1`); queue membership and all visible fields are unchanged. | **Refuse** (`StaleRevision`, discard outdated draft). | Full source stamp `__kor_rev == R` captured before releasing DB locks for inference, rechecked atomically on apply (`KOR-ADR-015`) `[executed]`. |
| **5. "Give this agent the last available slot."** (or escalate when no agent is on shift) | Concurrent assignment consumes Sam's final slot, admin lowers `capacity`, or Jo clocks onto shift during an empty-set check. | **Serialize**: at most one conflicting writer commits the slot; empty-set alert commits only if serialized before clock-in. | Transaction serialization acquired **before** the first decision read (`BEGIN IMMEDIATE` on SQLite; parent lock / guard-revision CAS or `SERIALIZABLE` SSI on PostgreSQL) across full business scope (`KOR-ADR-010`) `[executed]`. |

**Lifecycle, scope, and authority boundaries across Promises 2 and 5 `[executed]`:**

- **Intervening triage exit (`Stage::Triage -> Stage::Assigned`):** `ticket.needs_attention()` evaluates to `false` inside `BEGIN IMMEDIATE`; if the row remains visible under the caller's read `Permit`, `escalate` returns disclosable `NoLongerEligible`.
- **Scope change, soft-deletion, or drop below caller's row `Permit` (`priority: 9 -> 5` when supervisor sees `priority >= 8`):** Checked *before* returning any domain mismatch; returns uniform `Conflict::Unavailable`, hiding row existence, `priority = 5`, and `__kor_rev`.
- **Same-key hard deletion and recreation:** `Tracked<T>::save()` refuses because `_kor_seq` never reuses `R` (`M0 Case 15`). Key-addressed `escalate::call(key, 9)` targets the **current live occupant** of `(scope, key)` and commits if the replacement row satisfies `needs_attention() && priority == 9`.
- **Loss of authority before execution (including queued `escalate::submit`):** `CallerAuthority` is rechecked when the transaction starts; revoked callers fail immediately with `AccessDenied` before touching SQLite.

## What LinqR 0.4.0 already provides and what it cannot see

Source inspection and execution against `LinqR` `50987378` establish clear boundaries for each primitive:

1. **[`Rule::matches`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/query/plan_ext.rs#L477-L502) `[source-inspected, executed]`:** Evaluates a captured filter over one in-memory row's queryable `field_scalar` values. It decides current-row eligibility (`stage == Triage && priority == 9`), and misses intervening committed history (`9 -> 8 -> 9`), unqueryable `Pii<T>` fields, cross-entity populations, wall-clock time, and same-key recreation.
2. **[`LogicalPlan::needed_fields`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/ir/plan.rs#L1111-L1118) `[source-inspected]`:** Extracts exact leaf `FieldId`s referenced by a `LinqR` plan (enabling reverse-dependency indexing for `Agent::within_capacity`). It cannot inspect opaque Rust `if` branches inside a `#[command]` body, `Pii<T>` fields absent from `Schema`, or empty-population queries unless those queries run as recorded `Question`s.
3. **[`Permit::check`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/permit.rs#L319-L321), [`Permit::matches`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/permit.rs#L334-L344), and [`Restricted`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/restricted.rs#L157-L166) `[source-inspected, executed]`:** `Permit::check` validates column `Guard` permissions only; `Restricted` seals mandatory row filters ahead of stage 0 on queries; `Permit::matches` validates column permissions *and* evaluates the sealed row scope before evaluating a detached `Rule<T>` on a single row.
4. **[`KeyedView::refresh`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-stream/src/keyed.rs#L437-L450), [`SnapshotIdentity`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/snapshot.rs#L29-L55), and [`refresh_on`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-stream/src/changes.rs#L127-L163) `[source-inspected, executed]`:** `KeyedView::refresh` computes per-subscriber visible deltas and returns `None` when a private edit leaves `AttentionItem` unchanged. `SnapshotIdentity::policy_epoch` tags the grant generation. Because `refresh_on` holds an in-flight future across polls, KoR must check `CallerAuthority` both when starting the read and before delivering a finished item (`M0 Case 8`).
5. **Runtime discovery on `linqr::verify` with `Pii<T>` entities (`[source-inspected, executed]`):** In [`core/linqr/src/verify/search.rs` (lines 173-184)](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/verify/search.rs#L173-L184) and [`verify/mod.rs` (line 116)](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/verify/mod.rs#L116), `linqr::verify` validates every candidate `Witness<T>` by calling `T::try_from_row`. When `Ticket::FromRow` refuses public scalar decoding to protect `Pii<T>` (`KOR-ADR-003`), `Rule::<Ticket>::implies` degrades satisfiable witnesses to `Proof::Unknown`! Running `Policy::audit_rules()` and `Rule::implies()` on the generated `TicketQueryShape` (`<Ticket as KorEntity>::QueryShape`, which implements `FromRow` over all queryable columns and omits `Pii<T>`) succeeded on both compilers, proving dead preconditions `Unsatisfiable` and producing the `priority = 7` counterexample witness `[executed]`.

**Where one named `Rule<T>` serves preview, execution, and `kor explain`:**

- A named `Rule<T>` (`Ticket::needs_attention`) or wire `AuthorizedRule<T>` serves execution, dry-run `preview`, `kor explain`, and `kor verify` (via `QueryShape`) from a single definition.
- Imperative Rust inside `fn escalate` serves execution and `preview` (which runs `escalate` on a disposable clone inside a rolled-back transaction), while remaining opaque to static `kor explain` predicate printing and `kor verify` unless expressed as a `Rule<T>`.

## The atomic step: authoritative transaction vs. conditional SQL `UPDATE`

A pure SQL `UPDATE tickets SET priority = 10 WHERE __kor_tenant = ?1 AND id = ?2 AND stage = 'Triage' AND priority = 9` avoids loading `description`, and still fails KoR's core laws on four counts:

1. Without the committed pre-image, `kor-data` cannot run [`Delta::matching`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/ir/plan.rs#L177) to enqueue `#[on_enter]` / `#[on_exit]` Outbox jobs when a narrow edit crosses a queue threshold (`7 -> 10`).
2. Arbitrary synchronous Rust inside `#[command]`, bound concrete `Policy<Ticket>`, relational `#[must]` reverse-dependency triggers, and active-owner shift checks all require `(before, after)` inside the transaction.
3. When `UPDATE ... WHERE` affects `0` rows, a `SELECT` inside the same transaction is still required to distinguish `Conflict::Unavailable` (hidden/missing/wrong-tenant) from a disclosable domain refusal (`priority` is now `8`).
4. SQLite `BEGIN IMMEDIATE` (or PostgreSQL `SELECT ... FOR UPDATE` / `SERIALIZABLE`) already serializes writers on `#43`, so reading the authoritative row and writing back within that transaction preserves untouched `Pii<String>` and `Option<Pii<DraftReply>>` fields without ever reconstructing `Ticket` from `AttentionItem` `[executed]`.

**Exact 9-step atomic sequence inside `driver.immediate(|tx| ...)` `[simulated KoR behavior, executed via with_connection]`:**

1. Verify live `CallerAuthority` for the command in active `Scope`, single transaction route (`KOR-ADR-013`), and active `_kor_contracts` version (`KOR-ADR-008`, `M0 Case 23`).
2. Start `BEGIN IMMEDIATE` (or provider-equivalent lock / `SERIALIZABLE` transaction) **before** any decision read. If the configured adapter cannot hold read stability through commit, refuse before execution with `StorageError::Unsupported` (`GuaranteeRefused::ReadStability`, `KOR-ADR-017`).
3. Load authoritative `(before, stamp_rev)` for `(__kor_tenant, id, __kor_deleted = 0)`. If absent or rejected by the caller's mandatory row `Permit`, roll back and return uniform `Conflict::Unavailable`.
4. Clone `let mut after = before.clone();` (retaining sealed `description` and `Option<Pii<DraftReply>>`) and execute `escalate(&mut after, expected_9)`. On error, roll back and return the refusal (gated by caller read `Permit`).
5. Verify identity and scope immutability (`after.id == before.id`).
6. Validate bound concrete `Policy<Ticket>` on `after`, plus any relational `#[must]` and active-owner `Entered` checks triggered by changed fields in full business scope.
7. If `preview`, compute permitted view diff and `ROLLBACK`.
8. Allocate `next_rev`, update the row (`WHERE __kor_tenant = ? AND id = ? AND __kor_rev = stamp_rev AND __kor_deleted = 0`), and persist net-committed Outbox transitions (`Delta::matching(&rule, Some(&before), Some(&after))`), explicit `events()`, and any `op_id` receipt.
9. `COMMIT`, then wake watchers to recheck live `CallerAuthority` and diff each permitted projection (`AttentionItem`).

## Preserving the original request across preview, queue submission, and retry

| State | Stays fixed across preview, queue, and retry | Re-read fresh inside each protected attempt | Failure if violated |
| --- | --- | --- | --- |
| **Command inputs** (`id_43`, `expected_priority = 9`, wire `when`) | Frozen verbatim in the request envelope | Never refreshed from storage | Replacing `9` with a newly read `8` turns a conditional escalation into an unconditional overwrite (`Sabotage 2`) `[executed]`. |
| **Operation ID & replay frame** (`op_id`, pinned virtual clock & `new!` seed) | `op_id` fixed per logical call; `new!` sequence resets to index 0 on serialization retry | Receipt table checked by `op_id` before re-running | Retrying after a lost ack duplicates explicit events or creates divergent UUIDs (`M0 Case 11`, `Case 25`). |
| **Caller identity vs. live grants** (`subject`, requested `Scope`) | `subject` and target `Scope` stay fixed | Current `CallerAuthority` and `Permit` re-evaluated when attempt runs | A supervisor revoked while `escalate::submit(id_43, 9)` waited in `kor-jobs` executes an unauthorized write after revocation `[executed]`. |
| **Authoritative rows, populations & `_kor_contracts`** | Never carried from `preview` or prior failed attempt | Read after `BEGIN IMMEDIATE` / lock acquisition | Using a pre-transaction count overbooks Sam's last slot (`Sabotage 1`) `[executed]`. |
| **Raised events & outbox rows** | Discarded on rollback or conflict retry | Recomputed solely from the winning attempt | Failed retry attempts leak duplicate events (`KOR-ADR-012`). |

## What the caller can learn: two histories differing only by private edits

In `probe_r8`, we executed **History A (0 private edits to `description`)** and **History B (3 private edits to `description` on a second connection)** and recorded every HTTP JSON response, stream refresh, command preview, and command execution observed by `Role::Supervisor` `[executed]`:

| Surface | Plain `AttentionItem` + `escalate::call(id_43, 9)` (History A vs. History B) | `Observed<AttentionItem>` with `__kor_rev` / `ETag` (History A vs. History B) |
| --- | --- | --- |
| `GET /tickets/needs-attention` & MCP query | Identical in A and B (`[{"id":"...43","subject":"Login failure...","priority":9}]`). | **Leaks on read:** A returns `revision: 101`, B returns `revision: 104` (`Sabotage 4`) `[executed]`. |
| `KeyedView` SSE stream after private edits | Identical in A and B (`None`; zero events emitted). | Leaks if revision is part of projected item equality (`Modified` on hidden edit). |
| `escalate::preview(id_43, 9)` | Identical in A and B (`AttentionItem { priority: 10 }`). | Leaks if preview echoes `current_revision`. |
| `escalate::call(id_43, 9)` vs `call_at(R, ...)` | Identical in A and B (`Ok(AttentionItem { priority: 10 })`). | **Leaks on write:** A commits `Ok`, B fails `StaleRevision` while `AttentionItem` still shows `priority: 9`. |
| `escalate::call(id_43, 8)` (mismatched expectation) | Identical in A and B (`Err(NoLongerEligible)`). | Leaks `current_revision: 104` in B if conflict reports raw revision. |

**Authority required for revision tokens:** Any endpoint returning `__kor_rev` (or an `ETag` / `StaleRevision` derived from whole-row changes) requires whole-record activity authority (`ObserveRecordActivity` or full-entity read permission). An HTTP `ETag` on a partial `#[view]` route must hash only the serialized `#[view]` payload bytes, never `__kor_rev`.

## Two-connection SQLite race and sabotage results

All four multi-connection test suites compiled and passed with zero warnings on `rustc 1.89.0` and `rustc 1.100.1` `[compiled, executed]`:

| Experiment / Sabotage | Setup across two WAL connections (`db_a`, `db_b`) | Observed result |
| --- | --- | --- |
| **Private edits vs. 3 writers** | `db_b` commits 3 private `description` edits (`R -> R3`) on `#43` (with populated `Option<Pii<DraftReply>>`). `db_a` runs worker draft save (`R`), full `Tracked<Ticket>::save()` (`R`), and supervisor `escalate(id_43, 9)`. | Worker draft -> `Err(StaleRevision)`; full tracked save -> `Err(StaleRevision)`; supervisor `escalate` -> `Ok(priority = 10)`. Both `"Customer SSN corrected #2"` and `Some(Pii(DraftReply))` survived reopen. Supervisor transcripts for `0` vs `3` private edits were identical (`history_0 == history_3`). |
| **`9 -> 8 -> 9`, hidden refusal, queued revocation & key reuse** | `db_b` commits `9 -> 8` then `8 -> 9`, intra-tx `9 -> 8 -> 9`, `priority = 5` (below supervisor `Permit`), revokes `can_escalate`, and hard-deletes/recreates `WorkItem("T-43")`. | Intra-tx `9 -> 8 -> 9` queued 0 outbox jobs. Committed `9 -> 8 -> 9` passed current-state `escalate` (Promise 2) and failed `HistoryTable::every(\|h\| h.priority == 9)` (Promise 3). Hidden `priority = 5` returned uniform `Unavailable`. Revoked queued call returned `AccessDenied`. Recreated `"T-43"` rejected old `Tracked` stamp and accepted key-targeted `escalate`. |
| **Final slot & empty-population races** | 2 OS threads synchronized at a `Barrier` before `BEGIN IMMEDIATE`: (1) `assign(#42, sam)` vs `assign(#43, sam)` (`sam.capacity = 1`); (2) `clock_in(jo)` vs `assign_on_shift_or_alert(#44)` starting from 0 on-shift agents. | Slot race: exactly 1 `Ok(())` and 1 `Err(CapacityExceeded)`. Empty-set race: strictly serializable (`alerted => ticket_rev < jo_rev`; `!alerted => ticket_rev > jo_rev && assignee == Some(jo)`). |
| **Sabotage 1: Read before transaction** | Both connections read `SELECT COUNT(*)` (`0`) before `BEGIN IMMEDIATE`, then write assignments. | **Failed as expected:** overbooked Sam to `2` active tickets (`capacity = 1`). Caught by `M0 Case 1` / `Case 2`. |
| **Sabotage 2: Refresh `expected` on retry** | `db_b` downgrades `#43` `9 -> 8`; broken retry refreshes `expected = current.priority` (`8`) and re-runs `escalate`. | **Failed as expected:** falsely escalated `#43` to `10` after `9 -> 8`. Caught by frozen-argument contention test. |
| **Sabotage 3: Reconstruct with `Option::default()`** | Narrow priority update writes `Option::<Pii<DraftReply>>::default()` (`None`) instead of preserving authoritative pre-image. | **Failed as expected:** silently wiped stored `Some(Pii(DraftReply))` (`M0 Case 16` & `Case 24`). |
| **Sabotage 4: `Observed<AttentionItem>` revision** | Expose `__kor_rev` on `AttentionItem` before and after `db_b` edits `description`. | **Failed as expected:** `rev_before != rev_after` (`103 != 104`) on unchanged `AttentionItem`, leaking private edit (`KOR-ADR-016`). |

## Emergent opportunity beyond the example: `linqr_wire::AuthorizedRule` preconditions for MCP and HTTP commands

While Milestone 0 needs zero new Rust syntax for semantic concurrency, `LinqR 0.4.0` already contains a primitive in [`adapters/linqr-wire/src/exec.rs` (lines 109-243)](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/src/exec.rs#L109-L243) that solves semantic concurrency for **external MCP agents and partial-view HTTP clients** in Milestone 1 with zero new expression grammar: [`AuthorizedRule<T>`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/src/exec.rs#L109).

In `LinqR 0.4.0` today, `Permit<'static, T>` implements `Questions<Question = AuthorizedRule<T>>` (`WireDelivery::Rule`):

- `permit.describe_tool("when")` emits the `Permit`-filtered JSON Schema of every column and operator the caller is allowed to assert;
- `permit.json(payload)` compiles an untrusted JSON filter (`{"and": [{"field": "stage", "op": "eq", "value": "Triage"}, {"field": "priority", "op": "eq", "value": 9}]}`) into an `AuthorizedRule<Ticket>`, rejecting `Pii<T>` fields with `WireError::UnknownField("description")` and unpermitted columns with `WireError::AccessDenied` `[executed]`;
- Evaluating `when_rule.matches(&authoritative_before)` inside `BEGIN IMMEDIATE` (after confirming the caller's row `Permit` visibility so hidden rows still return `Unavailable`) lets any MCP agent or web UI attach an optional `"when"` precondition to any exposed `#[command]` (`assign`, `escalate`) without `ETag` revision leaks or custom command parameters `[executed]`.

## Ranked recommendations, ADR edits, and cost comparison

1. **Add zero semantic-concurrency surface to Milestone 0 (`KOR-ADR-004`, `KOR-ADR-010`, `KOR-ADR-011`, `KOR-ADR-016`).** Keep `Tracked<T>::save()` and `#[on_enter]` reactions on full `__kor_rev`, keep `#[view]` outputs plain (rejecting `Observed<View>`), and express narrow preconditions as ordinary domain checks inside `#[command]` executed under `driver.immediate(...)`.
2. **Amend `KOR-ADR-011` and `M0 Case 2` with frozen-request and uniform-refusal rules.** Specify that `call`, `preview`, `submit`, and retries freeze caller arguments verbatim (never refreshing `expected` values), recheck live `CallerAuthority` inside the execution transaction (including queued `submit` jobs), and check caller row `Permit` visibility before disclosing domain precondition failures (`Unavailable` when hidden).
3. **Amend `M0.7` (`kor verify` / `kor diff`) and `M0 Case 20` to verify against `<T as KorEntity>::QueryShape`.** Because `linqr::verify` calls `T::try_from_row` when confirming witnesses (`search.rs:173`), entities with `Pii<T>` must run static `Policy::audit_rules()` and `Rule::implies()` against their generated `QueryShape` (or `linqr::verify` should validate optional-group presence on `&[Scalar]` without calling `T::try_from_row` until `.materialize()`).
4. **Record `linqr_wire::AuthorizedRule<T>` `"when"` envelopes under Milestone 1 (`kor-mcp` / `kor-web`).** Give external MCP tools and HTTP command endpoints optional `Permit`-checked wire preconditions using existing `linqr-wire` rules instead of whole-row `ETag` headers on partial views.

| Cost axis | Adding nothing in M0 (`#[command]` + `LinqR`) | Per-field versions or `Observed<View>` |
| --- | --- | --- |
| **Application authors** | Zero new types or attributes; reuses `ticket.needs_attention()` in plain Rust. | Must choose version scopes or manage leaked `409` conflicts from unrelated private edits. |
| **Generated code** | Zero extra columns or tokens; reuses existing `TicketQueryShape` and `#[command]` module. | Extra `__kor_rev_<field>` columns on every table or synthetic revision wrappers on every `#[view]`. |
| **Framework maintainers** | One atomic `driver.immediate` commit path + 1 `QueryShape` hook for `kor verify`. | Permanent cross-adapter column-version migration, clock/revision leakage rules, and matrix tests. |

## One decision worth settling next

Semantic concurrency is settled by adding nothing. Before starting Milestone 0 code, settle the **one remaining open domain grammar detail noted in [the support walkthrough](../../guides/support.md#taking-a-new-assignment) (`M0 Case 17`)**: the exact declaration syntax for **active-owner entry transition rules** (`require_on_shift` when `(old_effective_owner, new_effective_owner)` introduces a new active assignee on `Ticket`/`Agent`), so `M0.1` through `M0.5` can implement single-row `#[must]`, relational `#[must]`, and entry-transition guards under one coherent `#[entity]` syntax from day one.
