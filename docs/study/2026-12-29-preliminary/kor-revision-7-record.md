# KoR · Revision 7 record

These excerpts and the original ADR table preserve the design assessed in the [independent review](kor-revision-7-review.md). See [Revision 8](../../architecture/decisions.md#6-revision-8-decision-ledger) for the current decisions.

### Persisted, queryable and permitted state

One declaration can answer three different questions. These distinctions constrain behavior. The implementation may share a value, borrow a field or produce a narrower representation wherever that is sufficient.

| Responsibility | Question | Who has the facts? |
| --- | --- | --- |
| Persisted state | What must survive the write, and is the observation still current? | Data and the adapter own the complete durable values, including protected content, plus identity, scope, lifecycle and revision. |
| Queryable state | Which expressions can this plan evaluate? | The domain and LinqR define typed fields and predicates. The provider verifies execution support. Trusted scope filters can also use private storage facts. |
| Permitted state | What may this caller do, see or infer through this operation now? | The active authority, purpose, scope, permit and selected view govern inputs, operations, outputs and diagnostics. Recheck when delivering or applying work. |

These are independent decisions. A field may be usable for a domain invariant and absent from the caller's view. A protected description may be available to an authorized inference operation while remaining inaccessible to general filtering. Being able to filter, sort or aggregate on a field can itself reveal information. Check those operations as well as the returned columns.

**The decisive example.** A worker reads ticket 43 at revision R. An authorized editor changes only its private description. The saved description must survive reload and invalidate R. The ticket still satisfies the same queue predicate, so no new entry job is due. A supervisor's unchanged `AttentionItem` produces no stream delta. The worker's old draft cannot commit. A later priority-only edit must preserve the description.

A Todo without protected values, exposures or jobs needs no separate public model to satisfy this contract. The [specialist brief](kor-revision-7-review-prompt.md) asks which boundaries require a separate Rust type or storage mapping, and which existing mechanisms already suffice.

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

Use `new!` to request a fresh conventional identity. Use an ordinary literal to supply an explicit identity or business key. A domain constructor can encapsulate either operation.

```rust
let todo = new!(Todo { title: "Ship something useful".into(), done: false });
let id = todo.id;
let mut saved = todo.save().await?;
assert_eq!(saved.id, id);
saved.done = true;
saved.save().await?;

let country = Country { code: "BR".into(), name: "Brazil".into() };
country.save().await?;
```

The declarative macro inserts one call to the same replay-aware allocator as the generated ID constructor. Preserve Rust's checks for missing fields. Reject explicit `id` and `..base` in the helper. Authors need no blanket `Default` implementation. The [construction probe](kor-revision-7-findings.md#construction) tests the spelling. Replay remains an acceptance case.

### Reading an entity

```rust
for mut todo in Todo::query(|t| !t.done).all().await? {
    todo.done = true;
    todo.save().await?;
}
```

Each iteration is an independent guarded save. An indivisible operation covering the whole set requires its own managed transaction. A read supplies an observation, never automatic write permission.

| Managed operation | Successful result |
| --- | --- |
| `T::require(key)` | `Tracked<T>` |
| `T::find(key)` or an entity query's `.first()` | `Option<Tracked<T>>` |
| Identity-preserving entity `.all()` | `Vec<Tracked<T>>` |
| A supported page of complete entities | Tracked items and a cursor |
| `.select(...)`, aggregates, projected pages and exposed views | Plain output values without a stamp |
| A watch over an authorized view | Membership and value changes visible to that subscriber |

A managed reader must obtain the complete authorized entity and its stamp from the same consistent observation. Never attach a newer stamp after a second unguarded read. A restricted caller can request an allowed projection. Refuse a full-entity request that cannot preserve private values or respect authority. Missing fields cannot become defaults in an editable entity.

Tracking requires proof of source identity and completeness. A matching Rust output type alone supplies neither. LinqR's `.distinct()` can preserve the type while changing the mode to `Projected`. Treat the result as a projection. Refuse ambiguous operations that would promise editable entities with lost provenance. Plain in-memory LinqR collections keep their existing behavior.

### Saving a value

**A save must never silently overwrite another version the caller did not observe.** The ID identifies a record. The stamp identifies the observation. Neither grants authority. One guarded commit path serves every write, including direct edits and reactions.

| Call | Atomic condition | Result |
| --- | --- | --- |
| `value.save().await?` on plain `T` | Identity absent in the authorized route and scope | Create and return `Tracked<T>`. On a known collision return a conflict and allow recovery of the proposed value through `SaveError::recover()`. |
| `tracked.save().await?` on `Tracked<T>` | Same identity, route and scope, live record, matching observed revision | Commit the edit and advance the caller's stamp. Refuse stale, moved, missing or deleted records. |
| `value.upsert().await?` on plain `T` | Caller explicitly requests creation or replacement without an observation and has authority for the actual operation | Create or replace an active row. Check the stored pre-image and final proposal under the same guards. Return a tracked result. |

All three refuse a tombstone. Restoring a record is a separate authorized transition. Do not infer the verb from an ID's presence, value or origin. Omit redundant `.insert()` and `.update()` aliases. Return only conflict details the caller may see.

`Tracked<T>` carries a private stamp with identity, revision, route and scope. Only a committed observation can escape. Discard provisional state on rollback. Adapters must prevent a stale stamp from ever matching a later version, including after hard deletion and reuse of the key. A store sequence is one possible implementation. Its allocation order does not define stream commit order.

After a stale write, evaluate the caller's current read permission before returning any details. When the row is missing, inaccessible, deleted or outside the authorized scope, return the same `Conflict::Unavailable` without existence hints, revisions or field names. A permitted comparison can show where the proposal differs from the current row. Claiming what changed since load requires a baseline or history. After an uncertain commit, a duplicate key or stale stamp cannot establish who committed. Where outcome recovery is promised, persist a durable operation receipt atomically with the write.

### Scoped relationships

A live enforced reference must resolve to a live parent in the target's declared business scope at commit. This applies to creation, reassignment, upsert and restore. Independent saves require the parent to exist first. One indivisible operation can create both when its final state is valid. Serialize against competing parent deletion. Use the same rules on every writer.

Default to `Restrict` for soft or hard deletion while live enforced references would remain. Do not infer a cascade. A resolved ticket can still hold a live reference while using no capacity. A historical attribution that must survive removal of the referenced record needs explicit semantics. A tenant-scoped department and a shared country catalog have different scope bindings. Never search another tenant as a fallback.

A writer registering only `Agent` cannot conclude there are no tickets. A store constraint or a verified common relationship contract across writers must cover the enforced edges. Refuse operations whose integrity cannot be established. The mechanism for mixed deployments remains open.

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

### Index advice

Use [LinqR's index advisor](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/storage/linqr-store/src/sql/advisor.rs#L369) on the bound workload, including scope and lifecycle predicates. Compare candidates against the SQL actually emitted and the provider's query plan. `kor explain` may distinguish suggested indexes from observed use. Advice grants no permission to change a schema. Keep automatic DDL out of this decision.

## 6. Revision 7 decision ledger

The following table is preserved verbatim. The [Revision 7 findings](kor-revision-7-findings.md) contain the original compile-only result binding and construction probes.

| ID | Decision | Contract | Failure to prevent |
| --- | --- | --- | --- |
| `KOR-ADR-001` | Application idiom | Ordinary methods and direct saves work without caller-supplied infrastructure. Count repeated application work alongside generated and framework code. | Moving connection, repository or scope plumbing to every business method. |
| `KOR-ADR-002` | Observation and entity | A domain declaration can serve [persisted, queryable and permitted state](#persisted-queryable-and-permitted-state). Keep read-only observations independent of persistence. | Requiring three maintained models or giving every queryable value a write route. |
| `KOR-ADR-003` | Roles and protected values | Use `Pii<T>` with restricted access, redacted diagnostics and authorized release. Keep plaintext outside public scalars and callbacks. Preserve protected values in complete loads and copies. | A decoder disclosing a secret or an initializer silently erasing it. |
| `KOR-ADR-004` | Persistence and provenance | [Plain saves create, tracked saves guard, explicit upserts may replace](#saving-a-value). Every complete managed entity read carries an observation from the same snapshot. Publish new stamps on commit only. Never reuse them for that identity. | A queried edit becoming an insert, a mismatched stamp or a stale overwrite after key reuse. |
| `KOR-ADR-005` | Query results | Preserve inherent row and proxy predicates. Reuse native LinqR plans and pursue an execution family for [tracked results](#reading-an-entity). Keep projections plain. Require proof of identity through pagination. | Adding a parallel query API or treating an incomplete result as editable. |
| `KOR-ADR-006` | Execution scope | Managed execution carries required scope. Bind watches without retaining an open transaction. Recheck authority on delivery. | A spawned task silently using a different tenant or a stream outliving a grant. |
| `KOR-ADR-007` | Identity and construction | Synthesize a transparent nominal UUIDv7 key by default. `Id<T>` names the actual declared key. Use [`new!`](#identity-and-construction) for fresh generated IDs and ordinary literals for explicit keys. | Repeated ID plumbing, swapped generated IDs or implicit copying of an existing identity. |
| `KOR-ADR-008` | Relationships | Bind the target and role once, use the parent's key accessor and [enforce scoped integrity](#scoped-relationships) on child writes and parent removal. Default to `Restrict` for live enforced links. | Dangling references, incorrect tenant fallback and a partial writer mistaking its own registry for the store's complete contract. |
| `KOR-ADR-009` | Invariant binding | Combine concrete LinqR policies and registered contributions once, independently of exposures. Reject unbound writes. Remove the implicit empty fallback upstream. Keep relational checks inspectable. | Generic dispatch or incomplete registration silently disabling a mandatory rule. |
| `KOR-ADR-010` | Concurrency and invariant scope | Serialize affected parent checks and deletion in business scope. Protect population-dependent decisions, including absence. Check final state in the same atomic operation. | Overbooking, an orphan created during deletion or stale eligibility. |
| `KOR-ADR-011` | Commands | Preserve the function. Generate a same-name module with `call`, `preview` and `submit`. Managed calls provide serializable semantics by default. | Exponential tuple dispatch, invisible I/O in plain functions and stale previews authorizing writes. |
| `KOR-ADR-012` | Replay | Use the same managed clock and ID sequence for `new!` and generated constructors. Retry repeatable work only and persist receipts when outcome recovery is promised. | Different IDs on replay or duplicate irreversible effects despite identical row diffs. |
| `KOR-ADR-013` | Atomicity | Require one transaction owner. Reject incompatible fixed routes at startup and dynamic ones before writes. Use explicit workflows across stores. | Two stores sharing a provider being mistaken for one atomic route. |
| `KOR-ADR-014` | Transition reconciliation | Derive [owner changes](#state-and-transition-guarantees) and job membership from original and final state. Evaluate permitted stream changes separately. Neither comparison determines storage equality. Preserve explicit events. | A private update lost to a silent query delta, phantom jobs or visible churn from a hidden field. |
| `KOR-ADR-015` | Reactions | Release locks for external work. Revalidate the complete observation, eligibility and authority on apply, including after protected-only changes. Default to new transitions on deployment. | A stale model response overwriting newer private content or unrequested historical backfill. |
| `KOR-ADR-016` | Views and conflict reporting | Use named typed projections and current permissions. Return `Conflict::Unavailable` when an observation can no longer be disclosed. Limit diffs to permitted proposal and current fields. Require a baseline for historical claims. | Leaking a hidden row, exposing a protected model echo or inventing change history. |
| `KOR-ADR-017` | Capability checks | Bind fixed plans at startup and dynamic queries at execution. Reject unsupported enforcement or incomplete editable reads. Keep [index advice](#index-advice) optional and verify use against emitted SQL. | Silent fallback, fabricated completeness or mistaking suggested DDL for planner evidence. |
| `KOR-ADR-018` | SQLite integration | Share a transaction-bound worker primitive with LinqR. KoR owns stamps, private row mapping and atomic outbox semantics. Keep the physical mapping out of public decoders. | Decision reads escaping the transaction, private fields becoming public or a partial row replacing a complete one. |
