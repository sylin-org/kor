# Independent review · KoR's first save and growing application experience

29 December 2026 · Response to [KoR-application-experience-review-prompt.md](KoR-application-experience-review-prompt.md) and [KoR-application-experience.md](KoR-application-experience.md)

**Inspected baselines:** `kor` working tree on `main` (uncommitted Milestone 0 specification); `LinqR 0.4.0` at `50987378027fc9f9a2c9c3369c6a391656bdfc83`; `.NET Koan 2.0` at `c7dd101a8e2854310fce9dab443704ae81515d3c`. Disposable multi-crate compiler and runtime probes executed on both `rustc 1.100.1 (20ddd0171 2026-11-25)` and `rustc 1.89.0` against local `linqr` and `linqr-wire`, then removed from `.tmp/`.

## Verdict and the first decision to settle

**Verdict: Adopt the Todo-first progressive arc, implicit UUIDv7 entity identity, explicit `#[key]` natural keys, and `.save()` as the everyday persistence verb, with three substantive corrections before Milestone 0 code starts.**

**The single decision to make first: do not make untracked `.save()` perform an unconditional upsert.**

The [companion note](KoR-application-experience.md#3-what-save-promises) proposes that `.save()` on a supplied key should upsert while `.save()` on a loaded entity preserves observed concurrency guarantees. Those two goals contradict each other. Once an untracked `Country { code: "BR".into(), name: "Brasil".into() }` (or a deserialized `Todo` carrying an existing ID) can overwrite a committed row at revision 8 without ever having observed revision 8, optimistic concurrency is advisory rather than guaranteed. `.NET Koan` ships this exact flaw today in [EntityInterceptorPipeline.Mutations.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/Interceptors/EntityInterceptorPipeline.Mutations.cs#L162-L206): an untracked instance starts with `Version == 0` (`isInitial == true`), skips `ConditionalReplace`, resets `Version` to `1`, and overwrites committed edits or resurrects soft-deleted rows.

Rust already gave KoR the clean separation that C# lacked: `T` (an unobserved domain value) and `Tracked<T>` (a domain value bound to an observed `PersistenceStamp`).

- Calling `.save().await?` on an **untracked `T`** should always require absence in the active scope (`rev 0 -> 1`), whether the key is a pre-generated UUIDv7 or a supplied business key `"BR"`.
- Calling `.save().await?` on a **`Tracked<T>`** should always perform a revision-guarded update (`rev R -> R + 1`) and refuse primary-key mutation.
- Intentional unobserved create-or-replace (such as idempotent ISO country seeding) should use **`.upsert().await?`**, which evaluates invariants and net transitions against the stored pre-image while still refusing to resurrect soft-deleted rows without restore authority.

Under this split, `.save()` remains the everyday verb for 95% of application code (first creation on `T`, subsequent saves on `Tracked<T>`), `.insert()` and `.update()` become largely redundant aliases, and no ordinary `.save()` can ever clobber concurrent work or revive a deleted record.

## 1. Would you choose KoR?

### What the two current openings promise and what worries a reader six months later

1. **[.NET Koan README](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/README.md) and [samples/quickstart/app.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/quickstart/app.cs):**
   - *First-minute appeal:* Very strong. Twenty-seven lines boot an SQLite-backed HTTP API with zero project ceremony; restarting the process and reading back the saved `Todo` proves durability in 30 seconds.
   - *Six-month worries confirmed in source:* First, optimistic concurrency is opt-in rather than inherent: the README snippet ([README.md:17-24](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/README.md?plain=1#L17-L24)) has no concurrency token, and the quickstart only gets `ETag` / CAS protection because [app.cs:22](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/quickstart/app.cs#L22) manually adds `[Version] public long Version { get; set; }`. Second, `EntityController<Todo>` publishes every public property unless sensitive fields are decorated ahead of time. Third, silent client-side filter fallbacks (`ClrFilter`) and partial sequential commits (`TransactionGuarantee.Coordinated`) defer failure discovery from startup to production load.
2. **[Revision 5 README excerpt](kor-revision-5-record.md#assignment-in-the-former-readme):**
   - *Six-month confidence:* High. It leads with cross-entity invariants, `Tracked<T>`, atomic commands, net-committed outbox reconciliation, and governed views.
   - *First-minute failure:* It starts at Month 6 instead of Minute 1. A newcomer has to read two thesis paragraphs, two relational tables, an enum, two structs with explicit `pub id: Id<Self>`, and a relational join-count invariant before seeing one entity saved and reloaded.

### Proposed first screen of the KoR README

> # KoR
>
> Start with a Rust struct. Save it, query it, and add capabilities as your application grows without rewriting the domain code you started with.
>
> ```rust
> use kor::prelude::*;
>
> #[entity]
> pub struct Todo {
>     pub title: String,
>     pub done: bool,
> }
>
> #[kor::main]
> async fn main() -> kor::Result<()> {
>     let mut todo = new!(Todo {
>         title: "Ship something useful".into(),
>         done: false,
>     })
>     .save()
>     .await?;
>
>     let pending = Todo::query(|t| !t.done).all().await?;
>     assert_eq!(pending.len(), 1);
>
>     todo.done = true;
>     todo.save().await?;
>     Ok(())
> }
> ```
>
> Run `cargo run`, stop the process, and look up `Todo::require(todo.id).await?` on the next run. The item is still persisted in SQLite, `todo.id` was a typed UUIDv7 (`Id<Todo>`) before the first database call, and concurrent edits to stale copies already fail closed with a revision conflict even though `Todo` declares no `id` or `version` fields.
>
> ### Add tenancy, privacy, and governed endpoints
>
> Six weeks later, multiple organizations share the service and tasks gain private notes plus a reusable rule:
>
> ```rust
> #[entity]
> pub struct Todo {
>     pub title: String,
>     #[pii]
>     pub notes: Option<String>,
>     pub done: bool,
> }
>
> #[entity]
> impl Todo {
>     pub fn pending(&self) -> bool {
>         !self.done
>     }
> }
>
> #[view(Todo)]
> pub struct PublicTodo {
>     pub id: Id<Todo>,
>     pub title: String,
>     pub done: bool,
> }
>
> pub fn work(app: &mut DomainModule) {
>     app.expose(Todo::pending())
>         .allow_role(Role::Member)
>         .select::<PublicTodo>()
>         .http()
>         .mcp("Open tasks for the current organization")
>         .stream();
> }
> ```
>
> Enabling `Tenancy` at host startup scopes the original `todo.save().await?` and `Todo::pending()` calls to the active organization without editing either call. `#[pii]` redacts `notes` in `Debug` logs, and `PublicTodo` keeps `notes` off HTTP, SSE, OpenAPI, and MCP schemas.
>
> ### Add search that inherits every prior guarantee
>
> Add `#[searchable]` to `title`:
>
> ```rust
> #[entity]
> pub struct Todo {
>     #[searchable]
>     pub title: String,
>     #[pii]
>     pub notes: Option<String>,
>     pub done: bool,
> }
> ```
>
> `Todo::pending().search("ship").await?` (along with the projected HTTP and MCP search operations) automatically inherits active `Tenancy` isolation, `Role::Member` admission, soft-delete visibility, and `PublicTodo` field redaction. If someone accidentally writes `#[searchable]` or cloud `#[embed]` on `#[pii] notes`, `app.build()` refuses to start and names the policy violation.

### Ceremony removed from Revision 5's developer surface

1. **No `pub id: Id<Self>` boilerplate on conventional entities:** Omitting `id` synthesizes `pub id: Id<Todo>` backed by UUIDv7.
2. **No `rule!(Todo::pending)` macro:** Verified in `rustc 1.89.0` and `1.100.1` (Section 5.3), one `pub fn pending(&self) -> bool` declaration provides `todo.pending()` on instances, `|t| t.pending()` inside `LinqR` query closures, and `Todo::pending()` returning `kor::Rule<Todo>` for `.await?`, `.watch().await?`, and `app.expose(...)`.
3. **No `assign::apply(...)` sub-module ceremony:** Verified in `rustc 1.89.0` and `1.100.1` (Section 5.3), tuple-trait dispatch allows `assign(&mut ticket, &agent)?` for synchronous domain evaluation and `assign(ticket_id, agent_id).await?` (plus `.preview().await?` and `.submit().await?`) under one function name.
4. **No `app.entities::<(Agent, Ticket)>()` turbofish lists or `AllOrError { max_rows: 500 }` boilerplate on basic exposures:** `app.expose(Todo::pending())` already knows the entity type from `Rule<Todo>`, and `.stream()` uses a safe bounded default while `.stream_bounded(n)` customizes it.

## 2. How entity construction and identity should work

### Observed `.NET Koan` behavior (`c7dd101a8`)

- **Precedence:** [EntityDescriptor.cs:404-406](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Model/EntityDescriptor.cs#L404-L406) and [IdentityName (lines 962-970)](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Model/EntityDescriptor.cs#L962-L970) select the first public property carrying `[Identifier]`, falling back to `Id`. Because C# entities usually inherit `Entity` ([Entity.cs:49-60](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Model/Entity.cs#L49-L60)), declaring `[Identifier] public string Code` on a subclass leaves an unused `public string Id` property on the CLR object unless the developer switches base classes to `Entity<TKey>` or `IEntity<TKey>`.
- **Timing:** `Entity.Id` generates `Guid.CreateVersion7().ToString()` lazily on first property read ([Entity.cs:57](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Model/Entity.cs#L57)). If `Id` was explicitly set to `""`, whitespace, or `Guid.Empty`, [IdentityWriteStamp.cs:11-19](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/IdentityWriteStamp.cs#L11-L19) invokes [BuildEnsureIdentity (EntityDescriptor.cs:1022-1044)](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Model/EntityDescriptor.cs#L1022-L1044) at write priority `0` to populate a fresh ID before downstream stamps run.

### Compiler comparison of Rust construction candidates (`rustc 1.89.0` and `1.100.1`)

When `#[entity]` expands `Todo` to include `pub id: Id<Todo>`, an unassisted literal `Todo { title: ..., done: false }` fails with `E0063` because Rust attribute macros on `struct Todo` cannot rewrite struct literals in other modules or crates.

| Candidate | Compiler & DX result | Verdict |
| --- | --- | --- |
| **`new!(Todo { title: ..., done: false })`** (single 6-line macro in `kor::prelude::*`) | **Passed on `1.89.0` and `1.100.1`.** Works with unqualified (`Todo`) and module-qualified (`domain::todos::Todo`) paths across crates, causes zero crate-root symbol collisions, preserves IDE field completion inside `{ ... }`, emits native `error[E0063]: missing field 'title' in initializer of 'Todo'` when a required field is added later, and accepts explicit `id: custom_id` overrides. | **Recommend as primary sugar for conventional entities** |
| **Plain Rust struct literal** (`Country { code: "BR".into(), name: "Brazil".into() }` or `Todo { id: Id::new(), ... }`) | **Passed on `1.89.0` and `1.100.1`.** When `#[key]` is present on `Country::code`, `#[entity]` suppresses `pub id`, so `Country { ... }` is an ordinary Rust literal with zero macro. With generic `pub struct Id<T>` (Section 4), `id: Id::new()` also infers `T` without turbofish. | **Keep 100% supported alongside `new!`** |
| **`Todo! { title: ..., done: false }`** (per-entity generated macro) | **Two structural Rust flaws confirmed in probes:** (1) non-`#[macro_export]` macros fail cross-crate re-export with `error[E0364]`; (2) `#[macro_export]` macros emitted by `#[entity]` do not know their enclosing module path, so `domain::todos::Todo! { ... }` without importing `Todo` fails with `error[E0422]`, and two modules in one crate defining `#[entity] pub struct Item` collide at the crate root (`E0428`). | **Reject** |
| **`Todo { title: ..., ..Default::default() }`** | Silently masks newly added required business fields (`String` becomes `""`, `i64` becomes `0` instead of `E0063`), and cannot compile at all once an entity adds a required relationship (`project: Id<Project>`) or a domain enum without an obvious default. | **Reject** |
| **Generated positional `Todo::new(...)`** | Breaks or risks silent argument swaps when two fields share a type (`subject: String, description: String`) or as optional fields accumulate. Reserve `Todo::new` / `Ticket::open` for author-written domain constructors. | **User-authored only** |

### Recommended construction calls and pre-save relationship rules

```rust
// 1. Conventional entity (UUIDv7 generated eagerly at construction via kor::id()):
let project = new!(Project {
    name: "Launch KoR".into(),
});

// 2. Pre-save relationship wiring (`Id<Project>` wraps Uuid and implements Copy):
let task = new!(Task {
    project: project.id,
    title: "Write the quickstart".into(),
});

// 3. Explicit natural key (`#[key]` suppresses `id`; plain Rust literal works directly):
let brazil = Country {
    code: "BR".into(),
    name: "Brazil".into(),
};

// 4. Passing `&Agent` before persistence:
fn assign_in_memory(ticket: &mut Ticket, agent: &Agent) {
    ticket.assignee = Some(agent.id); // Copy for UUID/int keys; agent.entity_id() clones String keys
}
```

**Identity timing and command replay:** `new!(...)` expands omitted `id` to `::kor::id()`, which draws a real monotonic UUIDv7 outside managed frames and draws from the frame-pinned deterministic ID generator inside `#[command]` and `kor::sim`. On a conflict replay of a `#[command]`, the frame resets its deterministic counter so retried constructions produce consistent sequence semantics without leaking uncommitted side effects.

**Required natural-key invariants and diagnostics:**

- Conflicting declarations (both `pub id` and `#[key]` on another field, or multiple `#[key]` fields before composite-key support lands) emit a compile-time macro error pointing at both spans.
- Empty or whitespace-only `String` business keys (`Country { code: "  ".into(), .. }`) are refused before storage execution (`StorageError::Value` / `ValidationRefusal::EmptyKey`), never silently replaced with a generated UUID as `.NET Koan`'s `BuildEnsureIdentity` ([EntityDescriptor.cs:1029-1031](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Model/EntityDescriptor.cs#L1029-L1031)) does for blank `string` keys.

## 3. What `.save()` guarantees

### Save and mutation decision table

| Situation | Receiver & call | Information justifying decision | Required behavior & outcome |
| --- | --- | --- | --- |
| **1. Fresh conventional entity** | `todo: Todo` -> `todo.save().await?` | Unobserved (`T`), `Id<Todo>` generated pre-save | Atomic `INSERT` in active `ExecutionScope` with `rev = 1`, `__kor_deleted = false`. Returns `Ok(Tracked<Todo>)` at `rev = 1`. On UUID collision or duplicate save of a cloned `Todo`, returns `Err(SaveError { value: todo, error: Conflict::AlreadyExists })`. |
| **2. Fresh natural-key entity** | `br: Country` -> `br.save().await?` | Unobserved (`T`), caller supplied `code = "BR"` | Validates non-empty key, checks invariants, atomic `INSERT` in active scope at `rev = 1`. If `"BR"` already exists (active or soft-deleted), refuses (`Conflict::AlreadyExists` or `Conflict::Deleted`) and returns `br` inside `SaveError<Country>` rather than overwriting unobserved state. |
| **3. Detached supplied ID (HTTP DTO, seed, import)** | `detached: Todo` -> `detached.save().await?` vs `detached.upsert().await?` | Unobserved (`T`); caller holds no `PersistenceStamp` | `.save()` treats it identically to rows 1-2 (requires absence; never overwrites an existing row). Intentional blind create-or-replace requires explicit **`.upsert().await?`** (and `WriteReplace` permission when exposed), which loads any active pre-image inside the transaction, advances `rev = prior_rev + 1`, evaluates transition and state invariants, and reconciles net outbox deltas. |
| **4. Tracked edit** | `mut todo: Tracked<Todo>` -> `todo.save().await?` | `PersistenceStamp { key, rev: R, route, scope }` | Verifies `ExecutionScope` matches `stamp.scope` and `todo.entity_id() == stamp.key`. Runs `UPDATE ... WHERE scope = $s AND id = $k AND __kor_deleted = false AND __kor_rev = $R` setting `__kor_rev = R + 1`. Advances `stamp.rev` only upon commit. |
| **5. Stale clone** | `let mut b = a.clone(); a.save().await?; b.save().await?;` | Both `a` and `b` carry `stamp.rev == 7`; `a` advances DB to `8` | `a.save()` commits `rev = 8`. `b.save()` matches `0` rows on `__kor_rev = 7`, probes `(scope, key)`, sees `rev == 8`, leaves `b`'s stamp at `7`, and returns `Err(Conflict::StaleRevision { expected: 7, actual: 8 })`. |
| **6. Soft-deleted row** | `T::save()`, `T::upsert()`, or `Tracked<T>::save()` against `__kor_deleted = true` | Storage probe finds `(scope, key)` with `__kor_deleted = true` | **All three refuse** with `Err(Conflict::Deleted)` and remedy `"call Entity::restore(id) under restore authority"`. Neither `.save()` nor `.upsert()` can resurrect a soft-deleted row. |
| **7. Changed primary key** | `tracked_country.code = "PT".into(); tracked_country.save().await?` | `tracked_country.entity_id() != stamp.key` (`"PT" != "BR"`) | Refused immediately before SQL execution with `Err(ValidationRefusal::ImmutableKey { original: "BR", attempted: "PT" })`. Prevents silently inserting a fork under `"PT"` while stranding `"BR"`. |
| **8. Explicit `.insert()` / `.update()` / `.upsert()`** | `T::insert(self)`, `Tracked<T>::update(&mut self)`, `T::upsert(self)` | Explicit existence intent | `T::insert` is an explicit alias for `T::save` (absence required); `Tracked<T>::update` is an explicit alias for `Tracked<T>::save` (observed `rev == R` required); `T::upsert` is the sole unobserved create-or-replace verb on active rows. |

### Concrete failure trace (untracked upsert clobber) and the smallest fix

Consider what happens if untracked `.save()` upserts supplied keys (as `.NET Koan` currently does in [EntityInterceptorPipeline.Mutations.cs:185-206](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/Interceptors/EntityInterceptorPipeline.Mutations.cs#L185-L206)):

```rust
// T1: Steward loads Brazil at rev = 4 and records a compliance restriction.
let mut steward_br = Country::require("BR").await?;
steward_br.tax_hold = true;
steward_br.save().await?; // commits rev = 5

// T2: Background catalog job or form handler builds an untracked struct and calls .save():
let import_br = Country { code: "BR".into(), name: "Brazil".into(), tax_hold: false };
import_br.save().await?; // BUG if untracked .save() upserts: overwrites tax_hold = false without observing rev = 5!
```

**Smallest fix:**

1. Make `T::save(self)` compile to an absence-checked `INSERT` (`Conflict::AlreadyExists` if `(scope, key)` exists), returning `Result<Tracked<T>, SaveError<T>>` where `SaveError<T>` implements `From<SaveError<T>> for kor::Error` (so `?` works unchanged) and `.recover(self) -> (T, kor::Error)` (so interactive callers keep ownership of unsaved edits on failure).
2. Verified in Probe E on `rustc 1.100.1` and `1.89.0`: having `T::save(self)` and `Tracked<T>::save(&mut self)` coexist via `Deref<Target = T>` produces clean diagnostics. Forgetting `mut` on `let todo = todo.save().await?; todo.save().await?;` does not fall through `Deref` to `T::save(self)`; `rustc` emits `error[E0596]: cannot borrow 'todo' as mutable, as it is not declared as mutable`.
3. Because `new!(Todo { ... })` fixes `todo.id` *before* the first `.save()`, retrying `todo.save()` after a dropped connection or task cancellation cannot insert duplicate rows under distinct UUIDs; pairing `#[command]` or `save_with_key(idempotency_key)` with the transactional outbox receipt table makes retries idempotent across uncertain commits.

## 4. Where the machinery should live (`KoR` vs. upstream `LinqR`)

### End-to-end trace of `UUID` (`Id<Todo>`) and `String` (`Country` / `Id<Country>`) on `LinqR 0.4.0`

Our disposable workspace `probe_dx` implemented a **single generic `#[repr(transparent)] pub struct Id<T: EntityIdentity + ?Sized>(pub T::Raw, PhantomData<fn() -> T>)`** against unmodified `LinqR 0.4.0` (`50987378`) and `linqr-wire 0.4.0`, and tested both `rustc 1.89.0` and `rustc 1.100.1`:

1. **Generic `Id<T>` already works against `LinqR 0.4.0`'s public traits:** Every trait emitted by [transparent.rs:248-498](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr-macros/src/derive/transparent.rs#L248-L498) (`ColumnType`, `Field`, `OptionalField`, `RuleOutput`, `Measure`, `IntoScalar`, `Argument`, `OrdSem`, `PartialEq<Val<Id<T>>>`, `PartialOrd<Val<Id<T>>>`, plus blanket `FromRow`) is public in `linqr 0.4.0`. We do **not** need `#[entity]` to generate separate `TodoId`, `AgentId`, `ProjectId`, and `CountryId` structs (`KOR-ADR-007` in Revision 5 can simplify to one generic `kor::Id<T>` type, with `Id::new()` inferring `T` cleanly!).
2. **`HasKey` and `.find()` (`struct_derive.rs:444-474`, `terminals.rs:14-49`):**
   - For `Todo` (`pub id: Id<Todo>` wrapping `Uuid`), `HasKey::Key` is `Id<Todo>`. Both `todos.find(todo_id)` and `todos.find(&todo_id)` compiled and passed on `1.89.0` and `1.100.1`, while `todos.find(project_id)` failed at compile time.
   - For `Country` (`#[key] pub code: String`) and `Currency` (`#[key] pub code: String`), keeping `pub code: String` on `Country` preserves native `String` field access while `Id<Country>` and `Id<Currency>` remain distinct nominal types on foreign keys (`Office.country: Id<Country>`). Adding `impl<T: EntityIdentity<Raw = String>> KeyArg<String> for Id<T>` and `KeyArg<Id<T>> for &str` enabled `countries.find("BR")` and `countries.find(country_id)`.
3. **Three concrete seams exposed by the probe where upstream `LinqR` changes pay off across the whole stack:**

| Seam | Observed `LinqR 0.4.0` behavior | Recommended upstream `LinqR` change |
| --- | --- | --- |
| **1. Joining `Country.code: String` with `Office.country: Id<Country>`** | Probe A failed with `error[E0277]: can't compare Val<Id<Country>> with Val<String>`. Rust's orphan rules forbid `kor-core` from implementing `PartialEq<Val<String>> for Val<Id<Country>>` because both `PartialEq` and `Val` are foreign to `kor-core`. | Add a 15-line `pub trait TransparentColumn: ColumnType { type Inner: ColumnType; const REFERENCE: Option<&'static str> = None; }` in `core/linqr` with blanket `Field`, `OptionalField`, `KeyArg`, and `PartialEq<Val<C::Inner>> for Val<C>` impls. This lets `Country.code` stay `String` while joining and comparing seamlessly against `Id<Country>` and `&str`, and shrinks [transparent.rs](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr-macros/src/derive/transparent.rs#L91-L498) from ~350 lines of per-type macro output to 5 lines. |
| **2. Optional relationship joins (`Option<Id<Parent>>`)** | [join/tree.rs:396-401](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/join/tree.rs#L396-L401) rejects `equality_key_pairs` whenever `expr.schema.col(a).nullable \|\| expr.schema.col(b).nullable`, blocking `.with()`, `.without()`, and non-residual equijoins on `Option<Id<Agent>>`. | Relax `equality_key_pairs` in `core/linqr/src/join/tree.rs` to require **at least one** non-nullable side (parent primary keys are always non-null, so `NULL == NULL` never arises when joining a non-null PK to `Option<Id<Parent>>`) and recognize `opt_fk.is_some_and(\|k\| k == pk)`. |
| **3. Wire & MCP foreign-key schemas** | In `probe_dx`, `linqr-wire` ([schema.rs:115-190](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/src/schema.rs#L115-L190)) emitted `{"format":"uuid","type":"string"}` for `Office.id`, and plain `{"type":"string"}` (including `contains`/`icontains` substring operators!) for `Office.country: Id<Country>`, with no target-entity metadata. | Read `TransparentColumn::REFERENCE` (or a `ColumnDef` schema note) in `linqr-wire/src/schema.rs` to emit `"x-linqr-reference": "Country"` automatically, and allow opaque identifier columns to restrict default wire operators to equality / `in`-list / ordering unless substring matching is explicitly permitted. |

## 5. Hidden architectural opportunities

### 5.1 Separate state invariants from transition invariants (the off-shift agent trap)

Look at what happens in the support desk domain when business policy requires:

1. An agent cannot hold more active tickets than `capacity` (**condition on committed state**).
2. A ticket may only be newly assigned to an agent who is currently `on_shift` (**condition on a state transition**).

In Revision 5's [README excerpt](kor-revision-5-record.md#assignment-in-the-former-readme), `ensure!(agent.on_shift, "agent is off shift")` lived inside `#[command] pub fn assign(...)`. That violates KoR's third founding law (path-independent correctness): a caller writing `ticket.assignee = Some(off_shift_agent.id); ticket.stage = Stage::Assigned; ticket.save().await?;` bypasses the command and assigns the ticket to an off-shift agent who has spare capacity.

Putting `agent.on_shift` into a state `#[must]` invariant fails in the opposite direction: as soon as Jo's shift ends at 17:00, `jo.on_shift = false; jo.save().await?;` is refused because she still owns unresolved tickets from earlier in the day.

**Opportunity:** KoR's transaction ledger already computes `(original_committed_row, final_proposed_row)` for net-committed outbox reconciliation. Expose **declarative transition invariants** (`#[on_change(assignee)] #[must]` or a `prior: Option<&Self>` parameter on `#[must]`) over that exact pair:

```rust
#[entity]
impl Ticket {
    /// New assignments must target an on-shift agent.
    #[on_change(assignee)]
    #[must]
    fn assign_only_on_shift(&self) -> bool {
        self.assignee_agent().is_none_or(|a| a.on_shift)
    }
}
```

Now:

- Direct `.save()`, `#[command] fn assign`, HTTP endpoints, MCP tools, and imports all refuse assigning a ticket to an off-shift agent.
- Jo clocking out (`jo.on_shift = false; jo.save().await?;`) succeeds because `Ticket::assignee` did not change.
- Editing `ticket.priority` on Jo's ticket while she is off shift succeeds because `prior.assignee == current.assignee`.
- The concurrency planner only acquires a read-stability lock on `Agent::on_shift` when a write actually mutates `Ticket::assignee` to `Some(agent_id)`.

| Concept | Question it answers | Evaluated against |
| --- | --- | --- |
| **Rule** (`pub fn pending(&self) -> bool`) | Which rows qualify? | Single row or population |
| **State invariant** (`#[must] fn(&self) -> bool`) | What must hold in every committed state? | Proposed committed state in business scope |
| **Transition invariant** (`#[on_change(...)] #[must]`) | Which state changes are legal? | `(original_committed_row, final_proposed_row)` |
| **Command** (`#[command]`) | How do we coordinate a multi-entity operation or external verb? | Participating `&T` and `&mut T` instances |

### 5.2 Compile-time and boot-time sensitivity taint propagation (`#[pii]` laundering)

Revision 5's own canonical support-desk example contains a subtle privacy leak ([archived support example](kor-revision-5-record.md#private-input-and-public-draft-in-the-former-example)):

1. `Ticket::description` is marked `#[pii]`.
2. `Ticket::prepare_reply` calls `DraftReply::infer(self).await?` (which reads `self.description`) and stores the result in `Ticket::draft: Option<DraftReply>`, which is **not** marked `#[pii]`.
3. `#[view(Ticket)] pub struct AttentionItem` projects `#[select(draft.summary)] pub draft_summary: Option<String>` onto HTTP, SSE, OpenAPI, MCP tools, and unredacted `Debug` logs. Customer PII from `description` is summarized by an LLM and published externally without a `#[pii]` gate.

**Opportunity:** Treat field sensitivity (`Public < Privileged < Pii < Secret`) as a **taint lattice verified by the constitution compiler at `app.build()`**:

- Every `#[prompt]` inference (`DraftReply::infer(...)`), `#[embed("...")]` template, `#[searchable]` index, and `#[view]` `#[select(...)]` path inherits `max(sensitivity(inputs))`.
- Passing `&Ticket` (containing `#[pii] description`) into `DraftReply::infer` taints `DraftReply` as `#[pii]` unless `DraftReply::infer` takes a non-PII `#[view(Ticket)]` input!
- Storing a `#[pii]`-tainted output into an unmarked field (`pub draft: Option<DraftReply>`) or projecting a `#[pii]` field into an externally exposed `#[view]` without explicit `#[declassify(pii, reason = "...")]` (backed by a policy permit or local PII-redaction verifier) fails `app.build()` with the full provenance chain (`Ticket::description [pii] -> DraftReply::infer -> Ticket::draft -> AttentionItem::draft_summary -> MCP`).

### 5.3 Three compiler-verified surface simplifications (`rustc 1.89.0` and `1.100.1`)

All three simplifications hypothesized in Section 4 of [KoR-application-experience.md](KoR-application-experience.md#4-the-rust-design-question-we-have-not-settled) passed end-to-end compilation and execution in `probe_dx` on both `rustc 1.89.0` and `rustc 1.100.1`:

1. **Dual `todo.pending()` and `Todo::pending()` without `rule!(...)`:** Rust's method-call resolution skips inherent associated functions that lack a `self` receiver during dot-call lookup. Generating `pub fn pending() -> kor::Rule<Todo>` inherently on `Todo` alongside a prelude-exported trait `TodoRules { fn pending(&self) -> bool; }` implemented for both `Todo` (covering `&Todo` and `&Tracked<Todo>` via `Deref`) and `ProxyOf<Todo>` (covering `|t| t.pending()`) works with zero ambiguity.
2. **Unified `assign(&mut ticket, &agent)?` and `assign(ticket_id, agent_id).await?`:** Generating a hidden argument-tuple trait (`AssignCall`) implemented for `(&mut Ticket, &Agent)`, `(&mut Tracked<Ticket>, &Tracked<Agent>)`, `(&mut Tracked<Ticket>, &Agent)`, and `(Id<Ticket>, Id<Agent>) -> ManagedCall<Out>` lets one function serve synchronous unit tests, atomic execution, `.preview().await?`, and `.submit().await?`.
3. **Single generic `kor::Id<T>` replacing per-entity generated `TodoId` structs:** Eliminates generated ID struct clutter, enables `Id::new()` without turbofish, and keeps `Id<Country>` and `Id<Currency>` distinct at compile time even when both wrap `String`.

## 6. Ranked amendments to Revision 5 and Milestone 0

1. **Amend `KOR-ADR-004` (Save & provenance contract):** Make `T::save(self) -> Result<Tracked<T>, SaveError<T>>` require absence (`INSERT` at `rev = 1`), `Tracked<T>::save(&mut self)` require `rev == R` and immutable primary key, and `T::upsert(self)` serve as the explicit unobserved create-or-replace verb (still refusing soft-deleted tombstones). Add M0 gate tests for untracked natural-key collision recovery (`SaveError::recover()`), soft-delete resurrection refusal across both `.save()` and `.upsert()`, and primary-key mutation refusal on `Tracked<T>`.
2. **Amend `KOR-ADR-007` + Upstream `LinqR` (`Id<T>` & `TransparentColumn`):** Replace per-entity generated `AgentId` newtypes with one generic `kor::Id<T>` backed by a 15-line upstream `TransparentColumn` trait in `core/linqr` (plus `REFERENCE` metadata in `linqr-wire` and non-null-to-nullable equijoins in `core/linqr/src/join/tree.rs`). Synthesize `pub id: Id<Self>` (UUIDv7) when an `#[entity]` omits both `id` and `#[key]`, and provide the 6-line `new!(Entity { ... })` macro in `kor::prelude::*`.
3. **Amend `KOR-ADR-009` (State vs. transition invariants):** Add `#[on_change(field)] #[must]` transition invariants evaluated against `(original_committed_row, final_proposed_row)`, and add the off-shift agent direct-save vs. clock-out scenario as Milestone 0 Gate 15.
4. **Add `KOR-ADR-019` (Sensitivity taint provenance):** Track `#[pii]` and `#[classified]` taint across `#[prompt]` inputs, `#[embed]`/`#[searchable]` fields, and `#[view]` projections at `app.build()`, refusing accidental PII laundering unless narrowed via a non-PII view or explicitly declassified.
5. **Amend `KOR-ADR-005` and `KOR-ADR-011` (Eliminate `rule!` and command sub-modules):** Adopt dual inherent/trait lowering for `&self -> bool` rule methods, tuple-dispatched `#[command]` functions, and `app.expose(Entity::rule())` type inference; update the root `README.md` once settled so Screen 1 leads with the runnable `Todo` progression before the support-desk contention deep dive.

## 7. Open product decisions requiring your call

1. **Unobserved natural-key `.save()` vs `.upsert()`:** Do you agree to make untracked `Country { code: "BR", .. }.save().await?` fail closed when `"BR"` already exists (reserving `.upsert().await?` for intentional blind replacement), so `.save()` carries an unconditional no-lost-update guarantee across every entity?
2. **`new!(Todo { ... })` vs explicit `id: Id::new()` in quickstarts:** Given that per-entity `Todo! { ... }` hits `E0364` / `E0422` / `E0428` across Rust modules and crates, do you prefer `new!(Todo { title: ..., done: false })` as the primary quickstart spelling, or keeping `Todo { id: Id::new(), title: ..., done: false }` as pure macro-free Rust? (Supporting both costs 6 lines of `macro_rules!`.)
3. **Default `#[prompt]` input discipline for entities carrying `#[pii]`:** When `Ticket` has `#[pii] description`, should `DraftReply::infer(&ticket)` automatically mark `DraftReply` as `#[pii]`-tainted (requiring `#[pii]` on `Ticket::draft` and excluding it from public views unless `#[declassify(pii, ...)]` is declared), or refuse passing a `#[pii]`-bearing struct directly to `infer` unless the prompt opts in with `#[prompt(..., allow_pii)]`?
