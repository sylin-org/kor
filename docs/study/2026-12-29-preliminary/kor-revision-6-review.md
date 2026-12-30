# Independent review · KoR Revision 6

29 December 2026 · Response to [kor-revision-6-review-prompt.md](kor-revision-6-review-prompt.md) and [kor-revision-6-findings.md](kor-revision-6-findings.md)

**Inspected baselines:** `kor` Revision 6 working tree on `main`; sibling `LinqR 0.4.0` checkout verified clean at `50987378027fc9f9a2c9c3369c6a391656bdfc83` (zero drift). Multi-crate compiler and `linqr-sqlite` runtime probes (`upstream_entities` + `app_probe`) were compiled and executed on both `rustc 1.100.1 (20ddd0171 2026-11-25)` and `rustc 1.89.0` (Edition 2024) under `.tmp/probe_r6` and removed on completion.

## Executive summary

### What changed my mind

1. **Unrestricted `Pii::map` / `Pii::as_ref` callbacks and `ColumnType` membership on `Pii<T>` must be dropped (`KOR-ADR-003`, M0 Case 16).** The callback escape reproduced in [kor-revision-6-findings.md §3](kor-revision-6-findings.md#3-a-protected-return-type-cannot-constrain-a-callback) is conclusive. Further source inspection of [policy.rs:519-525](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/policy.rs#L519-L525) confirmed a fourth plaintext escape: `Policy::validate` hardcodes `FieldLabels` (`replacement -> None`) and formats `row.field_scalar(id)` directly into `Violation` clauses. Keeping `Pii<T>` out of `ColumnType` and out of public `Queryable` leaf columns closes `to_scalar`, `field_scalar`, `Policy::explain`, and filter-oracle probing together.
2. **Concrete generated `AgentId(Uuid)` plus `pub type Id<T> = <T as HasKey>::Key` is stronger than both raw `Uuid` and a single generic `Id<T>` struct (`KOR-ADR-007`, M0 Case 21).** Generating concrete `#[linqr(transparent)] pub struct AgentId(Uuid)` for conventional entities rejects swapped generated IDs (`E0277`) while leaving explicit `#[key] pub code: String` completely unwrapped with zero coherence friction.
3. **A small shared construction helper (`kor::new!`) earns its keep once `id` is omitted from source (`KOR-ADR-007`).** In my Fifth-Law review I suggested writing `id: Id::new()` in ordinary literals. However, once `#[entity]` omits `pub id` from `struct Todo { pub title: String, pub done: bool }`, requiring `Todo { id: TodoId::new(), .. }` at every call site forces authors to initialize a field they never wrote in the struct definition and risks unpinned `Uuid::now_v7()` calls outside replay frames. A ~25-line `kor::new!(Todo { title: ..., done: false })` macro in `kor-macros` pays once in the framework and removes boilerplate and replay drift across every application.

### Strongest remaining disagreement

**Revision 6 breaks read-modify-save loops on queried entities and leaves foreign-key referential integrity unguarded (`KOR-ADR-004`, `KOR-ADR-005`, `KOR-ADR-008`).**

1. **Whole-row queries returning plain `Vec<T>` cannot be edited and saved:** Under `KOR-ADR-004` (M0 Case 18), calling `.save().await?` on an untracked `T` requires key absence (`INSERT`). In Revision 6's [README excerpt](kor-revision-6-record.md#what-the-application-example-covered) and `KOR-ADR-005`, `Todo::query(|t| !t.done).all().await?` is typed as returning `Vec<Todo>` rather than `Vec<Tracked<Todo>>`. The everyday Active Record loop (`for mut todo in Todo::query(|t| !t.done).all().await? { todo.done = true; todo.save().await?; }`) strips the observed revision on read, dispatches to create-only `Todo::save(self)`, and fails on every row with `Conflict::AlreadyExists`. Whole-row entity terminals (`WholeRow` mode in `LinqR`) must return `Tracked<T>`, while `.select(...)` (`Projected` mode) returns plain projected values.
2. **Scoped referential integrity is missing on both child writes and parent deletes:** None of the 18 ADRs or 21 M0 cases specify what happens when `task.save().await?` runs before `project.save().await?`, when `ticket.assignee` points to an `AgentId` in another tenant or a soft-deleted `Agent`, or when `agent.delete().await?` soft-deletes an agent who still holds active `Assigned` tickets. Physical SQL `FOREIGN KEY` constraints cannot see soft-delete tombstones or shared-table tenant mismatches; `kor-data` must enforce live, same-scope parent existence on declared `Id<Target>` edges and default parent deletion to `Restrict` when live children exist.

## 1. The first save and construction syntax (`KOR-ADR-001`, `KOR-ADR-007`, `KOR-ADR-012`)

### Proposed end-to-end application code

```rust
use kor::prelude::*;

#[entity]
pub struct Project {
    pub name: String,
}

#[entity]
pub struct Todo {
    pub project: Option<Id<Project>>,
    pub title: String,
    pub done: bool,
}

#[entity]
pub struct Country {
    #[key]
    pub code: String,
    pub name: String,
}

async fn first_save_and_pre_save_edge() -> kor::Result<()> {
    // 1. Both identities exist in memory before either hits SQLite:
    let project = new!(Project {
        name: "Launch KoR".into(),
    });
    let todo = new!(Todo {
        project: Some(project.id),
        title: "Write Milestone 0".into(),
        done: false,
    });

    // 2. Parent then child save; first save returns Tracked<T>:
    let _project = project.save().await?;
    let mut todo = todo.save().await?;

    // 3. Tracked edit advances observed revision atomically:
    todo.done = true;
    todo.save().await?;

    // 4. Explicit string key uses an ordinary Rust struct literal (no generated `id`):
    let _brazil = Country {
        code: "BR".into(),
        name: "Brazil".into(),
    }
    .save()
    .await?;

    Ok(())
}
```

### Work accounting across the framework and applications

| Construction approach | Framework work | Per-entity work | Per-call-site work | Adding required `priority: u8` | Command replay (`KOR-ADR-012`) |
| --- | --- | --- | --- | --- | --- |
| **1. `new!(Todo { ... })` (`syn::ExprStruct` proc-macro in `kor-macros`) + plain literals** | ~25 lines in `kor-macros` (parses `ExprStruct`, injects `id: ::kor::next_id()` only if `id` is absent in any position, preserves spans) | `0` lines | `5` chars (`new!(...)`); `0` chars on `Country { .. }` | **Native `E0063`** (`missing field 'priority' in initializer of 'Todo'`) | Automatic: `::kor::next_id()` reads the active frame's deterministic UUIDv7 counter and resets on conflict retry. |
| **2. Ordinary literal alone (`Todo { id: TodoId::new(), ... }`)** | `0` lines (`TodoId::new()` generated by `#[entity]`) | `0` lines | `+18` chars on every literal; leaks an unwritten `id` field | Native `E0063` | Safe only if `TodoId::new()` delegates to `::kor::next_id()` and callers never write `TodoId(Uuid::now_v7())`. |
| **3. Handwritten domain constructor (`Todo::new(...)`)** | `0` lines | 6-12 lines per entity | Positional args obscure multiple `String`s or optional FKs | Signature & all callers must be edited manually | Safe only if author calls `TodoId::new()` inside constructor. |

- **Verdict:** Provide `kor::new!(Path { ... })` in `kor::prelude::*` **and** keep `Todo { id: TodoId::new(), ... }` legal ordinary Rust (with `TodoId::new()` delegating to frame-pinned `::kor::next_id()`). `Country { code: "BR".into(), name: "Brazil".into() }` uses a plain literal; calling `new!(Country { .. })` naturally fails with `E0560` (`struct 'Country' has no field named 'id'`).
- **Responsible layer:** `kor-macros` (`new!`) and `kor-core` (`next_id` replay frame hook).
- **Sabotage test (extends M0 Cases 12 & 18):** (a) Add required field `priority: u8` to `Todo` in a compile-fail UI test and verify `new!(Todo { title, done })` emits `E0063`; (b) inside a simulated conflicted `#[command]` replay, construct two `Todo`s via `new!`, force one retry, and assert the committed `TodoId` sequence equals a single clean run (fails if `next_id` bypasses frame reset).

## 2. One key spelling and cross-crate inverse joins (`KOR-ADR-007`, `KOR-ADR-008`)

### Executed runtime results on `rustc 1.89.0` and `1.100.1` (`LinqR 0.4.0` + `linqr-sqlite 0.4.0`)

[kor-revision-6-findings.md §1](kor-revision-6-findings.md#1-one-spelling-can-cover-generated-and-explicit-keys) left open whether `t.assignee.is_some_and(|k| k == a.id)` executes across optional-FK join modes on providers despite [join/tree.rs:396](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/join/tree.rs#L396). In `probe_r6`, we **compiled and executed** all four relational join modes over `Option<Id<Agent>>` (`Option<AgentId>`) and cross-crate `Option<Id<Country>>` (`Option<String>`) against both in-memory `Vec` and `linqr-sqlite`:

- **Executed & passed (`Vec` == `linqr-sqlite`):** inner `.join(...)` + `.group_by(...)` capacity violation audit, `.left_join(...)` (returning `(Agent2, None)` for unassigned Sam), `.with(...)` (semi-join), and `.without(...)` (anti-join). Only `qualify.rs` (`.at_most` / `.at_least`) calls `equality_key_pairs` at `join/tree.rs:396`; `join`, `left_join`, `with`, and `without` route through `split_equijoin` (`join/tree.rs:300-355`), so **zero upstream `LinqR` join changes are required for Milestone 0**.

### Two macro failures exposed by the 7-case audit

1. **Failure 2A — Cross-crate parent with a non-`id` business key (`#[key] pub code: String`):**
   - *Application example:* Crate A declares `#[entity] pub struct Country { #[key] pub code: String, pub name: String }`. Crate B declares `#[entity] pub struct Ticket { pub country: Option<Id<Country>> }`.
   - *Failure exposed:* When `#[entity]` expands `Ticket` in Crate B, it sees only the tokens `Option<Id<Country>>` and has no access to `Country`'s fields. If the generated inverse trait hardcodes `|c, t| t.country.is_some_and(|k| k == c.id)` (as in Revision 3), Crate B fails to compile with `E0609: no field 'id' on type 'CountryProxy'`.
   - *Fix (compiled and executed on `linqr-sqlite` in `probe_r6`):* Add `fn proxy_key(p: &Self::Proxy) -> linqr::capture::Val<Self::Key>` to `kor_core::KorEntity` (`Agent` emits `p.id`; `Country` emits `p.code`). Child inverse traits emit `|p, t| t.country.is_some_and(|k| k == <Country as KorEntity>::proxy_key(p))`, resolving any key field name across crates with zero upstream `LinqR` changes.
   - *Sabotage test (extends M0 Cases 3 & 21):* Join and enforce a relational rule across crates on a `#[key] pub code: String` parent; hardcoding `.id` fails compilation.

2. **Failure 2B — Type alias obscuring the relationship target (`type OwnerKey = Id<Agent>`):**
   - *Application example:*
     ```rust
     type OwnerKey = Id<Agent>;

     #[entity]
     pub struct Ticket {
         pub assignee: Option<OwnerKey>,
     }
     ```
   - *Failure exposed:* Proc-macros run before type resolution. `#[entity]` sees `Option<OwnerKey>` (or raw `Option<AgentId>`), fails to match `Id<...>`, and **silently omits the relationship edge and its `within_capacity` reverse-dependency trigger**! Saving `Ticket` then bypasses `Agent::within_capacity` whenever `Agent::within_capacity` is not directly calling `self.tickets()` on that missing edge (for instance, when a second entity or role already satisfied the method name, or on referential-integrity checks).
   - *Responsible layer (`kor-macros`):** Parse full multi-segment paths inside `Id<other_crate::Agent>`. Whenever the author hides `Id<Target>` behind a type alias (or uses a custom key type directly), require explicit `#[references(Agent)]` to declare an edge; emit a hard compile error if `#[inverse(...)]` appears on a field without `Id<...>` or `#[references(...)]`. When two fields target the same parent (`assignee: Option<Id<Agent>>` and `reporter: Option<Id<Agent>>`), require `#[inverse(assigned_tickets)]` and `#[inverse(reported_tickets)]` so neither role silently shadows the other.

## 3. A mandatory rule that vanished (`KOR-ADR-009`, M0 Cases 13 & 20)

### Reproduced and extended compiler/runtime evidence

We reproduced [kor-revision-6-findings.md §2](kor-revision-6-findings.md#2-reuse-the-policy-and-bind-it-concretely) (`Item { price: -1 }` silently passing `T::policy().validate(row)` via `PolicyExt` at [policy.rs:192](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/policy.rs#L192)) and ran three additional probes in `probe_r6` on `rustc 1.89.0` and `1.100.1`:

1. **Concrete trait capture across split modules (compiled & executed):** Emitting `impl KorEntity for SplitItem { fn bound_policy() -> Policy<Self> { use ::linqr::policy::PolicyExt as _; Self::policy() } }` on `struct SplitItem` correctly captured inherent `pub fn policy()` even when `#[rules] impl SplitItem` lived in a child module `mod child_rules`, while returning an intentional empty `Policy::new()` on `Agent` (which had zero `#[must]` rules).
2. **Three ways a mandatory rule can still vanish or fail to bind if we rely on concrete inherent capture alone:**
   - *Trap A (Generic `app.entities::<(Agent, Ticket)>()` in `kor-core`):* Any generic tuple helper inside `kor-core` that calls `T::policy()` instead of `<T as KorEntity>::bound_policy()` still silently binds `PolicyExt`'s empty policy!
   - *Trap B (Multiple `#[entity] impl` blocks in one crate):* Two `#[rules] impl Ticket` blocks that both declare `#[must]` emit two inherent `pub fn policy()` methods and fail with `E0592`, while `#[rules] impl super::SplitItem` fails in [rules.rs:88](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr-macros/src/rules.rs#L88) with `"rules requires a local entity name"` unless `SplitItem` and `SplitItemProxy` are imported unqualified.
   - *Trap C (Cross-crate invariant contribution, M0 Case 13):* When Crate B contributes a single-row `#[must]` rule for `crate_a::Ticket`, Rust forbids inherent `impl crate_a::Ticket` (`E0116`), and `crate_a`'s `<Ticket as KorEntity>::bound_policy()` was already compiled without Crate B's rule!

### Recommended two-layer fix (`LinqR` + `KoR`)

1. **Small upstream `LinqR` change ([policy.rs:189-195](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/policy.rs#L189-L195) and [rules.rs:88](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr-macros/src/rules.rs#L88)):**
   - Remove the blanket `impl<T: Queryable> PolicyExt for T` default `fn policy()` (callers constructing an empty policy intentionally already have `Policy::<T>::new()` at `policy.rs:224`!) and replace it with an explicit `pub trait HasPolicy: Queryable { fn policy() -> Policy<Self>; }` carrying `#[diagnostic::on_unimplemented]`. That turns `fn bad<T: Queryable>(r: &T) { T::policy()... }` into a **compile-time error (`E0599`/`E0277`)** for both `KoR` and standalone `LinqR` users.
   - In `rules.rs`, resolve `<#entity as ::linqr::entity::Queryable>::Proxy` instead of `format_ident!("{}Proxy", entity)` so `impl path::to::Entity` works across modules.
2. **`KoR` domain policy merger (`kor-core` / `kor-data`):**
   - `#[entity]` on `struct T` seeds `T::bound_policy()` (empty when `T` declares no local `#[must]` / `#[should]`), and each `app.with(module)` merges any additional same-crate or cross-crate `Policy<T>` fragments registered by that module into `App`'s single `Arc<Policy<T>>`.
   - **Verified single-declaration flow in `probe_r6` (`linqr-sqlite`):** `Country` declared `#[must("CODE_LEN")]` and `#[should("NAME_TRIM")]`. Generic pre-save `T::bound_policy().validate(&row)` rejected `"BRA"` (`Must`), accepted `"Brazil "` (`Warn`-only, returning advisory warning metadata when inspected), `country_tbl.ask(&Country::plan().audit(&policy))` returned both rows (`len == 2`), and `audit(&policy.only(RuleSeverity::Must))` returned only `"BRA"` (`len == 1`).
   - **Sabotage test (M0 Cases 13 & 20):** Register a single-row `#[must]` in a downstream crate (`compliance_crate`), save `Ticket` directly without a web host, and prove the invalid save is rejected; replacing `App`'s merged policy with `Policy::new()` or `T::bound_policy()` alone must fail Case 13.

## 4. Plaintext access and sealed storage for `Pii<T>` (`KOR-ADR-003`, M0 Case 16)

### Five disclosure paths audited against `LinqR 0.4.0`

1. Public callbacks (`Pii::map`, `Pii::as_ref`) allowing side-effect capture (reproduced on `1.89.0` and `1.100.1`).
2. `ColumnType::to_scalar` and `Field::scalar_at` ([column.rs:26](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/entity/column.rs#L26)).
3. `Queryable::field_scalar` and `Queryable::leaf_scalars` ([row.rs:160, 200](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/entity/row.rs#L160)).
4. `Policy::validate` and `Policy::audit_rows` ([policy.rs:412, 522](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/policy.rs#L522)), which format `row.field_scalar(id)` through `FieldLabels` (`replacement -> None`) into `Violation.clauses[i].actual`.
5. Binary-search filter/sort oracle queries (`Ticket::query(|t| t.description >= "SSN 123")`) if `description` appears on `TicketProxy`.

*(Source-inspected & executed nuance on `#[linqr(skip)]`: in `probe_r6`, querying a borrowed `&Vec<Ticket>` preserved `#[linqr(skip)] description: Pii<String>` because `Vec<&Ticket>` borrows the original structs, whereas calling `Queryable::duplicate(&ticket)` resets `#[linqr(skip)]` fields to `Default::default()` at [struct_derive.rs:223](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr-macros/src/derive/struct_derive.rs#L223). Entity cloning must therefore use `Clone::clone`, never `Queryable::duplicate`.)*

### Narrowest storage and release boundary (compiled and executed on `linqr-sqlite` in `probe_r6`)

```rust
// Public API of Pii<T> in kor-core:
pub struct Pii<T>(T); // private field; NO ColumnType, NO Display, NO Deref, NO Serialize, NO map, NO as_ref

impl<T> Pii<T> {
    pub fn new(value: T) -> Self { Self(value) }
    pub fn release<'a>(&'a self, clearance: &PiiClearance) -> &'a T { &self.0 }
}
impl<T> fmt::Debug for Pii<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("[REDACTED]") }
}
```

- **Trusted storage seam (`kor-macros` + `kor-data`):** On public `Ticket`, `#[entity]` marks `Pii<T>` fields `#[linqr(skip)]`, so `Ticket::leaf_scalars()` contains zero `Pii` scalars and `TicketProxy` has no `.description` field (`E0609`). Inside an unnameable `const _: () = { ... };` block, `#[entity]` generates the private companion `StoredTicketRow` (the exact same row mapping that carries `__kor_rev`, `__kor_tenant`, and `__kor_deleted` in `kor-sqlite`), moving `T` between `Ticket` and `StoredTicketRow` via a framework-sealed `StorageSeal` token unavailable to user crates.
- **Echoing AI output (`kor-ai`):** `DraftReply::infer(&self.description)` accepts `&Pii<String>` only when an approved local (or explicitly PII-cleared) AI route is active, and its return signature is `Result<Pii<DraftReply>>`. Even when the model echoes `"SECRET-SSN-999"` verbatim into `DraftReply.summary`, the whole struct remains sealed inside `Pii<DraftReply>` and cannot be projected into `AttentionItem` without `E0308`.
- **Authorized release:** Minting `PiiClearance` requires `scope.authorize_pii_release("purpose")?`, which checks `CallerAuthority` and records an audit event.
- **What arbitrary Rust code can still do:** Any code that constructed `Pii::new(raw)` already held `raw`, and any code that obtains `&T` via an authorized `pii.release(&clearance)` can log, clone, or transmit that `&T` freely.
- **Operations `#[entity]` and `app.build()` must refuse:** `#[key]` on `Pii<T>`, `#[searchable]` (plaintext FTS index) on `Pii<T>`, `#[must]`/`#[should]` predicates reading `Pii<T>`, unguarded cloud `#[embed]` over `Pii<T>`, and `#[view]` projections unwrapping `Pii<T>` into `T`.
- **Sabotage test (M0 Case 16):** Assert `!format!("{:?}", ticket.leaf_scalars()).contains(SENTINEL)` alongside compile-fail UI tests for `ticket.description.map(...)`, `serde_json::to_string(&ticket.description)`, `Ticket::query(|t| t.description == ...)`, and projecting `Pii<String>` as `String`.

## 5. Persistence, conflict privacy, and per-agent transitions (`KOR-ADR-004`, `010`, `011`, `014`)

### Guarantee ownership matrix

| Scenario | What happens & why | Responsible layer | Sabotage test |
| --- | --- | --- | --- |
| **Detached collision (`T::save`)** | Atomic `INSERT` fails on existing `(scope, key)` (live or tombstone); returns `SaveError<T>` so `.recover()` hands back unsaved `T` (M0 Case 18). | `kor-data` + adapter constraint | Turn `T::save` into `INSERT OR REPLACE`; Case 18 loses `rev = 5` edits. |
| **Hard-delete + recreate ABA** | Adapter allocates non-repeating `__kor_rev` per scoped key (for example, monotonic SQLite sequence table persisted in the DB file so restarts never reset to `1`, M0 Case 15). | `kor-sqlite` / adapter envelope | Reset `__kor_rev = 1` on `INSERT` or keep counter only in RAM across restart; Case 15 overwrites recreated `"BR"`. |
| **Uncertain commit** | Pre-save `TicketId` stops duplicate-UUID row proliferation, while only a durable `operation_id` receipt written in the same transaction proves whether *this* caller committed (M0 Cases 10-11). | `kor-data` receipt table | Drop receipt lookup on retry; Case 11 either re-runs side effects or misreports `AlreadyExists`. |
| **Conflict when caller lost read access** | After a `0`-row CAS update on `Tracked<T>::save`, re-query `(key)` **strictly through the caller's current read `Permit` and `ExecutionScope`**. If hidden, moved out of scope, or deleted, return an indistinguishable `Conflict::Unavailable` with **no** current revision or field diff (M0 Case 19). | `kor-data` conflict resolver | Probe current row without caller `Permit`; Case 19 leaks existence/fields of a newly confidential or moved ticket! |
| **Direct `assign(&mut t, &a)?` vs `assign::call(t_id, a_id).await?`** | Direct `assign(...)` is an ordinary in-memory function: no DB write, no `&Agent` read lock, no outbox entry. `assign::call(...)` opens the transaction *before* reading `Ticket` and `Agent`, locks/verifies `&Agent` read stability through commit, checks invariants, and writes outbox + receipt (M0 Cases 2 & 21). | Generated `approve` module -> `kor-data` | Skip `&Agent` lock/recheck on `assign::call`; concurrent `sam.on_shift = false` commits alongside assignment. |

### Changed owner scalar vs. per-agent `(AgentId, TicketId)` membership (M0 Cases 7, 8, 17)

On `Sam -> Jo` reassignment of an already-assigned ticket:

- At the **ticket row level**, `Ticket::assigned()` is `true -> true` (not `Entered`), and `active_owner` (`Some(Sam) -> Some(Jo)`) has `LinqR` `Delta::between == Some(Delta::Modified)`. A naive `on_enter(Ticket::assigned)` hook **misses reassignment to off-shift Jo**!
- At the **per-agent relationship level `(AgentId, TicketId)`**, `(Sam, Ticket)` transitions `true -> false` (`Exited`) and `(Jo, Ticket)` transitions `false -> true` (`Entered`).
- Keying entry checks on `(AgentId, TicketId)` (`new_active_owner != old_active_owner` with `new_active_owner == Some(jo)`, normalizing soft-deleted and non-`Assigned` rows to `None`) catches **assign, reassign, reopen, and restore** uniformly, ignores canceled `Sam -> Jo -> Sam` edits inside one transaction, and lets Jo clock out while holding `#41`.
- **Deadlock prevention note for M2 (`kor-postgres`):** When a transaction touches multiple parent keys (such as swapping two tickets between `Sam` and `Jo`), sort affected `AgentId`s in canonical byte order before acquiring `FOR NO KEY UPDATE` locks.

## 6. Beyond the list: one removal, one missing guarantee, one emergent capability

### 6.1 Accepted mechanism to remove: `kor::Rule<T>` / `kor::Question<T, K>` wrappers (`KOR-ADR-005`) and `app.entities::<(...)>()` tuples

1. **Remove `kor::Rule` and `kor::Question` wrapper newtypes:** Inspection of [query/source.rs:99](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/query/source.rs#L99) and [exec.rs:78](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec.rs#L78) shows `LinqR 0.4.0` already provides `LinqSource` and `AsyncExecutor`. Implementing `LinqSource<Entity = T, Family = AsyncAdapter>` on one zero-sized `kor::DataSource<T>` lets `Ticket::query(...)` return a **native `linqr::query::Query`** directly (with one `.watch()` extension trait), while `Ticket::rule(...)` returns a **native `linqr::ir::Rule<Ticket>`**. Deleting `kor::Rule` and `kor::Question` removes an entire wrapper layer that duplicated `LinqR` terminals.
2. **Remove manual `app.entities::<(Agent, Ticket)>()` type tuples:** If a domain has 14 entities and a contributor forgets to list the 15th in `app.entities::<(...)>()`, its invariants go unregistered! Have `#[entity]` emit a `pub fn register(m: &mut DomainModule)` hook (or register entities automatically from exposed rules, commands, and `m.entity::<T>()`), and fail closed in `kor-data` if a transaction touches an unregistered `#[entity]` type.

### 6.2 Important missing guarantee: Whole-row `Tracked<T>` query hydration and scoped referential integrity

1. **Hydrate `Tracked<T>` on all `WholeRow` entity queries (`KOR-ADR-004`, `KOR-ADR-005`):**
   - *Application example:*
     ```rust
     for mut todo in Todo::query(|t| !t.done).all().await? {
         todo.done = true;
         todo.save().await?;
     }
     ```
   - *Responsible layer:* `kor-data`'s `AsyncExecutor` implementation for `DataSource<T>`: in `WholeRow` mode, decode `(T, PersistenceStamp)` from the storage envelope and return `Vec<Tracked<T>>` / `Option<Tracked<T>>`; in `Projected` mode (`.select(...)`), return `Vec<Out>`.
   - *Sabotage test (new M0 Case 22):* Query two pending `Todo`s via `Todo::query(|t| !t.done).all().await?`, mutate both, and `.save().await?` each; returning untracked `Vec<Todo>` fails immediately with `Conflict::AlreadyExists`.
2. **Scoped referential integrity on declared `Id<Target>` edges (`KOR-ADR-008`):**
   - *Application example:* `let project = new!(Project { .. }); let task = new!(Task { project: Some(project.id), .. }); task.save().await?;` (forgot to save `project`, or `project` belongs to another tenant, or `project.delete().await?` soft-deletes a project that still has live tasks).
   - *Responsible layer:* `kor-data` commit pipeline verifies that every non-null `Id<Parent>` on a saved or restored child exists as a **live (`!__kor_deleted`) row in the same business scope** under shared parent read stability, and defaults parent `delete` / `hard_delete` to `OnDelete::Restrict` when live children exist across registered inverse edges.
   - *Sabotage test (new M0 Case 23):* Attempt saving `Ticket` referencing an unsaved, cross-tenant, or soft-deleted `AgentId`, and attempt soft-deleting `Agent` Jo while `#41` is still `Assigned` to her; removing scoped FK verification lets dangling or cross-tenant references commit.

### 6.3 Emergent capability from existing facts: automatic scope-prefixed partial SQL index synthesis

`linqr-store 0.4.0` already ships `IndexDialect::advise_indexes` ([advisor.rs:371](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/storage/linqr-store/src/sql/advisor.rs#L371)), and `KoR` already binds every relational `#[must]` plan, `#[on_enter]` predicate, `app.expose` query, `ScopeDimension` filter (`__kor_tenant`), and lifecycle filter (`__kor_deleted`) at `app.build()`.

In `probe_r6`, we fed the bound `StoredTicketRow` plans for `Agent::within_capacity` and `Ticket::needs_attention` directly into `IndexDialect::Sqlite.advise_indexes`. Without a single `#[index]` attribute on `Ticket`, `linqr-store` synthesized:

```sql
CREATE INDEX IF NOT EXISTS "idx_stored_ticket_rows___kor_tenant_assignee"
  ON "stored_ticket_rows" ("__kor_tenant", "assignee")
  WHERE "__kor_deleted" = 0 AND "assigned" = 1;

CREATE INDEX IF NOT EXISTS "idx_stored_ticket_rows___kor_tenant_priority"
  ON "stored_ticket_rows" ("__kor_tenant", "priority")
  WHERE "__kor_deleted" = 0 AND "assigned" = 0;
```

**Smallest application example where this pays off:** The exact 4-line `Agent::within_capacity` + `Tenancy` + `SoftDelete` support desk in `README.md`. At 100,000 tickets, an unindexed `within_capacity` count performs a table scan inside `BEGIN IMMEDIATE` on every `Ticket::save()`. Composing `KoR`'s bound plans with `linqr-store`'s existing `advise_indexes` creates exact partial covering indexes on managed tables (`kor-sqlite`, `kor-postgres`), audits missing indexes on brownfield tables (`StorageLifecycle::External`), and prints index coverage in `kor explain` with zero new domain annotations.

## 7. Ranked proposed changes and the one pre-implementation decision

1. **Hydrate `Tracked<T>` on all `WholeRow` queries and delete `kor::Rule` / `kor::Question` wrappers (`KOR-ADR-004`, `KOR-ADR-005`, new M0 Case 22).**
2. **Add scoped live-parent referential integrity (`OnDelete::Restrict` default) on `Id<Target>` edges, `KorEntity::proxy_key` for non-`id` business keys, and `#[references(Target)]` diagnostics for type-aliased FKs (`KOR-ADR-008`, new M0 Case 23).**
3. **Keep `Pii<T>` out of `ColumnType` and public `Queryable` columns (`#[linqr(skip)]` + private `StoredRow` via `StorageSeal`), enforcing `Clone::clone` instead of `Queryable::duplicate` (`KOR-ADR-003`, M0 Case 16).**
4. **Remove blanket `PolicyExt::policy()` upstream in `LinqR` (`HasPolicy` trait + `ProxyOf<Self>` in `rules.rs`) and merge cross-crate `DomainModule` policies in `KoR` (`KOR-ADR-009`, M0 Cases 13 & 20).**
5. **Enforce caller-`Permit`-gated conflict probing so revoked readers receive indistinguishable `Conflict::Unavailable` errors (`KOR-ADR-004`, `KOR-ADR-016`, M0 Case 19).**
6. **Adopt the ~25-line `kor::new!(Entity { ... })` helper (delegating to replay-pinned `kor::next_id()`) alongside ordinary literals (`KOR-ADR-007`, `KOR-ADR-012`).**
7. **Feed bound invariant, reaction, and exposure plans into `linqr_store::sql::IndexDialect::advise_indexes` for managed DDL and `kor explain` (`KOR-ADR-018`).**

**The single decision to settle before writing Milestone 0 code:** Lock in **`WholeRow` entity queries returning `Tracked<T>`** (item 1 above) alongside **`kor::new!(Entity { ... })`** (item 6). Both shape the return types of `kor-core`'s core execution traits and every single test in `M0.1` through `M0.7`.
