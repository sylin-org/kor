# Independent review of KoR's architecture and Prelude

[Review brief](prelude-architecture-review-prompt.md) · [Documentation index](../README.md) · [Vision and seven laws](../../VISION.md) · [Capability graph](../architecture/capability-graph.md) · [Foundation epic](../plans/foundation.md)

Reviewed against local `kor` commit `a8b201f05467e12583f51529248b1e14ed3683c8` plus the uncommitted `F0` through `F6` Prelude working tree (`Cargo.toml`, `core/kor/**`, `VISION.md`, `AGENTS.md`, `CONTRIBUTING.md`, `docs/architecture/capability-graph.md`, `docs/architecture/capability-families.md`, `docs/plans/f0-root-scope.md`, `docs/plans/foundation.md`, and `docs/study/linqr-watch.md`). Sibling comparisons reference `.NET Koan` at `c7dd101a8e28` and `LinqR` at `8b8c472ad254` (`0.4.1`).

## Decision

**Recommendation: Pause before starting `F7`, repair three cross-milestone composition seams in `F2`, `F4`, and `F6`, and reorganize the remaining roadmap into horizontal capability waves.**

At the macro level, holding back `#[entity]`, database drivers, HTTP, and MCP until a portable host substrate (`F0` through `F11`) and cross-contributor prototype (`PoC 0`) are proven is the right meta-framework discipline. The Rust craft inside `core/kor` is strong: `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown` portability, MSRV `1.89.0` compatibility, `linqr = 0.4.1` as the sole normal dependency, secret-safe setting diagnostics, and fault-injected concurrency tests.

Inside `F0` through `F6`, however, milestones have been closed vertically against local exit tests rather than integrated horizontally as capability waves. Four concrete fractures already reproduce in external consumer code (`ce1` through `ce4` in Section 2):

1. **Wrapping a reusable module inside a suite breaks `F4` provider selection (`ce1`).** `F0` proves `Accounting` works standalone and inside `ERP`. `F4` hardcodes `Catalog::branch` ([catalog.rs](../../core/kor/src/compose/catalog.rs#L194-L196)) to depth-1 root children (`&path[..1]`) and omits `Module::select`. Once a reusable module encapsulates two named choices, no string accepted by `App::select` or `Plan::select` can disambiguate them inside `ERP` or inside an unnamed module.
2. **`Shared<T, E>` switches ambient caller scope mid-future across `.await` (`ce2`) and sits outside `Plan` (`ce3`).** `F6` shipped async shared acquisition before `F7` established installation-owned async execution scope, and stored `Shared<T, E>` as an opaque `Any` value invisible to `Catalog` and `Plan`. Canceling the first waiter transfers polling of the in-flight opener future to a second waiter's ambient scope across `.await`. Downstream functions must take `&Shared<T, E>` (coupling to `kor::Shared` and concrete error `E`), `plan.capabilities()` cannot see live `Shared` state for `F8` watches, and dropping `Plan` silently abandons unpolled async `with_shutdown` tasks on private third-party types.
3. **`Resolved<T>` erases setting identity to `T`, silently cross-wiring primitive settings across modules (`ce4`).** `Setting<bool>::resolve` returns `Resolved<bool>` ([settings.rs](../../core/kor/src/settings.rs#L148-L152)). In `F3` type-directed binding, two modules using `Setting<bool>` or `Setting<u8>` collide on `TypeId`, and omitting one module's `Setting<bool>` causes KoR to inject an unrelated module's `Resolved<bool>` (`"dev.allow_insecure"`) as `Selection::Unique`.
4. **A horizontal meta-framework connector wave is missing between `F11` and `PoC 0`.** `F0` through `F11` build host wiring and self-watching, then `PoC 0` jumps straight into `Data`, `Media`, `Storage`, and `Relational` versus `Document` families. Cross-pillar `Posture` (`Development` versus `Production` admissibility gates and an auditable default/fallback catalog), open `Scope` dimensions, and open two-phase `Contribute -> Freeze` facet targets have no foundational wave of their own yet.

**Strongest reason we might be wrong:** Proceeding directly into `F7` first could reveal the exact task-local and executor constraints of async execution scope before we touch `Shared` or `Catalog`, and refactoring `core/kor` (~1,900 lines in one unpublished crate) after `F7` might cost little extra effort. That counterargument holds only if `F7` explicitly treats `F2`, `F4`, and `F6` as malleable rather than working around root-child naming or caller-polled shared openers.

### Revised capability-wave graph

```mermaid
flowchart TD
    subgraph Wave1A["Wave 1A: Composable host & hierarchical addressing"]
        W1["F0 + F1: App root, scope-free Module tree & origins"]
        W2["F2r: Nominal SettingKey bindings (TOML reader isolated)"]
        W3["F3 + F4r: Hierarchical path/local select & causal Plan edges"]
        W1 --> W2
        W1 --> W3
    end
    subgraph Wave1B["Wave 1B: Scoped sync/async resource ownership"]
        W4["F7: Root, installation & narrowed caller ExecutionScope across await"]
        W5["F5 + F6r: Unified sync/async demand, installation-scoped Shared & Plan::shutdown"]
        W1 --> W4
        W3 --> W5
        W4 --> W5
    end
    subgraph Wave1C["Wave 1C: Demand-driven self-observation & subtraction"]
        W6["F8 + F9: Baseline-before-read watches, clock/loss recovery & last-owner release"]
        W7["F10 + F11: Causal explain over retained edges & example subtraction"]
        W5 --> W6
        W6 --> W7
    end
    subgraph Wave1D["Wave 1D: Meta-framework Lego connectors (before pillars)"]
        W8["Posture gates & auditable behavior/fallback catalog"]
        W9["Open Scope dimensions & Contribute-to-Freeze facet targets"]
        W2 --> W8
        W4 --> W9
        W7 --> W8
        W7 --> W9
    end
    Wave1D --> PoC0["Wave 2: PoC 0 independent families & third-party Poster/Marketing"]
```

- **Strongest part to preserve:** Scope-free `Module` trees with borrowed `&'app App` root identity ([lib.rs](../../core/kor/src/lib.rs#L25-L31), [module.rs](../../core/kor/src/module.rs#L11-L23)), `#![forbid(unsafe_code)]`, `wasm32` portability with `linqr` as sole normal dependency, and `Shared`'s internal `Core`/`Claim`/`Driver` waker-handoff and cohort-error state machine ([shared.rs](../../core/kor/src/shared.rs#L117-L354)).
- **First thing to delete or simplify:** Delete depth-1 root-child slicing in `Catalog::branch` ([catalog.rs](../../core/kor/src/compose/catalog.rs#L194-L196)) in favor of hierarchical relative path selection (`Module::select` and slash-path `App::select`), and replace untagged `Resolved<T>` ([settings.rs](../../core/kor/src/settings.rs#L148-L152)) with setting-typed resolution so primitive settings can never cross-wire.
- **Most important missed opportunity:** Teaching `Plan` a tiny internal `ManagedResource` contract (implemented by `Shared`) plus an installation-bound `ExecutionScope` wrapper (`F7`), and adding a dedicated **Wave 1D** for open facets, `Scope` dimensions, and `Posture` advisories before `PoC 0` touches Data or Media.

---

> [!NOTE]
> Section 1 preserves the provisional Pass 1 judgment recorded before reading `core/kor` source files or earlier reviews. Section 2 records the Pass 2 implementation audit and external counterexample probes. Sections 3 and 4 test the wider architecture across three journeys and rank concrete changes.

## 1. Provisional graph and critique of the seven laws (Pass 1, pre-code)

### 1.1 KoR in plain terms for its two audiences

For an **application author**, KoR is a way to write domain types, business rules, and state changes once in ordinary Rust, then attach persistence, live views, HTTP or MCP endpoints, background jobs, and tenancy as the product grows without duplicating those rules across handlers and queries. An application author constructs an `App`, installs `Module` definitions, pins settings or resolves ambiguous providers where multiple implementations participate, checks fixed requirements with `app.build()`, and executes calls or watches changing answers.

- **What an application author should safely ignore:** Connection pooling internals, outbox polling loops, the race window between an initial query snapshot and a live change stream, whether a sibling module opened a shared socket on first poll or reused an active lease, and internal module paths inside an imported third-party bundle.
- **Where an application author still thinks about machinery in the proposed design:**
  1. *Type-keyed ambiguity and branch naming.* Because composition resolves inputs by Rust type (`&T`, `Option<&T>`, `Vec<&T>`), installing two modules that offer the same type forces the application author to think about module branch names and whether selection happens at `app.build()` or per call via `defer::<T>()`.
  2. *Lifetime and demand modes.* The author must still choose between per-call acquisition (`plan.run`), boot retention (`on_start::<T>()` followed by `plan.start()`), concurrent async leases (`Shared<T, E>`), and watch registration lifetimes. Forgetting `plan.start()` or dropping a registration owner changes runtime behavior.
  3. *Inspectable rules versus opaque Rust.* Predicates expressed through LinqR can be pushed down to storage, watched for net transitions, and compared across revisions. Arbitrary Rust inside a function or command remains opaque to static analysis, so the author has to keep track of which logic lives inside the inspectable boundary.

For a **framework or contributor author**, KoR is a small set of composition, scope, and observation agreements that let an independent crate consume domain facts or sibling capabilities, add a guarantee or delivery surface, and offer its own output as a normal input to downstream crates without privileged hooks in `kor` core.

- **What a contributor author should safely ignore:** Which `App` instance hosts their module, whether another `App` in the same process installed a second copy, how deeply another author nested their module (`App -> Accounting` versus `App -> ERP -> Accounting`), which storage or transport siblings exist when unused, and which deployment file format supplied a `Setting<T>`.
- **Where a contributor author still thinks about machinery in the proposed design:**
  1. *A split between synchronous dependency injection and asynchronous shared resources.* In the epic summaries, `F3` through `F5` (`provide`, `acquire`, `plan.run`, `plan.start`) bind synchronous functions taking up to four borrowed parameters, whereas `F6` introduces `Shared<T, E>` as an installed value whose consumers call `.lease().await`. A contributor offering an asynchronous resource (such as a TLS socket, network client, or database connection) cannot hand `&T` directly to a downstream synchronous `provide` consumer through `acquire`; downstream consumers must either take `&Shared<T, E>` (leaking the sharing wrapper into consumer signatures) or run outside `F3` binding. Pass 2 tests how deep this split runs in `core/kor`.
  2. *Baseline-before-read and revocation discipline.* Any contributor publishing a watchable source must coordinate snapshot reads with buffered deltas, distinguish transient loss from permission revocation, and finish asynchronous teardown before reopening.
  3. *Capability boundaries and remedies.* Family and adapter authors must separate what executes natively, what has a faithful local fallback, and what must fail before effect with an actionable diagnostic.

### 1.2 Minimal dependency graph: runtime prerequisites versus development sequence

The foundation epic orders work linearly from `F0` to `F11`. That sequence works as an incremental narrative, yet several edges in `F0` through `F11` are development-order choices rather than runtime dependencies, and two edges are inverted or mismatched.

```mermaid
flowchart TD
    G0["G0: Scope-free Module tree, origins & relative paths (F0.2-F0.4 + F1)"]
    G1["G1: App root & async-safe execution scope (F0.1, F0.5-F0.7 + F7)"]
    G2["G2: Typed settings & optional TOML reader (F2)"]
    G3["G3: Hierarchical binding & validated Plan (F3 + F4 core)"]
    G4["G4: Unified sync/async demand, startup & shared leases (F5 + F6)"]
    G5["G5: LinqR structural & capability views + causal explain (F0.8 + F4 query + F10)"]
    G6["G6: Demand-driven live watches, loss & recovery (F8 + F9)"]
    G7["G7: Example subtraction & topology proof (F11)"]

    G0 --> G2
    G0 --> G3
    G1 --> G3
    G1 --> G4
    G3 --> G4
    G0 --> G5
    G3 --> G5
    G4 --> G5
    G4 --> G6
    G5 --> G6
    G6 --> G7
```

#### Disputed edges and what actually breaks without them

| Epic edge or boundary | Runtime prerequisite? | Operation that becomes impossible without the true prerequisite | Provisional architectural call |
| --- | --- | --- | --- |
| `F0.8` (LinqR module query) before `F1` through `F3` and `F5` through `F7` | No | Querying `app.modules()` with a LinqR predicate needs `linqr`. Installing modules, resolving settings, binding functions, acquiring files, leasing sockets, and carrying scope across `.await` do not use LinqR at runtime. | Keep `linqr` as KoR's query vocabulary, and treat `F0.8`, `F4` capability tables, and `F10` explanation as a read-only introspection projection (`G5`) over kernel state rather than a lower layer that execution depends on. |
| `F2` (Settings & TOML) before `F3` through `F7` | No | None. `foundation.md` notes that a resolved `Setting<T>` is an ordinary value installed through `F1`. Function binding (`F3`), plan validation (`F4`), ownership (`F5`), shared leases (`F6`), and async scope (`F7`) never inspect `Setting<T>` or TOML. | Treat `F2` (`G2`) as an independent branch off `F1`. Keep `Setting<T>` minimal; move `toml_edit` parsing to a separate contributor crate once the workspace splits so `core/kor` needs zero format parsers. |
| `F6` (`Shared<T, E>`) before `F7` (Execution scope across `.await`) | **Inverted** | When Caller A starts an async `Shared::lease().await` open inside `App` scope `S_A`, cancels mid-open, and Caller B finishes polling that same in-flight open future inside scope `S_B`, whose execution scope, authority, and deadline govern the opener future? Without `F7`, `F6` has no rule preventing a shared opener or async closer from inheriting a transient caller's task-local scope or outliving the host's revocation boundary. | `F7` (`G1`) is a runtime prerequisite for sound shared async acquisition (`F6`). Either `F7` must define installation-owned async scope for shared openers and closers now, or `F6` will need a revision during `F7`. |
| `F4` root-child-only naming on top of `F0` module nesting | **Broken composition seam** | `F0` promises that `Accounting` works identically at root (`App -> Accounting`) and wrapped inside `ERP` (`App -> ERP -> Accounting`). `F4` states that selection names refer only to direct root children and that a named group must contain one matching source. If `Accounting` contains two named candidates for `T`, wrapping `Accounting` inside `ERP` collapses both candidates under one root child (`ERP`), making disambiguation impossible without flattening `ERP`. | Replace root-child-only selection names in `F4` with hierarchical path or local module selection before building `F7` through `F10` on top of flat root names. |
| Separate `F5` (sync `acquire`) and `F6` (async `Shared` value) | Suspect duplication / gap | Synchronous `plan.run` cannot `.await` an async provider without blocking or forcing consumers to accept `&Shared<T, E>` instead of `&T`. | Check in Pass 2 whether `Shared<T, E>` forces downstream modules to depend on `kor::Shared` in their function signatures, violating Law 1 and `F3`'s promise that contributors offer and consume ordinary Rust references. |
| `F10` (Explain) after `F8` and `F9` | Development order only | Causal explanation ("why is this resource open and what loses service if it vanishes?") cannot reconstruct facts that `F4` through `F9` discarded. | Require every milestone (`F4` through `F9`) to retain structured provenance and ownership edges in place; `F10` should only expose queries over already-retained facts. |

#### What can disappear, move to a contributor, proceed independently, or wait

- **Move out of the kernel when crates split:** `settings::toml` (`toml_edit`). File-format readers are adapters; keeping `FromStr`-based setting definitions in core is enough.
- **Question for simplification in Pass 2:** The arity-capped (`0..=4`) type-indexed function binder (`provide` / `acquire`) if overused where ordinary Rust constructors work better. It earns its place specifically for cross-module capability resolution, `Vec<&T>` multi-contributor collection, and inspectable dependency edges in `Plan`.
- **Proceed independently:** `F2` setting formats, `LinqR` watch mechanics (`linqr-stream` / `Router` / `KeyedView` integration), and capability family conformance harnesses.
- **Wait until after `F7` through `F9`:** CLI report formatting for `F10` (keep `F10` as typed `LinqR`-queryable rows first).

### 1.3 Challenging the seven founding laws

The seven laws pull against one another at five specific boundaries:

1. **Law 1 (Irreducible declaration) versus Law 4 (Progressive complexity) and Law 6 (Developer sovereignty).**
   Law 1 pushes KoR to infer wiring from Rust types alone (`&T`). When two independent modules use an ordinary type (`PathBuf`, `Duration`, `Url`, or a resolved primitive setting) for different roles, global-per-app type matching creates an ambiguity error or cross-wires unrelated inputs. Authors then invent single-field wrapper newtypes (`struct AuditPath(PathBuf);`) solely to satisfy the container, reintroducing graduation ceremony (violating Law 4), or rely on host-level branch naming that breaks when modules are nested inside a larger suite.
   *Boundary rule:* Type-alone resolution works only for types whose nominal identity *is* the capability contract. Where multiple roles share a representation, scoped path resolution or typed setting keys must disambiguate without forcing authors to wrap domain types.

2. **Law 2 (Guarantee-driven composition at `app.build()`) versus Law 7 (Demand-driven activation).**
   Law 2 wants unsupported or missing requirements rejected at `app.build()`. Law 7 forbids opening files, sockets, or database connections at `app.build()`, and `F4`'s `defer::<T>()` lets unresolved requirements pass `app.build()` even with zero installed candidates. If `defer::<T>()` succeeds when zero providers of `T` exist anywhere in `App`, a missing adapter crate escapes `app.build()` and fails only when a request hits that path at runtime. Similarly, dynamic engine guarantees (such as SQLite compile options, PostgreSQL extensions, or schema contract versions) cannot be checked at `app.build()` without opening I/O.
   *Boundary rule:* Separate three verification gates explicitly: compile time (`rustc`), static topology validation (`app.build()`, rejecting `defer::<T>()` with zero candidates unless explicitly marked optional), and admission validation (`plan.start()` or first resource open, before any business mutation runs).

3. **Law 3 (Path-independent correctness) versus Law 6 (Developer sovereignty over plain Rust structs).**
   Law 6 keeps domain entities as plain Rust structs with `pub` fields that developers can mutate directly. Law 3 requires invariants to hold across every path. Because Rust permits multi-step field edits on `&mut Ticket` in memory (`ticket.stage = Assigned; ticket.assignee = Some(agent);`), invariants cannot hold continuously in memory while fields are `pub`.
   *Boundary rule:* KoR enforces Law 3 at managed transition and commit boundaries (`.save()`, `#[command]` execution and preview, REST/MCP mutations, and lifecycle verbs), while in-memory references obey ordinary Rust visibility chosen by the author.

4. **Law 4 (Start small without plumbing) versus Law 5 (Architectural sufficiency).**
   Eliminating `&Cx`, `&Transaction`, and `&TenantScope` from domain signatures (`ticket.save().await?`, `#[command] fn assign(...)`) requires ambient execution scope across `.await` (`F7`), provenance wrappers (`Tracked<T>`), and generated relationship traits. Law 5 demands that every responsibility belong to the smallest layer and prefers ordinary Rust types and ownership over framework machinery.
   *Boundary rule:* Ambient machinery (`F7`) is justified under Law 5 only where explicit parameter threading would force domain signatures to change whenever an operational contributor (tenancy, outbox, tracing, transaction batching) is added. Every ambient operation must remain deterministic under task interleaving and enter through an explicit host boundary with zero process globals.

5. **Law 7 (Ownership determines lifetime) versus Root Scope Authority (`F0` and `F7`).**
   `capability-graph.md` allows a pending request or active `Lease` in `F6` to keep a `Shared<T, E>` resource alive after `App` drops. If a resource outlives its host root, it outlives the host's cancellation policy, authority revocation, posture rules, and diagnostics. Conversely, durable outbox work and timed episode watches carry logical demand even when zero in-memory Rust handles are polling them.
   *Boundary rule:* Separate memory safety (`Arc` keeping allocations valid if a `Lease` drops after `Plan`) from operational validity (shutting down or dropping the owning host prevents new admissions and cancels host-owned background work).

#### Who owns what across the eight layers

| Actor | Decisions it owns | Decisions it must never own |
| --- | --- | --- |
| Rust | Nominal types, trait coherence, borrow lifetimes, `Send`/`Sync`, drop ordering, `Result` control flow, visibility, macro hygiene. | Implicit global registries, linker-section auto-discovery, silent runtime reflection over arbitrary closures. |
| LinqR | Typed predicate and projection ASTs, canonical `LogicalPlan`, field lineage (`needed_fields` / `ColumnOrigin`), bounded implication checks, `Router`, `Delta::matching`, `KeyedView`, and pure query/pipeline compilation (`linqr-store`). | Connection pools, async executors, entity lifecycle hooks, HTTP/MCP protocols, tenant resolution, or transaction commits. |
| Host (`App` / `Plan`) | One root scope, module tree installation, explicit disambiguation and setting pins, static dependency validation (`build`), boot commitments (`start`), task scope boundaries (`F7`), and capability snapshots. | Domain rules, storage dialects, global process singletons, or implicit fallback to an unselected provider. |
| Module (`Module`) | Scope-free reusable bundle of offers, provider functions, local defaults, and child modules. | Ambient references to a current `App`, eager I/O during construction, or fixed assumptions about its installation depth. |
| Installation | Concrete placement of a module or declaration at a path under one `App` root, call-site `Location`, parent-scoped name, inherited or narrowed scope, and per-installation runtime owners (`retained` values, `Shared`, watch registrations). | Cross-app state sharing or global static mutable state. |
| Capability family | Shared semantic contract for a class of providers (such as Relational, Object Store, or LLM), default conventions, faithful local fallbacks when declared, and reusable conformance suites. | Engine-specific wire quirks or application-specific business policies. |
| Adapter | Provider-native execution, physical types and bindings, native pushdown overrides, and typed capability refusals with concrete remedies. | Silently altering query/transaction semantics or inventing shared error enums across unrelated engines. |
| Application | Domain structs, invariants, rules, commands, explicit provider and placement choices, `Dev` versus `Prod` posture commitments, and caller authorization rules. | Boilerplate plumbing to keep views, jobs, REST, and MCP synchronized with domain rules. |

#### Four decisions that must remain separate

| Plane | How it is established | What it makes true | What it does not do |
| --- | --- | --- | --- |
| 1. What Cargo compiles | Workspace dependencies and `#[cfg(feature = "...")]` flags. | Symbols, traits, and optional adapters exist in the binary and pass type checking on `native` or `wasm32`. | Registers no module, selects no provider, opens no file or socket, and grants no permission. |
| 2. What a module makes available | `Module::new().with(...)`, `provide`, `acquire`, `Setting`, `Shared::new`, rule definitions. | Capabilities and conventions exist in an `App` catalog with known provenance and can be queried via `modules()` and `capabilities()`. | Starts no background loops, opens no connections, and routes no traffic on its own. |
| 3. What someone requests (Demand) | `plan.run(...)`, `on_start::<T>()` + `plan.start()`, committed durable outbox contracts, or the first active `.when(...)` / `.lease().await`. | Acquires the selected dependency chain for the call, host startup, or active lease/watch cohort; releases exclusive work when the last owner leaves. | Never bypasses `app.build()` selections, silently reroutes to unselected siblings, or overrides caller permissions. |
| 4. What the application permits | Explicit host selections and pins, `Posture` gates, active `ExecutionScope`, and caller/purpose `Permit` checks. | Governs which selected capability may execute for this caller and projection, rechecked before open, before refresh reads, and before delivery. | Cannot be inferred because a crate compiled, a module was installed, or a caller sent a flag. |

### 1.4 Provisional Pass 1 verdict

Building a zero-unsafe, `wasm32`-portable root, module, and demand kernel before Data, Web, or MCP is sound in principle, subject to four code-level hypotheses tested in Pass 2: (`H1`) whether `F4` root-child naming breaks `F0` module nesting, (`H2`) whether synchronous `provide`/`acquire` leaks `Shared<T, E>` into consumer signatures, (`H3`) how `Shared` behaves under cancellation and scope handoff across `.await`, and (`H4`) whether `TypeId` lookup cross-wires primitive settings or hides missing deferred adapters.

---

## 2. Review of the F0 through F6 implementation (Pass 2)

Inspected every source and test file in `core/kor` ([lib.rs](../../core/kor/src/lib.rs), [module.rs](../../core/kor/src/module.rs), [error.rs](../../core/kor/src/error.rs), [settings.rs](../../core/kor/src/settings.rs), [toml.rs](../../core/kor/src/settings/toml.rs), [compose.rs](../../core/kor/src/compose.rs), [signature.rs](../../core/kor/src/compose/signature.rs), [catalog.rs](../../core/kor/src/compose/catalog.rs), [plan.rs](../../core/kor/src/compose/plan.rs), [demand.rs](../../core/kor/src/compose/demand.rs), [shared.rs](../../core/kor/src/shared.rs), and all 12 test suites under `core/kor/tests/`). Re-checked `git status --short -uall` after running probes to confirm `F6` did not change during review.

### 2.1 Commands executed and verified baseline

All checks ran from `E:\repo\github\sylin-org\kor` on Windows (`rustc 1.100.1 (20ddd0171 2026-11-25)` default stable and MSRV `rustc 1.89.0`):

| Command | Observed result |
| --- | --- |
| `cargo tree --locked -p kor --no-default-features --target all --edges normal,build,no-proc-macro --prefix none --format "{p} [{f}]"` | Exact portable graph: `kor v0.0.0 []` and `linqr v0.4.1 []` only. |
| `cargo build --locked -p kor --no-default-features` and `--target wasm32-unknown-unknown` | Both compiled cleanly with zero warnings. |
| `cargo fmt --all -- --check` and `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` | Clean, zero warnings. |
| `RUSTFLAGS=-Dwarnings cargo build --locked --workspace --all-targets` and `RUSTDOCFLAGS=-Dwarnings cargo doc --locked --workspace --all-features --no-deps` | Clean, zero warnings. |
| `cargo test --locked --workspace --no-default-features` and `--all-features` (stable `1.100.1`) | Passed all 12 integration test binaries plus 10/11 doctests and 3 `compile_fail` doctests. |
| `cargo +1.89.0 test --locked -p kor --no-default-features` and `--features toml` | Passed all unit, integration, and doc tests on the MSRV compiler. |
| `cargo audit` | Scanned 17 crate dependencies in `Cargo.lock` against 1,712 RustSec advisories; zero vulnerabilities. |
| Disposable external crate probe (`target/prelude_review_probe`, isolated `CARGO_TARGET_DIR`, deleted in `finally` and verified absent with `Test-Path -> False`) | Ran 4 counterexample tests (`ce1` through `ce4`) on `1.89.0` and `1.100.1`, plus `cargo build --target wasm32-unknown-unknown`; all 4 reproduced cleanly. |

*Limits of runtime verification:* Socket, OS file-lock, and thread-race suites executed on Windows (`x86_64-pc-windows-msvc`); `wasm32-unknown-unknown` was verified at compile time only.

### 2.2 F0 through F2: roots, nesting, provenance, and a setting collision hazard

- **What works cleanly:** `Module` ([module.rs](../../core/kor/src/module.rs#L11-L23)) holds only `Vec<Declaration>` and `Vec<Requirement>`, with no host reference or global ID. Ordinary factory functions create fresh trees that stand alone or install inside multiple `App` roots ([composition.rs](../../core/kor/tests/composition.rs#L26-L43)). `Installation::scope` ([lib.rs](../../core/kor/src/lib.rs#L135-L137)) always borrows the enclosing `App`, while an `App` installed inside another `App` stays an opaque value keeping its own root ([inspection.rs](../../core/kor/tests/inspection.rs#L8-L22)). `#[track_caller]` captures call-site `Location` on `with` and `with_named`, and sibling name collisions report both source sites ([module.rs](../../core/kor/src/module.rs#L39-L52)). `Setting<T>` ([settings.rs](../../core/kor/src/settings.rs#L12-L52)) separates `Application` pins, `Deployment` line origins, and `Convention` fallbacks, never parses overridden keys, rejects float literals on integer settings ([toml.rs](../../core/kor/src/settings/toml.rs#L49-L56)), and omits values and parser text from `Debug` and `Display` ([settings.rs](../../core/kor/src/settings.rs#L148-L209)).
- **What survives removing the host:** Pure functions, `Module` factories, `Setting<T>`, `Deployment`, `Resolved<T>`, standalone `Shared<T, E>`, and detached snapshots (`Vec<ModuleInfo>` and `Vec<Capability>`).
- **Verified defect (`ce4`): `Resolved<T>` erases setting identity to the value type `T`.**
  In [settings.rs](../../core/kor/src/settings.rs#L148-L152), `Setting<bool>::resolve` returns `Resolved<bool>`, keeping `key: &'static str` only as a runtime field. In [settings.rs](../../core/kor/tests/settings.rs#L63-L81), two installations work only because the caller resolves settings manually *before* module construction and looks up `app.named::<Module>("admin")?.get::<Resolved<bool>>()`. As soon as modules use `F3` binding (`provide` / `acquire` / `plan.run`), two unrelated boolean or integer settings (`"http.retries"` and `"jobs.workers"`) collide on `TypeId::of::<Resolved<u8>>()`. Our external probe (`ce4_resolved_primitive_settings_silently_cross_wire_across_unrelated_modules`) verified that if a host installs `Setting::new("dev.allow_insecure", false).resolve(&dep)?` and forgets to install a TLS module's `Setting<bool>`, a consumer requesting `tls_setting: &Resolved<bool>` succeeds with `Selection::Unique` and silently receives `"dev.allow_insecure"` (`false`).

### 2.3 F3 and F4: ordinary Rust signatures, LinqR facts, and the broken nesting seam

- **Ordinary Rust consumption:** `Function<Args>` ([signature.rs](../../core/kor/src/compose/signature.rs#L86-L121)) binds synchronous `Fn` callables taking 0 to 4 parameters of `&T`, `Option<&T>`, or `Vec<&T>` (`T: Any + Send + Sync`). The higher-ranked bound `for<'a> Fn($($arg::Borrow<'a>),*) -> R` prevents providers from stashing short-lived input references, and `#[diagnostic::on_unimplemented]` gives a clear compiler note. Outside crates can wrap `provide` generically through `kor::Function` ([binding.rs](../../core/kor/tests/binding.rs#L24-L30)).
- **Declarations versus observations versus unknowns in `plan.capabilities()`:**
  - *Declarations:* `rust_type`, `path`, `name`, `branch`, `origin`, `selected_at`, `startup`, and `Selection::Deferred` rows ([catalog.rs](../../core/kor/src/compose/catalog.rs#L210-L266)).
  - *Static validation and host ownership facts:* `support` (`Missing`, `Offered`, `Validated`), `selection`, `required`, `all`, and `retained` (`true` when `app.startup` holds a completed slot value).
  - *Caller-supplied observations:* `readiness` (`Unknown` unless joined per snapshot via `plan.capabilities_with`, never mutated on `Plan`).
  - *Critical unknowns:*
    1. **No dependency edges in `Capability`:** `Binding::dependencies()` ([compose.rs](../../core/kor/src/compose.rs#L54-L80)) exists for one bound closure, yet `Capability` ([plan.rs](../../core/kor/src/compose/plan.rs#L248-L269)) records flat offer rows with zero consumer or prerequisite edges. A LinqR query over `plan.capabilities()` cannot answer what depends on a capability or what loses service if it becomes `Unavailable`.
    2. **Unchecked deferred candidates and zero-candidate deferrals:** `App::new().defer::<Format>().build()` succeeds with zero providers (`Support::Missing`, [plan.rs](../../core/kor/tests/plan.rs#L195-L219)), and broken candidates behind `defer::<T>()` remain `Support::Offered` until selected at call time ([plan.rs](../../core/kor/tests/plan.rs#L161-L193)).
- **Verified architectural break (`ce1`): `F4` root-child selection breaks `F0` module nesting.**
  In [catalog.rs](../../core/kor/src/compose/catalog.rs#L194-L196), `Catalog::branch` is hardcoded to depth 1:
  ```rust
  pub(super) fn branch<'a>(&self, app: &'a App, id: usize) -> Option<&'a str> {
      app.root.at(&self.slots[id].path[..1]).name.as_deref()
  }
  ```
  And `Module` ([plan.rs](../../core/kor/src/compose/plan.rs#L22-L51)) exposes `require`, `require_all`, and `on_start`, with no `Module::select`. Our external probe (`ce1_nested_module_cannot_be_disambiguated_by_f4_select`) took `F0`'s flagship composition (`accounting()` with two named ledgers `"receivables"` and `"payables"`, installed standalone and inside `erp()`):
  - `App::new().with(accounting()?).select::<Ledger>("receivables").build()` fails (`InvalidSelection`, `candidates: []`) because `path[..1]` is the unnamed `accounting` module.
  - `App::new().with_named("erp", erp()?)?.select::<Ledger>(name).build()` fails for `"receivables"`, `"accounting"`, `"erp"` (`Multiple matches`), and `"erp/accounting/receivables"`.
  Once any reusable module encapsulates two named implementations of `T`, no string accepted by `App::select` or `Plan::select` can select one without tearing open the reusable module and hoisting its children to the root of `App`. Hypothesis `H1` is confirmed.

### 2.4 F5 and F6: `Shared<T, E>` concurrency audit and its disconnection from `Plan`

- **Concurrency trace of `Shared<T, E>` ([shared.rs](../../core/kor/src/shared.rs#L17-L354)):**
  The internal state machine (`Phase::Idle`, `Opening(Option<Open>)`, `Ready(Arc<T>)`, `Closing(Option<Task<()>>)`) is sound on its own terms:
  - *Compatibility:* Decided by installation ownership (`Arc<Core<T, E>>`), never by `TypeId` ([shared.rs](../../core/kor/tests/shared.rs#L31-L55)).
  - *First-caller cancellation:* `Core` parks the `Open` future whenever no thread is actively inside `poll`. Dropping the driving waiter calls `Claim::retire(false)` ([shared.rs](../../core/kor/src/shared.rs#L300-L354)), waking surviving `User::Waiting` wakers so another waiter resumes polling `Opening(Some(open))` ([shared_listener.rs](../../core/kor/tests/shared_listener.rs#L133-L189)). Dropping the sole waiter transitions through `Closing(None)`, drops the `Open` future outside the lock, and publishes `Idle` ([shared_listener.rs](../../core/kor/tests/shared_listener.rs#L230-L244)).
  - *Failed start, slow waiter, and retry:* `Core::publish` stamps all active `User::Waiting` claims as `User::Failed(Arc<E>)` under the mutex while resetting `phase` to `Phase::Idle` ([shared.rs](../../core/kor/src/shared.rs#L176-L189)). A fast retry opens a fresh instance without overwriting the slow waiter's stamped error ([shared_listener.rs](../../core/kor/tests/shared_listener.rs#L207-L228)).
  - *Simultaneous releases and panics:* `Lease` declares `value: Arc<T>` before `claim: Claim<T, E>` ([shared.rs](../../core/kor/src/shared.rs#L85-L105)), ensuring `value` drops its strong count to 1 before `retire` calls `Arc::into_inner` ([shared.rs](../../core/kor/src/shared.rs#L328)). `Driver` resets `Opening(None)` or `Closing(None)` to `Idle` if `open`, `close`, or `T::drop` unwinds.
  - *Newcomer during shutdown:* `Claim::poll` on `Phase::Closing(task)` drives the pending `close` task to completion before looping to `Phase::Idle` ([shared.rs](../../core/kor/src/shared.rs#L276-L287), [shared_listener.rs](../../core/kor/tests/shared_listener.rs#L290-L354)).
  - *Code size:* Without an async runtime dependency in `kor` core, ~300 lines for waker handoff, stamped cohort errors, and async close serialization is justified; minor cleanups (monotonic `u64` claim IDs instead of wrap-searching, merging `Driver` methods) save ~35 lines without changing behavior.
- **Where `F5` and `F6` fail to compose (`ce2` and `ce3`):**
  1. **Mid-future scope hijacking across `.await` (`ce2`):** Because `(self.core.open)()` runs on the first poller's stack ([shared.rs](../../core/kor/src/shared.rs#L225-L274)) and subsequent polls after cancellation run on a surviving waiter's stack, our probe (`ce2_shared_opener_switches_ambient_scope_across_await_on_first_caller_cancel`) observed a single `Shared` opener future record `"tenant-alpha"` before its `.await` and `"tenant-beta"` after its `.await` when Caller A canceled. The same transfer occurs for `close(value)` when `release()` is canceled and driven by a newcomer.
  2. **Signature pollution and error-type lock-in:** Because `Catalog` indexes `Shared<T, E>` as `TypeId::of::<Shared<T, E>>()`, a downstream module cannot ask for `&TcpListener` through `provide` or `acquire`; it must ask for `&Shared<TcpListener, E>`, coupling independent crates to `kor::Shared` and to the provider's concrete error type `E`.
  3. **Blind `capabilities()` and abandoned private async shutdown (`ce3`):** `Shared<T, E>` has no public inspection methods (`phase`, active lease count, or readiness) and implements no internal trait known to `Catalog` or `Plan`. Our probe (`ce3_plan_drop_abandons_private_shared_async_shutdown_and_capabilities_stay_blind`) verified that when a third-party module installs a private `Shared::with_shutdown` resource and a lease drops synchronously, `plan.capabilities()` reports `retained == false` and `Readiness::Unknown`, the host cannot name the private type to call `.drain().await`, and dropping `Plan` silently destroys the unpolled async shutdown future without executing cleanup.

### 2.5 Constraints on F7 through F11 and the earliest expensive mistake

| Upcoming milestone | Current `F0` through `F6` choice that constrains it | Consequence if left unchanged before `F7` |
| --- | --- | --- |
| `F7` · Execution scope | `Shared::lease` polls shared `open`/`close` futures directly inside whichever caller drives the poll ([shared.rs](../../core/kor/src/shared.rs#L263-L283)), and `Lease` can outlive `Plan`/`App` with no root-liveness check. | Caller-specific scope, authority, or deadlines leak into shared resource openers/closers and switch mid-future when a caller cancels (`ce2`). |
| `F8` · Watch on demand | `F8` plans to watch availability of the `F6` resource via `F4` capability facts ([foundation.md](../plans/foundation.md#f8--maintain-a-question-on-demand)), yet `Shared<T, E>` exposes zero state/readiness facts to `Plan` and emits no state-change signals. | `F8` would have to invent a second wrapper around `Shared` or require manual external book-keeping via `capabilities_with`. |
| `F9` · Recover & shut down | `Plan` has synchronous `start(&mut self)` ([plan.rs](../../core/kor/src/compose/plan.rs#L117-L126)) and synchronous `Drop`, with no async `shutdown` / `drain` registry over type-erased `Shared` resources (`ce3`). | Graceful host shutdown with timeout reporting (`F9` exit) cannot reach private `Shared` resources installed by nested contributors. |
| `F10` · Explain | `Capability` ([plan.rs](../../core/kor/src/compose/plan.rs#L248-L269)) discards dependency edges (`Provider.inputs` in [compose.rs](../../core/kor/src/compose.rs#L23-L28)), and `Catalog::branch` ([catalog.rs](../../core/kor/src/compose/catalog.rs#L194-L196)) truncates provenance to depth-1 root children (`ce1`). | `F10` cannot answer "what still needs this resource and what loses service if it disappears?" from `Plan` facts, and nested module selections remain unaddressable. |
| `F11` · Remove examples | `Resolved<T>` ([settings.rs](../../core/kor/src/settings.rs#L148-L152)) shares one `TypeId` across every `Setting<T>` of the same primitive `T` (`ce4`), and `toml_edit` sits inside `core/kor`. | Multi-module apps using two `Setting<bool>` or `Setting<u16>` values hit silent cross-wiring or false ambiguity unless every setting invents a wrapper newtype. |

**Earliest expensive mistake still avoidable:** Locking in flat root-child `TypeId` addressing (`Catalog::branch` `&path[..1]` plus untyped-key `Resolved<T>`) alongside disconnected `Shared<T, E>` lifecycle and scope ownership before building `F7` through `F10`. Fixing hierarchical selection, typed setting keys, causal dependency edges in `Plan`, and `Shared` host-scope/drain hooks now touches ~250 lines in one unpublished crate; fixing them after `F7` through `F11` and `PoC 0` rewrites every layer above.

---

## 3. Testing the direction against the wider proposal (Pass 3)

### 3.1 Third-party composition: `Media`, `Storage`, and `AI` through `Poster` to `Marketing`

Tracing the journey across [contributor-sovereignty.md](contributor-sovereignty.md), [value-placement.md](value-placement.md), [composability.md](composability.md), [prototype.md](../plans/prototype.md), and our earlier `.NET Koan` audit ([kor-lego-composability-review.md](2026-12-29-preliminary/kor-lego-composability-review.md)) exposes exactly what `core/kor` must and must not own:

1. **Where ordinary Rust already wins (zero `kor` container needed):**
   An in-memory `Image` (bytes, format, width, height) returned by `ai::imagine(...)`, decoded once by `Media`, resized into a thumbnail and an analysis derivative, and passed to `Poster::render(&artwork, &copy)` needs **no `App`, no `TypeId` lookup, and no `Shared<T, E>`**. Ordinary Rust structs, borrows (`&Image` so `poster.artwork.save().await?` does not partially move `poster` before `render(&poster)`), and contributor-owned extension traits satisfy `P1` and `P6` without touching `kor` core. Unlike `.NET Koan` (`Koan.Data.AI.csproj` referencing seven pillars and using `InternalsVisibleTo` into `Koan.AI`, `Koan.Storage`, and `Koan.Data.Core`), Rust's crate boundary forces every handoff (`Image` metadata, `Blob` stream/bytes, `AiPrompt` history turns) to be a small public contract.
2. **Where `core/kor` fails this journey today (`ce1` + `F7`):**
   - *Nested contributor defaults:* Suppose `Poster` internally bundles two named storage destinations or layout renderers (`"gallery"` and `"preview"`), and `Marketing` wraps `Poster` inside `Module::new().with_named("poster", poster::module())?`. Today (`ce1`), neither `Marketing` (`Module` lacks `.select`) nor the application (`App::select` only inspects `path[..1]`) can select `"gallery"` inside `Marketing -> Poster`!
   - *Scoped destination overrides ([value-placement.md](value-placement.md#one-verb-a-choice-of-destination)):* `library.scope(async { artwork.save().await }).await?` requires `F7` to layer a **narrower typed override inside the same `App` root** without creating a new root, mutating `Plan`, redirecting unrelated database or model calls, or leaking across concurrent tasks.
3. **What survives removing `Poster`:**
   When `Poster` is removed (`P8`), `Media` still resizes caller bytes, `Storage` still copies objects (via family stream-copy default or native copy override in [capability-families.md](../architecture/capability-families.md#what-a-default-may-promise)), `Data` still persists `Document { title, content: Blob }` inline or externally (`P2`/`P3`), and any asset previously saved through a named `Storage` binding remains readable through `Storage` and `Media` directly because `Poster` used public placement contracts rather than a private `Poster` envelope.

### 3.2 An application that grows: `Todo` to `Ticket` support desk, and the three-year renewal change

Comparing [support.md](../guides/support.md), [serving.md](serving.md), [application-experience.md](../guides/application-experience.md), [developer-sovereignty.md](../architecture/developer-sovereignty.md), and [decisions.md](../architecture/decisions.md#6-revision-8-decision-ledger):

| Responsibility | Owner across growth stages | Where `F0` through `F6` helps or falls short |
| --- | --- | --- |
| Identity (`TodoId`, `AgentId`, `#[key]`, `new!`) | Domain declaration (`KOR-ADR-007`) + `F7` replay-pinned clock/ID source (`KOR-ADR-012`). | `F7` must carry a frame-owned deterministic clock and UUIDv7 source so `new!` works identically in plain tests, live transactions, and `kor-sim` conflict replays. |
| Single-row and cross-entity invariants (`#[must]`) | LinqR `Policy<T>` + `Data` reverse-dependency index (`LogicalPlan::needed_fields` + `ProxyOf<Parent>` traits, `KOR-ADR-009`/`010`). | Cross-crate policy contributions (`P1a`, M0 case 13) fit `Vec<&PolicyContribution<T>>` in `F3`/`F4`, provided `Module` nesting does not block route selection (`ce1`). |
| Concurrency and provenance (`Tracked<T>`, `&Agent` decision reads) | Instance observation (`Tracked<T>`) + transaction reconciliation ledger (`KOR-ADR-004`/`010`/`011`). | Independent of `F3` DI; enforced by `Data` and the relational family (`BEGIN IMMEDIATE` on SQLite, parent locking / `SERIALIZABLE` on PostgreSQL). |
| Projection and `#[protected]` developer sovereignty | `#[view(Ticket)]` (`AttentionItem` omits revision token) + leaf delivery defaults yielding to authored values (`KOR-ADR-002`/`016`, `ADR-003` retired). | Requires **open field metadata (`Note` + `ColumnOrigin` lineage from LinqR 0.4.1)** so `Web`, `MCP`, and `Classification` read `#[protected]` without `kor-core` owning a masking engine. |
| Three-year change (`Subscription::can_auto_renew`) | Domain method (`due(day) && auto_renew && outstanding_cents == 0`), consumed by live dashboard, nightly job, partner API, and chapter report. | **Context-recovery gap:** Today `Plan` (`plan.rs:248`) drops dependency edges! Unless every consumer registration (`Web` route, `MCP` tool, `Outbox` reaction, `Watch` stream, third-party `Report`) records a typed causal edge pointing back to `Subscription::can_auto_renew` (and flags opaque Rust closures honestly), a maintainer or coding agent running `kor explain` / `kor diff` still has to grep the codebase to rediscover consumers. |

### 3.3 No database: occurrence bot/ETL and watching KoR's own availability

Tracing [linqr-watch.md](linqr-watch.md), [capability-graph.md](../architecture/capability-graph.md#from-a-declaration-to-a-live-answer), and `F8`/`F9` ([foundation.md](../plans/foundation.md#f8--maintain-a-question-on-demand)):

1. **Zero work on declaration and refinement:**
   `let mentions = Post::watch(|p| p.mentions_me);` and `let familiar = mentions.watch(|p| p.author_followed);` construct pure LinqR predicate compositions (`Rule<Post>`). Zero sockets, channels, timers, or tasks exist. Refining `familiar` leaves `mentions` immutable and reusable.
2. **What starts on the first `.when(...)`:**
   - Inside a `Module` definition, `.when(Entered, notify_me)` records a dormant watch registration on that `Module` (so the semicolon does not drop and cancel it, per `linqr-watch.md` probe 2); activation waits until `plan.start()` or host run.
   - Inside a running execution scope, `.when(...)` returns a `Subscription` guard owned by the caller and registers the buffered delta receiver **before** taking the baseline snapshot (closing the 4-step startup race reproduced in `linqr-watch.md`).
3. **Occurrences versus changing answers:**
   - *Bot / ETL over transient feed:* Uses `linqr::Router` occurrence semantics. Two identical temperature or post payloads remain two distinct occurrences; no `KeyedView` state table is allocated unless a consumer asks a keyed membership question.
   - *Watching KoR's own availability (`Capability::watch(|c| c.required).watch(|c| c.unavailable)`):* Uses `KeyedView` (keyed by installation `path`) or aggregate boolean state (`any_route_ready`). An outage already present in the baseline populates the initial answer without firing a synthetic `Entered` alert. Two consecutive failed health probes leave `unavailable == true` and emit zero duplicate `Entered` alerts. A timed episode ("unavailable for 10s", `F9`) advances via explicit clock inputs from `F7`/`linqr-stream` even while no socket events occur.
   - **Why `F6` must be amended before `F8`:** `F8`'s stated goal is to drive live availability changes from the `F6` `Shared` resource into `F4` capability facts without Data. Right now `Shared<T, E>` (`shared.rs`) has no state observer hook and `Plan` (`plan.rs`) only accepts one-shot synchronous `capabilities_with` closures! Connecting `Shared` lifecycle transitions (`Idle -> Opening -> Ready / Unavailable -> Closing`) to `Plan`'s capability source is the exact bridge `F8` needs.
4. **Missed changes, revocation, recovery, and last release:**
   The source adapter owns sequence cursors and reports `CursorGap` / `Overflow` explicitly so the host can resynchronize against a fresh baseline rather than fabricating completeness. Authority is rechecked before refresh and before delivery; revocation aborts the watch with `AccessDenied` and zero synthetic `Exited` events. When the last `Subscription` (or last started `App` installation) drops, `Shared` closes the upstream feed after accounting for in-flight callbacks.

---

## 4. Ranked findings and next capability to prove

### 4.1 Material findings ranked by impact and reversibility

#### 1. Hierarchical module composition (`F0`) breaks `F4` selection (`Catalog::branch`)
- **Cited source:** [catalog.rs](../../core/kor/src/compose/catalog.rs#L169-L196) (`Catalog::named`, `Catalog::branch`), [plan.rs](../../core/kor/src/compose/plan.rs#L22-L92) (`Module` missing `select`, `App::select`), verified by external probe `ce1`.
- **Consequence for authors:** Any reusable `Module` bundling two named implementations of `T` becomes unselectable as soon as it is installed via `.with(module)` or nested inside a suite (`ERP -> Accounting`, `Marketing -> Poster`). Authors are forced to break encapsulation and hoist internal providers to depth 1 of `App`.
- **Smallest alternative:** Allow `Module::select::<T>(path)` (resolved relative to that `Module`'s subtree) and allow `App::select::<T>("erp/accounting/receivables")` (matching named ancestor segments along `Installation::path`), with an outer `App::select` overriding a module's local default under Law 6 (Developer Sovereignty).
- **Proposed public Rust expression:**
  ```rust
  fn accounting() -> Result<Module, CompositionError> {
      Ok(Module::new()
          .with_named("receivables", Ledger("AR"))?
          .with_named("payables", Ledger("AP"))?
          .select::<Ledger>("receivables")) // local default, valid standalone or nested
  }

  let suite = App::new()
      .with_named("erp", Module::new().with_named("accounting", accounting()?)?)?
      .select::<Ledger>("erp/accounting/payables") // sovereign host override at any depth
      .build()?;
  ```
- **Evidence that would change our mind:** A real third-party suite (`ERP` or `Marketing`) disambiguating two internal providers of the same capability contract under `App::new().with_named("erp", erp())` using the current `path[..1]` implementation without flattening `erp()`.

#### 2. `Shared<T, E>` leaks transient caller scope across `.await` and is invisible to `Plan`
- **Cited source:** [shared.rs](../../core/kor/src/shared.rs#L225-L354) (`Claim::poll`, `Claim::retire`), [plan.rs](../../core/kor/src/compose/plan.rs#L112-L171) (`Plan`), verified by external probes `ce2` and `ce3`.
- **Consequence for authors:** Canceling the first waiter transfers polling of an in-flight `Shared` opener (or closer) to another caller's ambient scope mid-future (`ce2`). Consumers must depend on `&Shared<T, E>` (and concrete provider error `E`), `plan.capabilities()` stays blind to open leases and failures (`ce3`), and dropping `Plan` silently abandons unpolled async `with_shutdown` tasks on private third-party types (`ce3`).
- **Smallest alternative:** Bind each installed `Shared` to its owning installation's `ExecutionScope` (`F7`) so `open` and `close` poll under installation scope while each caller's wait obeys the caller's deadline/cancellation; erase `E` into `Arc<dyn Error + Send + Sync>` at the `Catalog` boundary (or keep typed `Shared<T, E>` implementing a small internal `ManagedResource` trait); expose lock-free/mutex snapshot state (`Readiness`, active lease count) to `plan.capabilities()`; and add `pub async fn shutdown(&mut self)` on `Plan` to drain all installed async resources in reverse order.
- **Proposed public Rust expression:**
  ```rust
  // Contributor installs Shared; Plan tracks readiness, installation scope, and async shutdown.
  let mut plan = App::new().with(gateway::module()).build()?;
  // Live capability facts reflect Shared state without manual side-maps:
  let active = plan.capabilities().query(|c| c.readiness == Readiness::Ready).count()?;
  // Drains all pending async close tasks, including private contributor types:
  plan.shutdown().await;
  ```
- **Evidence that would change our mind:** Showing how `F8` can watch a private third-party `Shared::with_shutdown` resource and how `F9` can shut it down cleanly on host exit without `Plan` knowing installed `Shared` resources exist.

#### 3. `Resolved<T>` erases setting identity to `T`, silently cross-wiring primitive settings
- **Cited source:** [settings.rs](../../core/kor/src/settings.rs#L12-L52) and [settings.rs](../../core/kor/src/settings.rs#L148-L161) (`Setting<T>`, `Resolved<T>`), [settings.rs](../../core/kor/tests/settings.rs#L63-L81), verified by external probe `ce4`.
- **Consequence for authors:** Two modules resolving `Setting<bool>` or `Setting<u16>` collide in `F3` type-directed binding, and forgetting to install one module's `Setting<bool>` silently injects an unrelated module's `Resolved<bool>` (`ce4`). Modules also cannot declare settings that resolve automatically from an installed `Deployment` with per-installation overrides.
- **Smallest alternative:** Tie each setting declaration to a distinct zero-sized marker or `SettingKey` trait (`pub trait SettingKey { type Value: FromStr + Send + Sync + 'static; const KEY: &'static str; fn default() -> Self::Value; }`, generated by a 5-line declarative macro `kor::setting!(pub MaxRetries: u8 = "http.retries", 3);`), yielding `Resolved<MaxRetries>` with distinct `TypeId` and `Deref<Target = u8>`. Move `toml_edit` into a separate `kor-toml` or `kor-settings` crate when the workspace splits.
- **Proposed public Rust expression:**
  ```rust
  kor::setting!(pub TlsVerify: bool = "tls.verify", true);
  kor::setting!(pub DevInsecure: bool = "dev.allow_insecure", false);

  fn connect(verify: &Resolved<TlsVerify>) -> bool {
      **verify // distinct TypeId; can never receive DevInsecure by mistake
  }
  ```
- **Evidence that would change our mind:** A compile-time guarantee preventing `&Resolved<bool>` in Module A from binding to Module B's `Resolved<bool>` under the current `Resolved<T>` signature.

#### 4. `Capability` drops dependency edges and `defer::<T>()` passes `build()` with zero candidates
- **Cited source:** [plan.rs](../../core/kor/src/compose/plan.rs#L94-L101) (`App::defer`), [plan.rs](../../core/kor/src/compose/plan.rs#L248-L269) (`Capability`), [catalog.rs](../../core/kor/src/compose/catalog.rs#L210-L266) (`Catalog::facts`), [plan.rs](../../core/kor/tests/plan.rs#L195-L219).
- **Consequence for authors:** `plan.capabilities()` is a flat list with no `inputs` / consumer edges, so `LinqR` queries in `F8` and `F10` cannot compute impact ("which required operations lose service if `primary` becomes `Unavailable`?"). Meanwhile, `defer::<T>()` succeeds at `app.build()` even when zero candidates of `T` are installed (`Support::Missing`), turning a missing adapter crate into a late call-time failure.
- **Smallest alternative:** Retain `dependencies: Vec<CapabilityEdge>` (or `plan.edges()` as a second `Queryable` table of `(consumer_path, input_type, provider_path, optional)`) alongside `plan.capabilities()`, validate each installed candidate's transitive dependencies during `defer::<T>()`, and require at least one installed candidate for `defer::<T>()` unless `defer_optional::<T>()` is explicitly chosen.
- **Proposed public Rust expression:**
  ```rust
  let impacted = plan.edges()
      .query(|e| e.provider_path == failing_path && !e.optional)
      .all()?;
  ```
- **Evidence that would change our mind:** Answering `F10`'s exit query ("why is a resource open, what still needs it, and what would lose service if it disappeared?") using `plan.capabilities()` alone without re-walking private `Catalog` internals.

#### 5. Missing horizontal Wave 1D ("Lego connectors") between `F11` and `PoC 0`
- **Cited source:** [foundation.md](../plans/foundation.md#functional-milestones) (`F10` and `F11` jumping directly to `PoC 0`), [prototype.md](../plans/prototype.md), [composability.md](composability.md#keep-the-shared-vocabulary-open).
- **Consequence for authors:** Without a small pre-pillar wave establishing (`a`) `Posture` (`Development` versus `Production` gates + auditable default/fallback catalog keys), (`b`) open `Scope` dimension contributions, and (`c`) two-phase `Contribute -> Freeze` facet targets, `PoC 0` and `M0` risk embedding closed classification/scope structs inside `kor-data` (repeating `.NET Koan`'s `FieldPolicy.MayLeave(Egress.Agent)` and `InternalsVisibleTo` coupling).
- **Smallest alternative:** Add a focused Wave 1D (`F12` or `P0.5`, ~150 lines in `core/kor`) proving two unrelated dummy contributors (`RegionScope` + `PostureGate` + an open `Facet` target) compose and emit boot-time fallback/posture advisories before writing a line of SQLite, PostgreSQL, or Media code.
- **Proposed public Rust expression:**
  ```rust
  let plan = App::new()
      .posture(Posture::Production) // refuses DevelopmentOnly dev-auth or unacknowledged fallbacks at build()
      .with(tenancy::module())
      .with(storage::module())
      .build()?;
  ```
- **Evidence that would change our mind:** Demonstrating in `PoC 0` that `Tenancy`, `SoftDelete`, `Classification`, `Storage`, and `Data` share scope axes, field notes, and `Dev`/`Prod` posture advisories with zero cross-contributor imports and zero additions to `kor-core`.

---

### 4.2 The next capability to prove

**Prove Wave 1A + Wave 1B (`F4r` hierarchical selection + `F2r` nominal settings + `F7` execution scope integrated with `F6r` `Shared` lifecycle) before `F8`.**

1. **Actual prerequisites:**
   - Existing `F0` and `F1` `App` / `Module` / `Installation` tree ([lib.rs](../../core/kor/src/lib.rs), [module.rs](../../core/kor/src/module.rs)).
   - Existing `Catalog` and `Graph` resolver ([compose.rs](../../core/kor/src/compose.rs), [catalog.rs](../../core/kor/src/compose/catalog.rs)).
   - Existing `Shared<T, E>` state machine ([shared.rs](../../core/kor/src/shared.rs)).
   - Zero async runtime dependency (`std::task` + `poll_fn` wrapper carrying scoped context per poll), zero `unsafe`, zero Data/Web/driver crates.

2. **One observation that would falsify the design:**
   Install the same reusable `accounting()` module (containing two named `Shared::with_shutdown` loopback listeners and a `Setting<bool>`) inside **two independent `App` hosts** (`standalone` and `suite -> erp -> accounting`) running interleaved tasks on one single-threaded executor. Have Tenant A in `suite` start leasing the selected `"erp/accounting/receivables"` listener and cancel mid-open while Tenant B in `suite` awaits the same listener and `standalone` leases `"receivables"`. Then drop Tenant B's lease synchronously and call `suite.shutdown().await`.
   The design is **falsified** if any of the following occurs:
   - `"erp/accounting/receivables"` cannot be selected without flattening `erp` (`ce1`);
   - an unrelated `Setting<bool>` cross-wires into `accounting` (`ce4`);
   - the shared listener's opener observes Tenant A's or Tenant B's caller scope instead of `suite`'s installation scope across `.await` (`ce2`), or leaks into `standalone`;
   - `suite.capabilities()` fails to reflect `Readiness::Ready` while the lease is held; or
   - `suite.shutdown().await` fails to drive the private listener's async close callback to completion before returning (`ce3`).

3. **What remains when the example is removed:**
   Delete `accounting`, `erp`, `Tenant`, and the test listeners. What survives in `kor` is:
   - Arbitrarily nestable `Module` composition with local defaults (`Module::select`) and sovereign hierarchical overrides (`App::select("a/b/c")`).
   - Collision-proof nominal `Setting` bindings.
   - Task-safe `ExecutionScope` propagation across `.await` (isolating multiple `App` roots and narrowed sub-scopes without ambient leaks).
   - Installation-scoped `Shared` resource acquisition, live `Readiness` / dependency-edge projection into `LinqR`-queryable `Plan` tables, and deterministic `Plan::shutdown().await` ready for `F8` live watches.
