# KoR · Revision 6 record

This historical record preserves the 18 decisions assessed in the [specialist review](kor-revision-6-review.md) and the relevant excerpts. For current work use the [Revision 8 ledger](../../architecture/decisions.md#6-revision-8-decision-ledger) and [findings](kor-revision-8-findings.md).

## What the application example covered

The Revision 6 README counted urgent tickets, then loaded one specific ticket for editing.

```rust
let count = Ticket::query(|t| t.needs_attention()).count().await?;
let mut ticket = Ticket::require(id_43).await?;
ticket.assignee = Some(a1);
ticket.stage = Stage::Assigned;
ticket.save().await?;
```

The example left the return type of an entity query ending in `.all()` unspecified. The review identified the failure that follows if a provider returns plain entities. Revision 7 makes that contract explicit. The original 21 Milestone 0 cases preceded the [expanded plan](../../plans/delivery.md#m0-acceptance-cases).

### Identity and construction

```rust
#[entity]
pub struct Todo {
    pub title: String,
    pub done: bool,
}

#[entity]
pub struct Country {
    #[key]
    pub code: String,
    pub name: String,
}
```

When the author supplies neither an identity field nor an explicit key, `#[entity]` supplies a public `id` field backed by a nominal UUIDv7 type such as `TodoId`. Allocate its value during construction so two new entities can refer to each other before either is saved. A declared key replaces the convention. `Country` has no extra UUID. Honor the declared type and support borrowing non-`Copy` keys.

```rust
// The public spelling for references. The generated primary field uses TodoId directly.
pub type Id<T> = <T as linqr::HasKey>::Key;
```

`Id<Todo>` resolves to `TodoId`. `Id<Country>` resolves to `String`. Two explicit string keys remain interchangeable at the Rust type level. Authors can choose a domain newtype for stronger separation. A field spelled `Id<Country>` already names the relationship target. Record that fact before type normalization. A matching scalar alone implies no relationship, cascade, authority or validation rule. Use a role to distinguish multiple links to one target when needed.

**Open question.** How should the first literal allocate its ID? An ordinary Rust literal must initialize every required field in the expanded struct. A small shared helper remains a candidate. Compare that helper with explicit initialization and domain constructors using required-field diagnostics, editor support, explicit keys and replay. Do not make every author declare an ID or derive `Default` to solve this.

### Saving a value

**A save must never silently overwrite another version the caller did not observe.** The ID identifies a record. The stamp identifies the observation. Neither grants authority. One guarded commit path serves every write, including direct edits and reactions.

| Call | Atomic condition | Result |
| --- | --- | --- |
| `value.save().await?` on plain `T` | Identity absent in the authorized route and scope | Create and return `Tracked<T>`. On a known collision return a conflict and allow recovery of the proposed value through `SaveError::recover()`. |
| `tracked.save().await?` on `Tracked<T>` | Same identity, route and scope, live record, matching observed revision | Commit the edit and advance the caller's stamp. Refuse stale, moved, missing or deleted records. |
| `value.upsert().await?` on plain `T` | Caller explicitly requests creation or replacement without an observation and has authority for the actual operation | Create or replace an active row. Check the stored pre-image and final proposal under the same guards. Return a tracked result. |

All three refuse a tombstone. Restoring a record is a separate authorized transition. Do not infer the verb from an ID's presence, value or origin. Omit redundant `.insert()` and `.update()` aliases. Return only conflict details the caller may see.

`Tracked<T>` carries a private stamp with identity, revision, route and scope. Only a committed observation can escape. Discard provisional state on rollback. Adapters must prevent a stale stamp from ever matching a later version, including after hard deletion and reuse of the key. A store sequence is one possible implementation. Its allocation order does not define stream commit order.

After a stale write, a permitted comparison can show where the proposal differs from the current row. Claiming what changed since load requires a baseline or history. After an uncertain commit, a duplicate key or stale stamp cannot establish who committed. Where outcome recovery is promised, persist a durable operation receipt atomically with the write.

### State and transition guarantees

Capacity constrains the resulting state. Shift eligibility constrains the act of taking on a ticket. Define the effective owner as the scoped assignee of a live, assigned ticket, otherwise absent. Compare the original committed owner with the final owner once.

```rust
// Internal comparison, with both owners normalized for scope and lifecycle.
if let Some(owner) = new_owner && old_owner != new_owner {
    require_on_shift(owner)?;
}
```

Assignment, reassignment, reopening and restoration can each introduce a new active owner. Editing an unrelated field or clocking out later introduces none. Keep the actual pre-image for authorization and restore checks. A change from Sam to Jo is `Modified` on the owner value, and an exit for Sam plus an entry for Jo when membership is keyed by agent and ticket.

Serialize checks against the affected parents in the same transaction. Count the full business population even when the caller can see only part of it. Revalidate after contention. The adapter can use SQLite `BEGIN IMMEDIATE`, deterministic parent locking, a conditional guard revision or a serializable transaction as appropriate. A population read that can affect a decision, including an empty result, also needs protection. Locking returned rows alone cannot cover an empty result.

## 6. Revision 6 decision ledger

The table below reproduces the choices at the time of the [Revision 6 findings](kor-revision-6-findings.md).

| ID | Decision | Contract | Failure to prevent |
| --- | --- | --- | --- |
| `KOR-ADR-001` | Application idiom | Ordinary methods and direct saves work without caller-supplied infrastructure. Count repeated application work alongside generated and framework code. | Moving connection, repository or scope plumbing to every business method. |
| `KOR-ADR-002` | Observation and entity | Read-only observations may stay LinqR queryables. Persistence and identity follow from the entity role. | Giving a telemetry reading a mutation route merely because it is queryable. |
| `KOR-ADR-003` | Roles and protected values | Six domain roles. Use `Pii<T>` with redacted diagnostics, restricted access, governed inference and explicit release. No boot-time taint engine. | A helper, scalar conversion or model echo exposing private input. |
| `KOR-ADR-004` | Persistence and provenance | [Plain save creates, tracked save checks the observation, explicit upsert can replace](#saving-a-value). Publish stamps at commit. Refuse implicit restoration and prevent reuse of old stamps. | Unobserved overwrites, rolled-back observations and stale edits after key reuse. |
| `KOR-ADR-005` | Query grammar | Keep instance and proxy methods inherent. Use LinqR plans for queries and wrap only the host execution boundary. | Hidden trait imports, conflicting method spellings and duplicate query engines. |
| `KOR-ADR-006` | Execution scope | Managed execution carries required scope. Bind watches without retaining an open transaction. Recheck authority on delivery. | A spawned task silently using a different tenant or a stream outliving a grant. |
| `KOR-ADR-007` | Identity | Synthesize a concrete transparent UUIDv7 key when omitted. `Id<T>` names the target's `HasKey::Key`. Preserve explicit key types. [Construction spelling remains open](#identity-and-construction). | Swapped generated IDs, blanket conversions and extra UUIDs on business-keyed records. |
| `KOR-ADR-008` | Relationships | Capture the target and field role from `Id<T>`. Generate child-side inverse traits where needed. Disambiguate multiple roles explicitly. | Inferring links from equal scalar types, requiring duplicate target annotations or relying on macro order. |
| `KOR-ADR-009` | Invariant binding | Bind each concrete LinqR policy for local checks. Use inspectable relational plans and scope-aware reverse dependencies for cross-entity checks. | Empty generic policies, duplicate rule registries and missed child writes. |
| `KOR-ADR-010` | Concurrency and invariant scope | Serialize affected parents for state and entry checks in business scope. Protect population-dependent decisions, including absence. | Concurrent admissions exceeding capacity or an assignment relying on an invalidated decision read. |
| `KOR-ADR-011` | Commands | Preserve the function. Generate a same-name module with `call`, `preview` and `submit`. Managed calls provide serializable semantics by default. | Exponential tuple dispatch, invisible I/O in plain functions and stale previews authorizing writes. |
| `KOR-ADR-012` | Replay | Control IDs, clock and buffered effects. Retry only repeatable work. Test determinism and require receipts where outcome recovery is promised. | Duplicate irreversible effects despite identical replayed row diffs. |
| `KOR-ADR-013` | Atomicity | Require one transaction owner. Reject incompatible fixed routes at startup and dynamic ones before writes. Use explicit workflows across stores. | Two stores sharing a provider being mistaken for one atomic route. |
| `KOR-ADR-014` | Transition reconciliation | Compare original and final business state. Check [effective owner changes](#state-and-transition-guarantees). Reuse the pair for outbox decisions and permitted stream deltas. Keep explicit events separate. | Missed reassignment, reopen or restore, and jobs triggered by canceled intermediate edits. |
| `KOR-ADR-015` | Reactions | Snapshot, perform external work outside locks, then revalidate revision and eligibility. Default to new transitions on deployment. | Stale replies, locks across inference and unrequested historical backfill. |
| `KOR-ADR-016` | Views and conflict reporting | Generate named typed projections. Compare permitted proposal and current fields only. Require a baseline for historical claims and clearance for protected outputs. | Same-type positional swaps, disclosure by diff and invented edit history. |
| `KOR-ADR-017` | Capability checks | Bind fixed plans at startup and dynamic queries at execution. Reuse provider refusals. | Silent residual scans or partial enforcement when an adapter lacks a capability. |
| `KOR-ADR-018` | SQLite integration | Share one transaction-bound worker primitive with LinqR. Keep KoR-specific revision, authority and outbox semantics in KoR. | Decision reads outside the transaction or a second submission escaping the writer lock. |
