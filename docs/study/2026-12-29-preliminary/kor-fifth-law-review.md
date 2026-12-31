# Independent review · Architectural sufficiency and what KoR can leave out

29 December 2026 · Response to [kor-fifth-law-review-prompt.md](kor-fifth-law-review-prompt.md) and [kor-architectural-sufficiency.md](kor-architectural-sufficiency.md)

**Inspected baselines:** `kor` working tree on `main` (including the Fifth Founding Law in [VISION.md](../../../VISION.md#eight-founding-laws) and [kor-architectural-sufficiency.md](kor-architectural-sufficiency.md)); `LinqR 0.4.0` at `50987378027fc9f9a2c9c3369c6a391656bdfc83`; `.NET Koan 2.0` at `c7dd101a8e2854310fce9dab443704ae81515d3c`. Multi-crate compiler probes (`kor_core_probe`, `orders_domain`, `orders_consumer`) executed on `rustc 1.100.1 (20ddd0171 2026-11-25)` and `rustc 1.89.0`, then removed from `.tmp/`.

## Executive summary

### What changed my mind

1. **Withdraw `TransparentColumn` blanket conversions and nominal wrappers on explicit `#[key]` fields.** Both failure predictions in the follow-up brief are right: blanket `KeyArg`/`PartialEq` impls collide with same-type `LinqR` implementations (`E0119`), and `KeyArg<String> for Id<T>` lets an `Id<Currency>` pass a `Country` lookup whenever both wrap `String`. Explicit business keys (`#[key] pub code: String` or a user-declared `#[value] pub struct CountryCode(pub String)`) should be honored verbatim.
2. **Withdraw `#[on_change(assignee)]` field-change hooks.** Reopening a resolved ticket (`Resolved -> Assigned`) or restoring a soft-deleted ticket activates a retained `assignee: Some(jo)` without modifying the `assignee` field. Checking `Delta::Entered` on active assignment handles assignment, reassignment, reopen, and restoration through one comparison on `(original_active_row, final_active_row)`.
3. **Withdraw the boot-time `#[pii]` taint-analysis engine (`KOR-ADR-019`).** Neither proc-macros nor `app.build()` can track dataflow inside an arbitrary Rust helper `fn summarize(t: &Ticket) -> String`. Claiming whole-app flow verification at startup would overpromise while bloating `kor-core`.
4. **Withdraw $2^N$ tuple-dispatched commands and trait-dispatched dual rule methods.** Testing a 3-participant command and cross-crate consumer on `rustc 1.89.0` and `1.100.1` exposed real ergonomic damage: importing `use orders_domain::Order;` without a hidden generated trait broke `order.needs_review()` with `E0599`, while keeping `&mut Order` as an ordinary concrete function parameter gives free Rust `DerefMut` coercion from `&mut Tracked<Order>` and native `E0308` swap hints.

### What I still defend against over-pruning

1. **Keep nominal `Id<T>(Uuid)` for framework-generated UUIDv7 identities (`KOR-ADR-007`).** Removing `Id<T>` completely so all conventional entities share raw `Uuid` sacrifices a free compile-time guarantee. In our 3-participant command probe, `approve::call(policy.id, customer.id, order.id)` failed immediately at compile time with `error[E0308] ... help: swap these arguments`; with raw `Uuid`, it compiles silently and corrupts foreign keys or fails at runtime.
2. **Keep provenance-split `T::save` (absence required) vs `T::upsert` (explicit unobserved replacement), backed by a store-monotonic `__kor_rev` sequence (`KOR-ADR-004`).** Resetting `__kor_rev = 1` on `INSERT` violates [kor-architectural-sufficiency.md](kor-architectural-sufficiency.md#application-surface-and-identity)'s own requirement that reusing a deleted key must not validate an old stamp against a new lifetime.
3. **Keep parent conflict serialization on cross-entity transition guards as well as state invariants (`KOR-ADR-010`).** Reading `Agent::on_shift` when activating an assignment without serializing against `Agent` permits concurrent clock-out + reopen write skew under PostgreSQL MVCC.

### Most valuable new finding

**Replace attribute-only `#[pii] pub description: String` with a zero-cost value wrapper `Pii<T>` (`#[repr(transparent)] pub struct Pii<T>(T)`), and pair it with Rust's value/type namespace split for commands (`pub fn approve` + `pub mod approve`).**

- With bare `#[pii] String`, `dbg!(&ticket.description)`, `tracing::info!("{}", ticket.description)`, and arbitrary Rust helpers (`fn leak(t: &Ticket) -> String { t.description.clone() }`) bypass redaction completely. With `Pii<String>`, `rustc` enforces redaction and output restriction (`Pii<T>::map` -> `Pii<U>`, `DraftReply::infer` -> `Pii<DraftReply>`) across arbitrary Rust functions with `E0308` and zero taint engine.
- Because Rust places functions in the **value namespace** and modules in the **type namespace**, `#[command]` can leave `pub fn approve(order: &mut Order, customer: &Customer, policy: &CreditPolicy) -> Result<()>` completely untouched while emitting `pub mod approve { pub fn call(...), pub async fn preview(...), pub async fn submit(...) }` beside it. One `use orders_domain::approve;` imports both.

## 1. Independent baseline: the smallest KoR application worth maintaining

Before reading [kor-architectural-sufficiency.md](kor-architectural-sufficiency.md), we sketched the smallest maintainable `Todo` application adding one capability (`Tenancy`), counting every component that can stay absent:

```rust
use kor::prelude::*;

#[entity]
pub struct Todo {
    pub id: Id<Self>,
    pub title: String,
    pub done: bool,
}

impl Todo {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            id: Id::new(),
            title: title.into(),
            done: false,
        }
    }
}
```

```rust
// Usage with only kor-core, kor-data, kor-sqlite, and kor-tenancy compiled in:
let app = App::new(Sqlite::open("todos.db")?).with(Tenancy::required()).build()?;

app.in_tenant("acme", async {
    let mut first = Todo::new("Ship Milestone 0").save().await?;
    let mut stale = Todo::require(first.id).await?;

    first.done = true;
    first.save().await?; // commits next monotonic revision

    stale.title = "Overwrite from stale copy".into();
    assert!(stale.save().await.is_err()); // StaleRevision conflict
    Ok(())
}).await?;

// Cross-tenant isolation holds without touching Todo or save/require calls:
app.in_tenant("globex", async {
    assert!(Todo::find(id_from_acme).await?.is_none());
    Ok(())
}).await?;
```

**Guarantees that carry through:** pre-save UUIDv7 identity, compile-time `Id<Todo>` safety, per-instance optimistic concurrency, fail-closed tenant isolation (even across raw `tokio::spawn` tasks, which see no active tenant and fail with `MissingScope`), and clean restarts.

**Components completely absent from the binary and `Cargo.lock`:** `kor-web` (`axum`), `kor-mcp`, `kor-jobs` (Outbox tables and worker loop), `kor-stream` (`Router` and `KeyedView`), `kor-ai`, `kor-cli`, any construction macro (`Todo!` or `new!`), and any boot-time taint analyzer.

### Self-audit of our five earlier amendments under the Fifth Law

| Earlier amendment ([first-save review §6](KoR-application-experience-review.md#6-ranked-amendments-to-revision-5-and-milestone-0)) | Fifth-Law verdict | Concrete failure & fact owner | Cost if removed / simplified |
| --- | --- | --- | --- |
| **1. `KOR-ADR-004` (`T::save` requires absence; `Tracked<T>::save` requires `rev == R`; `T::upsert` explicit)** | **Keep** (plus store-monotonic `__kor_rev`) | Prevents unobserved `T` from clobbering committed edits or resurrecting deletions. Caller owns intent (`save` vs `upsert`); store owns current revision and tombstone state. | Merging `T::save` into upsert destroys optimistic concurrency for every natural-key or DTO-constructed write. |
| **2. `KOR-ADR-007` (Generic `Id<T>` + upstream `TransparentColumn` + `new!`)** | **Narrow** (Keep `Id<T>(Uuid)` for generated keys; **withdraw** `TransparentColumn` & `new!` requirement) | Prevents swapping `Id<Order>` and `Id<CreditPolicy>`. `LinqR` `HasKey` already owns explicit `#[key]` types (`String` or `#[value] CountryCode`). | Dropping `TransparentColumn` avoids `E0119` and `Id<Currency>` leaks; dropping `Id<T>(Uuid)` would lose compile-time UUID FK safety. |
| **3. `KOR-ADR-009` (`#[on_change(field)] #[must]` transition hook)** | **Replace** with active-membership `Delta::Entered` check | Prevents off-shift assignment across assign, reassign, reopen, and restore. Data reconciler already owns `(original_active, final_active)`. | Field-change hooks miss `Resolved -> Assigned` reopens and soft-delete restores; reusing `Delta::Entered` removes a bespoke hook mechanism. |
| **4. `KOR-ADR-019` (Boot-time `#[pii]` sensitivity taint engine)** | **Withdraw** engine; **replace** with `Pii<T>` value type + view inputs | Prevents `#[pii]` leaks to logs, helpers, cloud LLMs, and public views. Rust's type system owns value flow across arbitrary functions. | Cuts an unsound static flow analyzer from `kor-core` while closing `dbg!` / `Display` / helper leaks that attributes miss. |
| **5. `KOR-ADR-005` & `011` (Dual trait rules & $2^N$ tuple commands)** | **Replace** with inherent `#[rules]` + `pub fn cmd` / `pub mod cmd` pair | Preserves cross-crate `order.needs_review()`, `Deref` coercion on `&Tracked<T>`, and native `E0308` diagnostics. | Eliminates $2^N$ generated trait impls and cross-crate unimported-trait `E0599` errors; adds `::call` on managed ID execution. |

## 2. Five disputed architectural decisions

### 2.1 Identity, relationships, and construction

- **Blanket `TransparentColumn` check:** Verified broken. A blanket `impl<C: TransparentColumn> PartialEq<Val<C::Inner>> for Val<C>` overlaps `PartialEq<Val<T>> for Val<T>` (`E0119`), and `KeyArg<String> for Id<T>` allows `countries.find(currency_id)` when both keys wrap `String`. Leave all blanket cross-type conversions out of `LinqR`.
- **Where `kor-architectural-sufficiency.md` cuts too far:** Dropping `Id<T>` on generated UUIDs makes every conventional entity key a bare `Uuid`. In our 3-participant probe (`orders_consumer`), swapping two IDs in `approve::call(policy.id, customer.id, order.id)` produced:
  ```text
  error[E0308]: arguments to this function are incorrect
    --> orders_consumer/src/lib.rs:34:5
     | expected `Id<Order>`, found `Id<CreditPolicy>`
  help: swap these arguments
  ```
  With raw `Uuid`, that bug compiles without a warning.
- **Sufficient split:**
  1. Conventional entities keep a 16-byte `Copy` `Id<Self>` (`#[repr(transparent)] pub struct Id<T>(Uuid, PhantomData<fn() -> T>)`). Both sides of `Order.customer: Id<Customer>` and `Customer.id: Id<Customer>` have the exact type `Id<Customer>`, so joins compile with zero cross-type coercions.
  2. Explicit business keys (`#[key] pub code: String`) use the declared field type directly (`pub type KeyOf<T> = <T as HasKey>::Key`). When nominal separation between `"BR"` and `"USD"` matters, the author declares `#[value] pub struct CountryCode(pub String);`, which `LinqR`'s existing `#[linqr(transparent)]` already supports.
  3. Relationships are declared only when a field uses `Id<Target>` or carries `#[to(Target)]` (for explicit natural keys like `#[to(Country)] pub country: String`), so an unrelated `correlation_id: Uuid` never creates an accidental graph edge.
- **Preferred construction syntax:** Stop hiding `pub id: Id<Self>` behind macro magic when plain Rust literals are desired, or when `#[entity]` synthesizes `pub id: Id<Self>` for omitted `id`, construct directly with ordinary Rust:
  ```rust
  let todo = Todo {
      id: Id::new(),
      title: "Ship something useful".into(),
      done: false,
  };
  ```
  Every construction macro we tested (`Todo!`, `new!`) existed solely to work around `E0063` from a hidden `id` field. Writing `id: Id::new()` (or an author-written `Todo::new("Ship")`) uses zero macros, formats cleanly with `rustfmt`, works with IDE "Fill struct fields", and makes pre-save ID allocation explicit in source.

### 2.2 Save semantics, deleted lifetimes, and uncertain commits

Only the caller knows whether an untracked struct `Country { code: "BR".into(), .. }` is intended as a first creation or a blind overwrite. Neither the key `"BR"` nor the absence of a stamp proves permission to overwrite committed edits.

| Case | `entity.save().await?` (on untracked `T`) | `entity.upsert().await?` (on untracked `T`) | `tracked.save().await?` (on `Tracked<T>`) |
| --- | --- | --- | --- |
| **Import collides with edited natural key (`rev = 5`)** | **Refuses** (`Conflict::AlreadyExists`), returning `T` via `SaveError::recover()`. Protects `rev = 5`. | **Replaces** active row inside transaction: reads `rev = 5` pre-image, checks state/transition invariants, reconciles net outbox delta, commits monotonic `rev > 5`. | N/A (caller holds `stamp.rev == 5` -> updates cleanly; `stamp.rev == 4` -> `StaleRevision`). |
| **Soft-deleted record (`__kor_deleted = true`)** | **Refuses** (`Conflict::Deleted`); directs caller to `Entity::restore`. | **Refuses** (`Conflict::Deleted`); blind upsert cannot resurrect a soft-deleted row. | **Refuses** (`Conflict::Deleted`). |
| **Hard-deleted then recreated record** | **Inserts** new row with **store-monotonic `rev = next_seq()`** (never resetting to `1`). | **Inserts** new row with **store-monotonic `rev = next_seq()`**. | Old `Tracked<T>` from pre-delete lifetime (`stamp.rev == 1`) **fails** (`1 != next_seq()`). |
| **Uncertain commit (drop after worker admission)** | Pre-save `Id<T>` prevents duplicate rows under distinct IDs on retry, but retry sees `AlreadyExists` without proving who wrote it. | Safe to retry only if overwriting concurrent edits after the drop is acceptable. | Retry sees `StaleRevision` once the first attempt committed; requires operation receipt to distinguish own commit from peer edit. |

**Counterexample (the `rev = 1` ABA resurrection bug):** If `INSERT` always initializes `__kor_rev = 1`, then: (1) Worker A loads `Country("BR")` at `rev = 1`; (2) Worker B hard-deletes `"BR"`; (3) Worker C inserts a new `"BR"` at `rev = 1`; (4) Worker A calls `stale_br.save().await?`, matching `WHERE code = 'BR' AND __kor_rev = 1` and overwriting Worker C's record from a dead lifetime. Allocating `__kor_rev` from a store-monotonic `i64` sequence (`sqlite` monotonic counter / sequence table or Postgres `nextval`) closes this without adding a second lifetime column.

For true retry recovery across uncertain commits, neither `.save()` nor `.upsert()` suffices alone: callers needing at-most-once outcome recovery pass a durable operation ID (`kor::idempotent(op_id, ...)` or `approve::call_idempotent(op_id, ...)`), persisted atomically in the same transaction's receipt table.

### 2.3 Transitions: reopening, reassignment, restoration, and clocking out

Define active relationship membership between `Agent` and `Ticket` over active (non-soft-deleted) rows:

$$\text{active\_owner}(row) = \begin{cases} row.\text{assignee} & \text{if } \neg row.\text{deleted} \land row.\text{stage} = \text{Assigned} \\ \text{None} & \text{otherwise} \end{cases}$$

| Operation | `original` active owner | `final` active owner | `Delta` on `(Agent, Ticket)` | Required check |
| --- | --- | --- | --- | --- |
| Assign or reassign (`None -> Some(jo)` or `Some(sam) -> Some(jo)`) | `None` / `Some(sam)` | `Some(jo)` | `Entered(jo)` | Check & lock `jo.on_shift` + `jo.within_capacity` |
| **Reopen resolved ticket (`Resolved -> Assigned`, `assignee: Some(jo)` unchanged)** | `None` | `Some(jo)` | **`Entered(jo)`** | Check & lock `jo.on_shift` + `jo.within_capacity` |
| **Restore soft-deleted ticket (`deleted: true -> false`, `Assigned`, `Some(jo)`)** | `None` (tombstone is inactive!) | `Some(jo)` | **`Entered(jo)`** | Check & lock `jo.on_shift` + `jo.within_capacity` |
| Edit subject on active ticket already assigned to off-shift Jo | `Some(jo)` | `Some(jo)` | `Modified` (not `Entered`) | Allowed (`on_shift` not rechecked) |
| Jo clocks out (`jo.on_shift = false`) | unchanged across tickets | unchanged | none | Allowed |

**Three facts missing if a transition check inspects only `(original_struct: Option<T>, final_struct: Option<T>)`:**

1. **Envelope lifecycle state (`__kor_deleted` / scope movement):** For a soft-deleted row being restored, the raw stored struct already had `stage == Assigned` and `assignee == Some(jo)`. The reconciler must normalize any soft-deleted pre-image to `None` (absent from active business state) so restoration registers as `Delta::Entered`.
2. **Read-stability lock on the referenced `Agent` row:** `(original_ticket, final_ticket)` contains no `Agent` lock. Under PostgreSQL MVCC, if Transaction A reopens `#44` (reading `jo.on_shift == true`) while Transaction B clocks Jo out (`jo.on_shift = false`), both commit unless Transaction A acquires the shared parent conflict lock on `Agent(jo)` inside the transaction.
3. **Caller authority and operation reason when two verbs share a state pair:** Moving `Order::status` from `Pending` to `Cancelled` has the same `(original, final)` values whether triggered by customer cancellation or compliance fraud hold. Where permissions or side effects depend on *why* the transition happened, that belongs on an authorized `#[command]`, not on a state-pair diff.

### 2.4 Sensitive data: model echo and arbitrary Rust helpers

Suppose an LLM prompt summarizes `ticket.description` and echoes `"Customer SSN 123-45-6789 failed MFA"` verbatim, or an application helper writes `fn excerpt(t: &Ticket) -> String`.

| Mechanism | Prevents cloud egress? | Blocks model echo into public view? | Survives arbitrary Rust helper `fn(t: &Ticket)`? |
| --- | --- | --- | --- |
| **1. Restricted input view** (`DraftReply::infer(&PublicTicketView)`) | Yes (`description` absent) | Yes (model never saw `description`) | Yes, if `Ticket` itself lacks raw `String` access; fails when the prompt genuinely needs `description` to draft a helpful reply. |
| **2. Boot-time taint engine (`KOR-ADR-019`, withdrawn)** | Declarative paths only | Declarative paths only | **No.** Opaque inside any ordinary Rust function body, plus `dbg!(&ticket.description)` still leaks raw text. |
| **3. `Pii<T>` value type + restricted output (`Pii<DraftReply>`)** | Yes (`InferInput` on `Pii`-bearing structs requires local route) | **Yes (`E0308` on projecting `Pii<String>` into `String` view)** | **Yes.** Verified in `probe_fifth` on `1.89.0` and `1.100.1`. |

**Verified `probe_fifth` counterexample (`Pii<String>`):**

```rust
pub struct Ticket {
    pub id: Id<Self>,
    pub subject: String,
    pub description: Pii<String>, // Debug prints "[REDACTED]"; no Display or Deref!
    pub draft: Option<Pii<DraftReply>>,
}

// Arbitrary Rust helper cannot strip `Pii<...>` without `&PiiClearance`:
pub fn summarize_via_helper(t: &Ticket) -> Pii<String> {
    t.description.as_ref().map(|d| format!("{}: {}", t.subject, &d[..d.len().min(20)]))
}
```

Attempting `let public_summary: String = summarize_via_helper(&t);` or projecting `draft.summary` into `pub draft_summary: Option<String>` on a public `#[view]` fails directly in `rustc` with `error[E0308]: mismatched types (expected String, found Pii<String>)`. Releasing a summary to external readers requires an explicit, auditable boundary (`Pii::declassify(&clearance, verifier)`).

### 2.5 Call syntax: three-participant command and cross-crate diagnostics

We tested `approve(order: &mut Order, customer: &Customer, policy: &CreditPolicy)` across two crates (`orders_domain` and `orders_consumer`) on `rustc 1.89.0` and `rustc 1.100.1`:

1. **Why dual rule methods via a generated trait fail cross-crate ergonomics:** When `Order::needs_review()` was an inherent 0-arg associated function and `needs_review(&self) -> bool` lived on `trait OrderRules`, a downstream crate writing `use orders_domain::Order;` and `order.needs_review()` failed with:
   ```text
   error[E0599]: no method named `needs_review` found for struct `Order` in the current scope
   note: found the following associated functions; to be used as methods, functions must have a `self` parameter
   help: trait `OrderRules` which provides `needs_review` is implemented but not in scope
   ```
   **Fix:** Keep `LinqR`'s existing `#[rules]` design! Keep `pub fn needs_review(&self) -> bool` inherent on `Order` and inherent on `ProxyOf<Order>`. Both `order.needs_review()` and `Order::query(|o| o.needs_review())` work in every downstream crate with `use orders_domain::Order;` alone. When a standalone `Rule<Order>` descriptor is needed for `app.expose(...)` or `#[on_enter]`, pass `Order::rule(|o| o.needs_review())` (or a generated `Order::NEEDS_REVIEW` / `Order::rules::needs_review()`).
2. **Why `pub fn approve` + `pub mod approve` beats $2^N$ tuple dispatch:** Because Rust separates the value and type namespaces, `#[command]` can emit:
   - `pub fn approve(order: &mut Order, customer: &Customer, policy: &CreditPolicy) -> Result<(), KorError>` (the author's unmodified synchronous function in the value namespace), and
   - `pub mod approve { pub fn call(o: Id<Order>, c: Id<Customer>, p: Id<CreditPolicy>) -> ManagedCall<()>; ... }` (in the type namespace).

   Verified properties in `orders_consumer`:
   - Single import `use orders_domain::approve;` brings both `approve(...)` and `approve::call(...)` / `approve::preview(...)` / `approve::submit(...)` into scope.
   - Calling `approve(&mut tracked_order, &tracked_customer, &policy)?` works for all $2^3 = 8$ combinations of plain and `Tracked<T>` arguments via standard Rust `Deref` / `DerefMut` coercion with **zero generated trait implementations**.
   - Swapping `&policy` and `&customer` produces native `error[E0308]: expected &Customer, found &CreditPolicy ... help: swap these arguments` instead of an opaque tuple-trait bound error.

## 3. Beyond both reviews: further deduplication and emergent capabilities

1. **Eliminate KoR's parallel single-row invariant registry by lowering directly to `LinqR`'s `Policy<T>` ([rules.rs:193-253](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr-macros/src/rules.rs#L193-L253)):**
   - `LinqR 0.4.0` already compiles `#[must]` and `#[should]` into `T::policy() -> Policy<T>`, supporting single-row `validate(&row)`, pushed-down database violation queries (`source.audit(&T::policy())`, [terminals.rs:94](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec/terminals.rs#L94)), `Permit::from(policy.passing())`, and `linqr::verify` implication proofs.
   - Reusing `T::policy()` across `#[entity]`, `#[value]`, and `#[prompt]` means one mechanism powers pre-save single-row validation, `wasm32` client validation, `kor-ai` structured-output repair prompts (`Policy::explain`), and single-SQL brownfield table audits (`ParadigmShift`), leaving `kor-data` solely responsible for cross-entity and transition invariants.
2. **Emergent capability: field-level permitted conflict receipts on `StaleRevision`:**
   - When `Tracked<T>::save` matches `0` rows on `__kor_rev = R`, `kor-data` already reads the current row in `(scope, key)` to distinguish `StaleRevision` from `Deleted` or `NotFound`.
   - Composing that current row, the caller's proposed `T`, and the caller's read `Permit` produces a redacted **field-diff conflict receipt** (listing which permitted fields changed between `rev R` and `rev actual` while omitting `Pii<T>` and unpermitted columns), giving UIs and MCP agents actionable merge context with zero extra queries.
3. **Defend predicate-read serialization for query-dependent `async` commands (`KOR-ADR-010` / `011`):**
   - When an `async` command queries a population (for example, `Agent::query(|a| a.on_shift).first().await?` returning `None`, causing escalation), row locks on touched entities cannot prevent a concurrent transaction on PostgreSQL from inserting or activating an agent before commit. `kor-data` must track whether a transaction executed a population `Question` and require `SERIALIZABLE` isolation (or SQLite `BEGIN IMMEDIATE`) rather than pretending row-level parent locks serialize absence decisions.

## 4. Ranked changes to ADRs and Milestone 0 acceptance cases

1. **`KOR-ADR-004` (Monotonic revisions & provenance-split `.save()` / `.upsert()`):** Allocate `__kor_rev` from a store-monotonic `i64` sequence (never resetting to `1` on `INSERT`), keep `T::save` create-only (`INSERT` + `SaveError::recover()`), keep `Tracked<T>::save` revision- and key-immutable guarded, and add **M0 Case 15 (Hard-delete + recreate ABA):** prove a stale `Tracked<Country>` from before a hard-delete + recreate is rejected.
2. **`KOR-ADR-003` & Sensitive data (`Pii<T>` over `#[pii]` flow analysis):** Replace attribute-only `#[pii] String` and the proposed `KOR-ADR-019` flow engine with `Pii<T>` (`#[repr(transparent)]`, redacted `Debug`, no `Display`/`Deref`, local-only AI routing, `Pii<Output>` propagation). Add **M0 Case 16:** prove `Pii<T>` cannot format into logs or project into a public `#[view]` field without explicit clearance.
3. **`KOR-ADR-007` & `008` (`Id<T>(Uuid)` + verbatim `KeyOf<T>` + explicit `#[to(Target)]`):** Keep nominal `Id<T>(Uuid)` for generated conventional keys, honor explicit `#[key]` types directly via `KeyOf<T> = <T as HasKey>::Key` with zero blanket `TransparentColumn` conversions, and use plain Rust struct literals (`id: Id::new()` or `Todo::new(...)`) without construction macros.
4. **`KOR-ADR-009` & `014` (`Delta::Entered` transition guards + single-row `LinqR::Policy<T>` reuse):** Lower single-row `#[must]`/`#[should]` to `LinqR`'s `T::policy()`, normalize soft-deleted pre-images to `None` in `(original_active, final_active)`, and evaluate entry guards (`assign_only_on_shift`) on `Delta::Entered` under the target parent's transaction lock. Add **M0 Case 17:** prove reopening a resolved ticket and restoring a soft-deleted ticket both fail when the retained assignee is off shift, while clocking out succeeds.
5. **`KOR-ADR-005` & `011` (Inherent `#[rules]` + `pub fn cmd` / `pub mod cmd`):** Keep rule methods inherent via `LinqR` `#[rules]` and emit `pub mod <cmd> { call, preview, submit }` alongside unmodified `pub fn <cmd>(...)`.

## 5. Product decisions for the maintainer

1. **Explicit `pub id: Id<Self>` vs synthesized `pub id: Id<Self>`:** Seeing that hiding `id` is the sole reason ordinary `Todo { title, done }` literals fail `E0063`, do you want `pub id: Id<Self>` written explicitly in structs (100% WYSIWYG Rust structs, `Todo { id: Id::new(), .. }` everywhere) or still synthesized when omitted (using `Todo { id: Id::new(), .. }` or user-written `Todo::new(...)`)?
2. **Untracked `.save()` collision policy:** Confirm locking in `T::save` = create-only (`Conflict::AlreadyExists` on collision) and `T::upsert` = intentional unobserved create-or-replace (still refusing soft-deleted rows) before `M0.4` begins.
3. **Adopting `Pii<String>` in the type signature:** Confirm replacing `#[pii] pub description: String` with `pub description: Pii<String>` so Rust's type checker enforces redaction across `Debug`, `Display`, helper functions, AI outputs, and `#[view]` projections without a custom taint analyzer.
