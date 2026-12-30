# Independent review of Revision 7: persisted, queryable and permitted state

Persisted, queryable, and permitted state are three distinct decisions, and KoR does not need three maintained models to enforce them. An application author declares one `#[entity]` struct for the domain record and adds a `#[view]` struct only when an endpoint, stream, or tool deliberately publishes a narrower contract. A two-field `Todo` needs one Rust struct in user code and zero companion views or field wrappers.

Every compiler and runtime claim below was checked against sibling [LinqR 0.4.0](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/README.md) at commit `50987378` (clean working tree, zero drift) on `rustc 1.89.0` and `rustc 1.100.1` using bundled SQLite `3.53.1` (`rusqlite 0.43.0`, [`linqr-sqlite`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-sqlite/src/lib.rs)) and [`linqr-stream`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-stream/src/keyed.rs). Each claim is tagged `[compiled]`, `[executed]`, `[source-inspected]`, or `[proposed]`. Because KoR has no product crates yet, our disposable two-crate probe (`kor_r7_core` and `support_app`) substituted explicit trait implementations for macro output and single-connection `SqliteDriver::with_connection` blocks for the planned worker transaction primitive.

[Review brief](kor-revision-7-review-prompt.md) · [Revision 7 constitution](kor-revision-7-record.md#persisted-queryable-and-permitted-state) · [Revision 7 findings](kor-revision-7-findings.md) · [Delivery plan](../../plans/delivery.md#m0-acceptance-cases) · [Prior review](kor-revision-6-review.md)

## Smallest design we would ship

1. **One public entity struct owns domain memory.** `Ticket` holds ordinary fields alongside `Pii<String>` and `Option<Pii<DraftReply>>`. Complete reads return `Tracked<Ticket>`, wrapping that single `Ticket` value with a private `PersistenceStamp` (`key`, `revision`, `route`, `scope`). No second public entity model exists.
2. **Queryable state is a schema prefix, never a runtime copy on SQL paths.** When an entity has no `Pii<T>` fields (`Todo`, `Agent`, `Country`), `#[entity]` derives `linqr::Queryable` directly on the struct. When an entity contains `Pii<T>` (`Ticket`), `#[entity]` generates a private `TicketQueryShape` holding only the queryable fields (`0..Ticket::LEAVES`) and delegates `Ticket`'s `Queryable` proxy and schema to it `[compiled, executed]`. `Ticket::FromRow` unconditionally returns `Err(DecodeError)` so general scalar decoders can never construct a partial `Ticket`, while `Ticket::duplicate(&self)` calls `self.clone()` so in-memory copies preserve `Pii<T>` `[compiled, executed]`.
3. **Persisted state adds private envelope columns in storage only.** In SQLite, the `tickets` table stores `(queryable_cols, __kor_tenant, __kor_deleted, __kor_rev, protected_cols)` without `CONSTRAINT _linqr_managed_v1 CHECK(1)`, so [`catalog::check`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-sqlite/src/catalog.rs#L90-L115) treats it as `Binding::External` `[source-inspected, executed]`.
   - For **projected reads, counts, aggregates, and live watches**, `#[entity]` emits a private `TicketStoreRow` (`queryable_cols` + `__kor_tenant`, `__kor_deleted`, `__kor_rev`, omitting `Pii<T>` columns) and a 6-field [`SelectShape<Out = Ticket>`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr-macros/src/derive/projection.rs#L46-L53). Calling `.select(Ticket::from_store_proxy).ask(&question)` on a `Scoped` and `Permit`-restricted `linqr_sqlite::Table<_, TicketStoreRow>` fuses the user's `Question<Ticket, ...>` into one cached SQLite `SELECT` that pushes down scope, permit, filters, ordering, and projection while never reading `description` or `draft` `[compiled, executed]`.
   - For **complete entity reads** (`.all()`, `.first()`, `.find()`, `.seek_after()`), `kor-data` selects `(queryable_cols, __kor_tenant, __kor_rev, protected_cols)` in **one** SQLite statement and seals the result into `Tracked<Ticket>` from that single row snapshot `[compiled, executed]`.
4. **Permitted state is a boundary decision per operation and per delivery.** Authorization combines the caller's active `CallerAuthority`, mandatory scope (`__kor_tenant`, `!__kor_deleted`), a `LinqR` [`Permit<T>`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard.rs#L283), and the chosen `#[view]` or conflict reporter. Authority is rechecked before any database read on every watch refresh and before any revision lookup on every write `[compiled, executed]`.

## Strongest disagreements with Revision 7

Four gaps remain in the [Revision 7 findings](kor-revision-7-findings.md) and candidate mechanisms:

1. **Whole-entity `.distinct().all()` must fail to compile (`KOR-ADR-005`).** The [Revision 7 `Answer` probe](kor-revision-7-findings.md#tracked-results) accepted `let _: Vec<Todo> = source().query(|t| !t.done).distinct().all().await?;`. Returning untracked `Vec<Todo>` from a managed query revives the exact bug tracked reads were introduced to prevent: calling `todo.save().await?` on an element compiles as create-only `Todo::save(self)` and fails at runtime with `AlreadyExists`. On `Ticket`, SQL `DISTINCT` over queryable columns cannot deduplicate opaque `Pii<T>` values or construct `Ticket` without hydrating `Pii<T>`. Constrain `Projected` row terminals (`AllOp<U, Projected>`, `FirstOp<U, Projected>`, `CollectOp<U, Dest, Projected>`, `SeekOp<U, Projected>`) to `U: ProjectedResult`, implemented for scalars, tuples, and `#[view]` types and omitted for `#[entity]` structs `[compiled]`.
2. **Eliminate reusable `Pii` clearance and storage-seal tokens (`KOR-ADR-003`).** Passing `&StorageSeal` or `&PiiClearance` into trait methods or callbacks implemented in an application crate lets handwritten code in that crate replay the reference against another `Pii<T>` field, another tenant's detached struct, or an unaudited purpose. Storage hydration should use push-only `SealedWriter` (`push_pii(&mut self, col, &Pii<T>)`) and pull-wrapped `SealedReader` (`read_pii(&self, col) -> Result<Pii<T>>` plus `finish_tracked(self, ...) -> Tracked<T>`) inside `kor-data`, keeping raw `&T` out of generated application code `[compiled, executed]`. Authorized plaintext access should use one-shot `kor::release_pii(&tracked, Ticket::DESCRIPTION, "purpose")`, checking `tracked.stamp.scope` against active scope and recording an audit receipt per call `[compiled, executed]`.
3. **Custom `Answer` for `()` alone hits `E0210` on `.measure()` and loses mode on `SeekOp` (`KOR-ADR-005`).** In [`core/linqr/src/exec.rs`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec.rs#L243-L266), `LinqR` generalizes synchronous `Answer<S, K, F>` over `F: Ready`, whereas asynchronous `Answer<S, K, AsyncAdapter>` hardcodes `AsyncAdapter` `[source-inspected]`. A downstream crate implementing `impl<S, K, R> Answer<S, K, ManagedAsync> for R` hits `error[E0210]: type parameter R must be covered by another type when it appears before the first local type (ManagedAsync)` on both `rustc 1.89.0` and `rustc 1.100.1` `[compiled]`. Implementing `Answer` only for `()` works for `.await` and `linqr_stream::Track`, while breaking `.measure()` and `.observe(monitor)` (`Reporting<Mon>`). In the same file, [`SeekOp<Out>`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec.rs#L378) drops `Mode`, collapsing whole-row and `.distinct()` pagination to the same type `[source-inspected]`. Two small upstream edits in `linqr` (`F: AsyncFamily` + public `QuestionAsync`, and `SeekOp<Out, Mode = WholeRow>`) plus one prefix-plan check in `linqr-store` close all three gaps.
4. **SQL `FOREIGN KEY` constraints do not catch soft-delete or capacity edits from a parent-only writer (`KOR-ADR-008`, `M0 Case 23`).** `FOREIGN KEY (__kor_tenant, assignee) REFERENCES agents(__kor_tenant, id) ON DELETE RESTRICT` blocks physical `DELETE FROM agents`, while `UPDATE agents SET __kor_deleted = 1` and `UPDATE agents SET capacity = 0` succeed unimpeded `[executed]`. Mirror [`linqr-sqlite`'s `_linqr_schemas` catalog](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-sqlite/src/catalog.rs#L68-L78) with a `_kor_contracts(target_table, contract_id)` metadata table in the store. When `support` binds `tickets`, it records `support:tickets.assignee:restrict` and `support:Agent::within_capacity` against `agents`. Any binary mutating `agents` verifies at session bind that every recorded contract on `agents` is registered in its `App`, failing closed with `UnregisteredStoreContract` before modifying `agents` if `Ticket` was omitted `[compiled, executed]`.

## Tracing Ticket 43 across a private edit and revocation

The sequence below was executed end to end in `probe_r7` on SQLite `3.53.1` with [`linqr_stream::Follow`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-stream/src/changes.rs) and [`Track::changes_by`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-stream/src/keyed.rs#L690-L720) `[executed]`.

| Step | Surviving evidence & who knows | Checks executed | Storage rev / Queue membership / Permitted view | Observable result & what stays undisclosed |
| --- | --- | --- | --- | --- |
| **1. Worker loads urgent `#43` at `R`; supervisor watches `AttentionItem`** | SQLite stores `(__kor_rev = R, urgent = 1, priority = 9, description = "Customer SSN 111")`. Worker holds `Tracked<Ticket>` stamped `(id=43, rev=R, tenant="acme")` and local model output `Pii<DraftReply>`. Supervisor stream holds `KeyedView` baseline `(43, "SSO login failure", 9)`. | Worker load checks ticket read + full-entity PII clearance in one SQL `SELECT`. Local inference checks PII clearance and wraps model output in `Pii<DraftReply>` (`Debug` prints `[REDACTED]`). Supervisor watch checks `AttentionItem` read grant and runs `SELECT id, subject, priority` without reading `description` or `draft`. | Storage rev: `R`. Urgent queue: `Entered(#43)`. Permitted `AttentionItem`: `Baseline([(43, ...)])`. | Worker has `Tracked<Ticket>` at `R` and sealed `Pii<DraftReply>`. Supervisor receives `KeyedChange::Baseline`. Plaintext `"Customer SSN 111"` and echoed draft text stay hidden from supervisor, logs, and `AttentionItem` SQL. |
| **2. Editor updates only `description` (`"Customer SSN 222"`); ticket stays urgent** | SQLite advances `__kor_rev` from `R` to `R1` via `_kor_seq` and writes `"Customer SSN 222"`. Editor's `Tracked<Ticket>` advances to `R1`. Worker still holds stale stamp `R`. | Save checks write authority, tenant match, immutable key, and `WHERE __kor_tenant = 'acme' AND id = 43 AND __kor_rev = R AND __kor_deleted = 0`. Evaluates `Ticket` policy, parent liveness, capacity, and `Delta::matching` on `urgent` (`true -> true`). | Storage rev: `R1` (`R1 > R`). Urgent queue: unchanged (`None`, zero new outbox jobs). Permitted `AttentionItem`: `(43, "SSO login failure", 9)` equals prior snapshot; `Changes` suppresses emission. | Editor observes `R1`. Queue worker receives no duplicate entry job. Supervisor stream stays completely silent, disclosing neither the new revision `R1` nor the fact that `description` changed. |
| **3a. Worker attempts to save old draft from `R`** | SQLite row is at `R1`; worker presents `stamp.revision = R`. | Save runs `UPDATE ... WHERE __kor_rev = R` (0 rows affected). Guarded conflict probe rechecks worker's current read `Permit` before reading `R1`. | Storage rev: stays `R1`. Queue and view: unchanged. | Fails with `StaleRevision { expected: R, current_revision: R1 }` (or `Unavailable` if worker lost read visibility). `"Customer SSN 222"` is untouched; echoed `"Customer SSN 111"` draft is discarded. |
| **3b. Second editor loads via `.all()`, sets `priority = 10`, saves; process restarts** | Second editor loads `Vec<Tracked<Ticket>>` at `R1` (including sealed `"Customer SSN 222"`), mutates `priority = 10`, commits `R2`. Connection closes and reopens from disk. | Complete load fetches `(__kor_rev, __kor_tenant, queryable_cols, protected_cols)` in one `SELECT`. Save writes full row at `R2`. Supervisor refresh compares `(43, ..., 9)` vs `(43, ..., 10)`. Reload after restart calls `release_pii(&reloaded, Ticket::DESCRIPTION, "verify_reload")`. | Storage rev: `R2`. Urgent queue: still urgent (no `Entered` job). Permitted `AttentionItem`: `KeyedChange::Batch([Delta::Modified { 9 -> 10 }])`. | Supervisor receives `Modified` with `priority: 10`. After restart, `reloaded.priority == 10`, `reloaded.revision() == R2`, and audited `release_pii` returns `"Customer SSN 222"` while refusing `Ticket::DRAFT` under the `"verify_reload"` grant. |
| **4. Revoke supervisor access without writing `#43`; refresh watch & try stale save** | SQLite bytes and `__kor_rev = R2` do not change. `CallerAuthority` revokes `supervisor` read and write grants (and in a sub-case narrows `junior` to `max_visible_priority = 5`). | On next watch signal, `Data<Ticket>` checks `CallerAuthority` **before** preparing or stepping SQLite. On stale `Tracked<Ticket>::save()`, write authority is checked **before** any revision query; for `junior` (permitted to write low-priority tickets, forbidden from reading priority 10), guarded conflict probe filters by `priority <= 5`. | Storage rev: stays `R2`. Urgent queue: unchanged. Supervisor stream terminates with `Err(KeyedError::Source(AccessDenied))` and emits zero rows or synthetic `Exited` deltas. | Revoked `supervisor` receives `AccessDenied` on both watch refresh and stale `.save()` with zero fresh SQLite reads. Narrowed `junior` receives `Unavailable` on stale `.save()`, hiding `R2` and hiding whether `#43` exists. |

**Why revocation emits an error instead of `Delta::Exited`.** Emitting `Exited` on revocation would tell a client that matching records disappeared when only the caller's grant changed, and computing per-key exits would require reading rows the caller is no longer permitted to access. Failing the refresh before SQL execution drops access immediately without touching stored data `[executed]`.

## What an application author writes and what Todo omits

For a two-field `Todo`, the author writes one struct and ordinary queries `[proposed surface, compiled semantics]`:

```rust
use kor::prelude::*;

#[entity]
pub struct Todo {
    pub title: String,
    pub done: bool,
}

async fn complete_open() -> Result<()> {
    let todo = new!(Todo { title: "Ship release notes".into(), done: false });
    todo.save().await?;

    for mut item in Todo::query(|t| !t.done).all().await? {
        item.done = true;
        item.save().await?;
    }
    Ok(())
}
```

**What `Todo` leaves out completely:**

- No `#[view]` struct, because every field on `Todo` is public and queryable.
- No `TicketQueryShape` companion struct, because `Todo` has zero `Pii<T>` fields; `Todo` derives `linqr::Queryable` directly on itself.
- No `SealedReader`, `SealedWriter`, `PiiField`, or `FromRow` refusal, because `Todo` holds no protected columns.
- No `Policy<Todo>` validation pass when `Todo` has no `#[must]` or `#[should]` block.
- No `_kor_contracts` checks when no child entity declares `Id<Todo>`.

For `Ticket`, the author still writes one entity struct, one explicit public view, and explicit purpose-bound release where plaintext is genuinely required `[proposed surface, compiled underlying types]`:

```rust
use kor::prelude::*;

#[entity]
pub struct Ticket {
    pub subject: String,
    pub description: Pii<String>,
    pub priority: u8,
    pub urgent: bool,
    pub assignee: Option<Id<Agent>>,
    pub country: Option<Id<Country>>,
    pub draft: Option<Pii<DraftReply>>,
}

#[view(Ticket)]
pub struct AttentionItem {
    pub id: Id<Ticket>,
    pub subject: String,
    pub priority: u8,
}

// Authorized plaintext inspection binds record provenance, field identity, and purpose:
let text: &str = kor::release_pii(&ticket, Ticket::DESCRIPTION, "customer_export")?;
```

## Mechanism removal audit and guarantee owners

Comparing single-value reuse against private storage shapes shows that only two private generated structs earn their place: a store-envelope row (`TodoStoreRow` / `TicketStoreRow`) so `linqr-sqlite` can push down `__kor_tenant`, `__kor_deleted`, and `__kor_rev` without polluting the domain struct, and `TicketQueryShape` only when an entity actually contains `Pii<T>`.

| Mechanism | Owner | Present for `Todo`? | Concrete failure if removed |
| --- | --- | --- | --- |
| `Tracked<T>` + `PersistenceStamp` | `kor-core` | Yes | `.all()` or `.find()` returns plain `T`; editing and calling `.save()` executes create-only insert and fails with `AlreadyExists`, or blind upsert overwrites concurrent edits. |
| Store-monotonic `_kor_seq` (`__kor_rev`) | `kor-data` / adapter | Yes | Per-row `rev = 1` resets after hard-delete and recreate of `Country("BR")`; a stale `Tracked<Country>` at `rev = 1` overwrites the recreated row (`M0 Case 15`). |
| `ProjectedResult` bound on `Projected` `Answer` | `kor-core` | Yes | `Todo::query(...).distinct().all()` returns untracked `Vec<Todo>` whose `.save()` fails at runtime, and `Ticket::query(...).distinct().all()` attempts SQL `DISTINCT` without `Pii<T>`. |
| `Pii<T>` (`!Default`, `!ColumnType`, `!Serialize`, redacted `Debug`) | `kor-core` | No | `#[linqr(skip)]` with `Default` silently wipes `description` to `""` on `Queryable::duplicate()` (`Sabotage 1`), or `linqr-wire` / `Debug` / `Policy::explain` leaks plaintext. |
| Private `TicketQueryShape` (`0..Ticket::LEAVES`) | `#[entity]` macro | No (only when `Pii<T>` is present) | Either `Pii<T>` enters `Ticket::schema()` as a queryable scalar, or `Ticket` loses `Ticket::query(...)` and `Policy<Ticket>`. |
| Private `TicketStoreRow` + `SelectShape<Out = Ticket>` | `#[entity]` macro | `TodoStoreRow` only | Projected queries and `linqr-stream` watches cannot push `__kor_tenant` and `!__kor_deleted` into SQLite without reading `Pii<T>` or scanning in Rust memory. |
| Push/pull `SealedWriter` & `SealedReader` | `kor-data` | No (only when `Pii<T>` is present) | A reusable `&StorageSeal` passed into generated application trait methods can be replayed by handwritten crate code to unwrap unrelated `Pii<T>` values. |
| `kor::release_pii(&tracked, FIELD, purpose)` | `kor-core` + `kor-auth` | No | A reusable `&PiiClearance` token can be replayed across fields, detached cross-tenant values, or unaudited purposes. |
| Guarded conflict probe under current read `Permit` | `kor-data` | Yes | Stale save after revocation or priority escalation returns `StaleRevision { current_revision }`, leaking row existence and activity (`M0 Case 19`). |
| `_kor_contracts(target_table, contract_id)` | `kor-data` / adapter | No (only on referenced parents) | A second binary registering only `Agent` soft-deletes an assigned agent (`__kor_deleted = 1`) or lowers `capacity` below active hidden assignments (`Sabotage 3`, `M0 Case 23`). |

**Work distribution across layers:**

- **Application author:** 1 struct for `Todo`; 1 struct + 1 explicit `#[view]` + explicit `release_pii` call sites for `Ticket`. Zero DTO mappers, zero token plumbing, zero manual revision fields.
- **Macro codegen (`#[entity]`, `#[view]`):** `TodoId` (when conventional), `TodoStoreRow` prefix mapping, concrete `Policy` assembly, and, only when `Pii<T>` fields exist, `TicketQueryShape`, `PiiField` constants, and `SealedReader` / `SealedWriter` field bindings.
- **Pillar contributors (`kor-data`, `kor-auth`, `kor-jobs`):** `_kor_seq`, `_kor_contracts`, single-snapshot hydration, guarded conflict probing, parent serialization, and per-delivery authority checks.
- **Query engine (`linqr`, `linqr-store`, `linqr-sqlite`, `linqr-stream`):** `SeekOp<Out, Mode>`, `AsyncFamily` + public `QuestionAsync`, `StorageRelation::push_prefix_plan`, and `SqliteDriver::immediate`.

## Pressure-testing the three boundaries

### 1. Completeness and confidentiality

- **Why `#[linqr(skip)]` fails (`Sabotage 1`, `[compiled, executed]`).** [`struct_derive.rs` (lines 212-246)](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr-macros/src/derive/struct_derive.rs#L212-L246) emits `field: Default::default()` inside both `FromRow::try_from_row` and `Queryable::duplicate` for every `#[linqr(skip)]` field `[source-inspected]`. In `probe_r7`, wrapping `"Customer SSN 222"` in a `Default`-implementing `LeakyDefaultPii` and calling `.duplicate()` silently replaced the secret with `""` `[executed]`. Leaving `Default` unimplemented on `Pii<T>` rejected `#[linqr(skip)] pub secret: Pii<String>` with `E0277` on both `rustc 1.89.0` and `rustc 1.100.1` `[compiled]`.
- **Who is trusted with plaintext.** Only three places touch raw `T` inside `Pii<T>`:
  1. `kor-data`'s `SealedWriter` and `SealedReader` during database encoding and single-snapshot hydration (generated code in `support_app` passes `&Pii<T>` into `SealedWriter` and receives wrapped `Pii<T>` from `SealedReader`, so raw `&str` never enters `support_app` during load, clone, or save) `[compiled, executed]`;
  2. `kor-ai`'s governed local prompt runner, which checks full-entity PII clearance and active tenant on `&Tracked<E>` and wraps the model's output in `Pii<Output>` so a model echoing `"Customer SSN 111"` into `DraftReply.summary` stays sealed (`Debug` formatted as `"[REDACTED]"`) `[compiled, executed]`;
  3. `kor::release_pii(&tracked, Ticket::DESCRIPTION, purpose)`, which checks `tracked.tenant() == caller.tenant` and `(entity, field, purpose)` in `caller.pii_grants`, logs an `AuditReleaseReceipt` containing the record key and revision, and borrows `&'a T` directly from `tracked` `[compiled, executed]`. In `probe_r7`, a caller granted `("Ticket", "description", "verify_reload")` read `"Customer SSN 222"` after restart and was refused `Ticket::DRAFT` under the same purpose `[executed]`.

### 2. Editable results and native LinqR execution

- **Why two-step hydration fails (`Sabotage 2`, `[compiled, executed]`).** In `probe_r7`, an unlocked two-read hydrator fetched `TicketQueryShape` (`priority = 9` at `rev = 101`), allowed a competing write to commit `priority = 10` at `rev = 102`, and then queried `SELECT __kor_rev, description FROM tickets WHERE id = ?` (`rev = 102`). That produced a torn `Tracked<Ticket>` combining stale `priority = 9` with fresh `stamp.revision = 102`. Editing `subject` and calling `.save()` passed the `WHERE __kor_rev = 102` check and silently clobbered `priority = 10` back to `9` `[executed]`. Hydrating `(id, __kor_rev, __kor_tenant, queryable_cols, protected_cols)` in a single SQLite `SELECT` snapshot prevents this tear by construction `[executed]`.
- **SQL pushdown without reading protected columns (`[compiled, executed]`).** Using `LinqR 0.4.0` unchanged, `Table::<_, TicketStoreRow>::named(driver, "tickets")` combined `.scoped(...)`, `.under(&permit)`, `.select(Ticket::from_store_proxy)`, and `.ask(&question)` to execute the supervisor projection directly in SQLite. `linqr_sqlite::compile_sqlite` emitted:

  ```sql
  SELECT _q0."id", _q0."subject", _q0."priority"
  FROM "tickets" AS _q0
  WHERE (((_q0."__kor_tenant" COLLATE BINARY = ?1))
    AND ((NOT (_q0."__kor_deleted")))
    AND ((_q0."priority" < ?2))
    AND ((_q0."urgent" AND _q0."urgent" = 1)))
  ```

  `ScopedTable::explain()` returned `ExecutionPlan { engine: "SQLite", steps: [PlanStep { operation: "SEARCH USING INDEX", kind: Index }] }`, using `PRIMARY KEY (__kor_tenant, id)` and touching neither `description` nor `draft` `[executed]`.
- **Result behavior across every terminal:**

| Operation | Mode & terminal | Result on `Data<T>` | Why |
| --- | --- | --- | --- |
| `T::query(...).all()` | `AllOp<T, WholeRow>` | `Result<Vec<Tracked<T>>, KorError>` `[compiled, executed]` | Complete authorized snapshot with matching stamps; refuses partial column grants (`M0 Case 22`). |
| `T::query(...).first()` / `.find(k)` | `FirstOp<T, WholeRow>` | `Result<Option<Tracked<T>>, KorError>` `[compiled, executed]` | `.find(k)` lowers to `.filter_key(k).first()` in `WholeRow` mode. |
| `T::query(...).select(\|t\| t.id).all()` | `AllOp<Id<T>, Projected>` | `Result<Vec<Id<T>>, KorError>` `[compiled, executed]` | Plain keys carry no revision observation and cannot call tracked `.save()`. |
| `T::query(...).select::<View>().all()` | `AllOp<View, Projected>` | `Result<Vec<View>, KorError>` `[compiled, executed]` | `#[view]` implements `ProjectedResult`; SQLite reads only projected columns. |
| `T::query(...).distinct().all()` | `AllOp<T, Projected>` | **Compile error** (`T: !ProjectedResult`) `[compiled]` | Prevents untracked `Vec<T>` create-save traps and impossible SQL `DISTINCT` over `Pii<T>`. |
| `T::query(...).select(\|t\| t.priority).distinct().all()` | `AllOp<u8, Projected>` | `Result<Vec<u8>, KorError>` `[compiled, executed]` | `u8: ProjectedResult`; deduplicates projected values in SQLite. |
| `T::query(...).order_by(...).seek_after(cur, n)` | `SeekOp<T, WholeRow>` | `Result<SeekPage<Tracked<T>>, KorError>` `[proposed upstream]` | Requires adding `Mode` to `SeekOp<Out, Mode = WholeRow>` so `.distinct().seek_after(...)` on `T` is rejected while whole-row pages stay editable. |
| `data.follow(sig).query(...).select(...).changes_by(...)` | `linqr_stream::Track` (`ExecAsync`) | `Stream<Item = Result<KeyedChange<K, V>, KeyedError<KorError>>>` `[compiled, executed]` | Works natively once `Data<T>` dispatches through `QuestionAsync` (`ExecAsync`). |

- **Smallest upstream `LinqR` and `linqr-store` slice (`[source-inspected, proposed]`, ~35 lines total):**
  1. `core/linqr/src/exec.rs` and `terminals.rs`: change `pub struct SeekOp<Out>` to `pub struct SeekOp<Out, Mode = WholeRow>` and propagate `M` in `Plan::seek_after` and `After<M>` (~10 lines).
  2. `core/linqr/src/exec.rs`: add `pub trait AsyncFamily {}` (implemented for `AsyncAdapter` and open to host families like `kor::ManagedAsync`), change `impl<S, K, R> Answer<S, K, AsyncAdapter> for R` to `impl<S, K, R, F: AsyncFamily> Answer<S, K, F> for R`, and export `QuestionAsync` from `linqr::exec` (~13 lines). That removes `E0210` so `Data<T>` inherits lazy `Dispatch`, `.measure()`, `.observe(monitor)`, and `linqr_stream::Track` together.
  3. `storage/linqr-store/src/plan/mod.rs`: add `StorageRelation::push_prefix_plan<T: Queryable>(&mut self, plan: &LogicalPlan<T>)` verifying `&self.schema.columns[..T::LEAVES] == T::schema().columns` (~12 lines). That lets complete-row `WholeRow` queries lower directly onto `TicketCompleteStoreRow` in one cached `linqr-sqlite` SQL query instead of filtering hydrated rows in Rust.

### 3. A shared rule under different authority

- **Restricted writer vs. full business-scope invariant (`[compiled, executed]`).** In `probe_r7`, `Agent` Jo had `capacity = 1` and already owned priority-10 ticket `#43`. Writer `junior` (`max_visible_priority = 5`, unable to read `#43`) tried to create priority-3 ticket `#44` assigned to Jo. Capacity enforcement counted `WHERE __kor_tenant = 'acme' AND __kor_deleted = 0 AND assignee = ?` in full business scope (ignoring `junior`'s read `Permit`) and rejected the write with `CapacityExceeded` without disclosing `#43` `[executed]`.
- **Target-owned scope on references (`[compiled, executed]`).** Each reference validates its parent under the **target entity's** declared scope: `Ticket.country: Option<Id<Country>>` checked `countries.code = 'BR' AND __kor_deleted = 0` globally (no tenant column), whereas `Ticket.assignee: Option<Id<Agent>>` checked `agents.__kor_tenant = ticket.__kor_tenant AND agents.id = ? AND __kor_deleted = 0`, rejecting `"globex"` agent Eve on an `"acme"` ticket with `DanglingOrWrongScopeParent` `[executed]`.
- **Parent-only second writer (`Sabotage 3`, `[compiled, executed]`).** SQLite `FOREIGN KEY (__kor_tenant, assignee) REFERENCES agents(__kor_tenant, id) ON DELETE RESTRICT` rejected a raw `DELETE FROM agents`, while a raw soft-delete `UPDATE agents SET __kor_deleted = 1` would bypass SQL foreign keys completely. Checking `_kor_contracts` before mutating `agents` rejected the `Agent`-only writer (`hr_tool`, empty contract set) with `UnregisteredStoreContract("support:Agent::within_capacity")`, and rejected the full writer with `RestrictedByLiveChildren` while `#43` remained active `[executed]`. No central policy daemon is needed; the database file itself records which domain contracts guard its tables.

## Emergent capability: optimistic concurrency on permitted views

Separating `__kor_rev` (persisted envelope) from `Pii<T>` (protected columns) produces a capability neither Revision 6 nor Revision 7 named: **partial-grant callers can execute optimistic-concurrency writes without ever hydrating `Tracked<Ticket>` or touching `Pii<T>`.**

Under `M0 Case 22`, a `Supervisor` authorized for `AttentionItem` (`id`, `subject`, `priority`) and forbidden from reading `Ticket::description` is rightly refused `Tracked<Ticket>`. Yet in an HTTP UI or MCP triage session, that supervisor still changes ticket priority or assigns an agent and must not overwrite a concurrent edit. Because `TicketStoreRow` carries `__kor_rev` while omitting `description` and `draft`, KoR can project `Observed<AttentionItem> { view: AttentionItem, revision: i64 }` (the exact source for an HTTP `ETag` or MCP revision argument) in one zero-PII SQLite query, and pass `(id, expected_rev)` into a revision-fenced command (`set_priority::call_at(id_43, rev, 10)` or `If-Match`).

We compiled and executed this flow in `probe_r7` `[compiled, executed]`: the supervisor read `Observed<AttentionItem>` at `R2` without touching `description`, failed with `StaleRevision` when presenting stale `R1`, committed `R3` when presenting `R2`, and left `"Customer SSN 222"` intact on disk across a full database close and reopen.

## Ranked ADR and M0 acceptance-case updates

1. **`KOR-ADR-005` and `M0 Case 22` (Highest priority):** Require `U: ProjectedResult` on `Projected` row terminals so whole-entity `.distinct().all()` and `.distinct().seek_after(...)` fail at compile time instead of returning untracked `Vec<T>`. Adopt the three small upstream `LinqR` / `linqr-store` hooks (`SeekOp<Out, Mode>`, `AsyncFamily` + `QuestionAsync`, `StorageRelation::push_prefix_plan`). Add a compile-fail check for `Todo::query(...).distinct().all()` to `M0 Case 22`.
2. **`KOR-ADR-003` and `M0 Case 16`:** Forbid `Default` on `Pii<T>` (with a compile-fail check on `#[linqr(skip)] pub f: Pii<String>`) and forbid reusable clearance or storage-seal tokens. Specify push-only `SealedWriter` / pull-wrapped `SealedReader` in `kor-data` and record/field/purpose-bound `kor::release_pii(&tracked, Entity::FIELD, purpose)`.
3. **`KOR-ADR-008` and `M0 Case 23`:** Specify `_kor_contracts(target_table, contract_id)` store catalog registration alongside SQL `FOREIGN KEY ... ON DELETE RESTRICT` so a partial binary registering only `Agent` fails closed before soft-deleting an agent or reducing `capacity` below active `Ticket` assignments.
4. **`KOR-ADR-016` and `KOR-ADR-011`:** Add `Observed<View>` (revision-accompanied permitted projections) and revision-fenced command execution (`call_at(rev, ...)` / HTTP `If-Match`) so callers without full-entity `Pii<T>` read permission retain optimistic concurrency on permitted transitions.
5. **`KOR-ADR-006`, `KOR-ADR-014`, and `M0 Case 8`:** Lock down revocation semantics on active watches: recheck `CallerAuthority` before preparing or stepping the refresh query, and terminate the stream with `AccessDenied` rather than synthesizing `Delta::Exited` events.

## One decision to settle before Milestone 0 code

Decide **whether to land the ~35-line upstream `LinqR` / `linqr-store` pre-M0 slice** (`SeekOp<Out, Mode = WholeRow>`, `AsyncFamily` + public `QuestionAsync`, `StorageRelation::push_prefix_plan`, `SqliteDriver::immediate`, and retiring the blanket empty `Policy` fallback) **before starting `kor-core` and `kor-sqlite`**.

Landing that small upstream slice first lets Milestone 0 build once on native `LinqR` execution families, single-statement SQLite hydration, `.measure()` observation, mode-safe keyset pagination, and `linqr-stream` watches, with zero temporary query wrappers to rip out later.
