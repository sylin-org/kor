# Historical evidence for the M0.3c decisions

The [specialist](m03c-specialist-review-prompt.md) tested `d235c6a`. The source citations below point to that checkpoint. This is a record of a review conducted under the [earlier ADRs](../architecture/decisions.md). Its instructions to implementors expired with the review.

Three findings remain useful when reading the evidence. Schema verification and writes can disagree about a destination. A capability supplied by Archive can leak into unrelated models. An application can pay for isolation it never requested. Check for those effects independently against the [current design](../architecture/ownership.md). The earlier proposed edit restrictions, tenant representation, helper APIs and sequencing carry no authority over this checkout.

<details>
<summary>Original specialist testimony and probes at d235c6a, quoted for historical comparison</summary>

> # Independent review of KoR through M0.3c
>
> *Implementation checkpoint reviewed: `d235c6ab83a0c6a9e920eb33302c206cd6c646bb` (`d235c6a`). Repository `HEAD`: `54586ae`. The diff `d235c6a..54586ae` contains only [m03c-specialist-review-prompt.md](m03c-specialist-review-prompt.md) and its index entry in [docs/README.md](../README.md).*
>
> ## Verdict: repair first (a small M0.3d cleanup), then proceed to M0.4
>
> **Do not reorder the development graph.** The progression from `F0-F12.3` through `PoC 0` (`P0-P8`) and `M0.1-M0.3c` has produced a remarkably coherent foundation. The portable core, installation-scoped composition, F12 declaration assembly, independent capability families (`Data`, `Media`, `Storage`, `AI`), and native SQLite, PostgreSQL, and MongoDB adapters hold up under live execution and subtraction checks.
>
> **Insert a short, surgical repair checkpoint (`M0.3d`) before starting `M0.4` persistence expansion.** In a disposable verification harness against `d235c6a`, we reproduced two active defects in `M0.3a-M0.3c` and three architectural traps waiting immediately inside `M0.4`:
>
> 1. **Managed tables break relational verification, rule changes, whole-store audits, and handoff (`CE-1`).** `Table::ensure_managed` and `Table::ensure_related` create physical tables using `scoped_layout` (adding `__kor_scope_*` and `__kor_archived`), while `Table.layout` and `Bound.{parent, children}` retain the unscoped, unretained base layout. Calling `table.verify()`, `table.verify_with(...)`, `table.change_rules(...)`, or `related.audit()` on a branched or retained table fails immediately with `kor_data_relational::Error::Schema`. Worse, `Bound::audit(session, None)` omits `NOT __kor_archived` and omits `GROUP BY __kor_scope_*` and `JOIN p.__kor_scope_* = g.__kor_scope_*` when `focus` is `None`.
> 2. **Archive vocabulary is hardcoded onto universal `kor-data` types (`Archive` boundary leak).** Unlike [Branches](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/poc/0/branches/src/lib.rs), which is a true outside contributor over `kor::ScopeKey<T>`, [Archive](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/poc/0/archive/src/lib.rs) (`33` lines) only supplies an access callback to `kor_data::Retention<T>`. Every `Tracked<T>` and `Records<T>` in every KoR application exposes `.is_archived()`, `.archive()`, `.restore()`, `.archived_only()`, and `.including_archived()`, even when `p1-archive` is absent from `Cargo.toml`, failing at runtime with `Error::RetentionRequired`. Moving those five verbs onto contributor-owned traits in a disposable build turned an accidental `todo.archive()` in an unretained crate into a compile-time `E0599` while keeping all archive, capacity, and live watch suites green.
> 3. **Hard deletion in M0.4 will violate `KOR-ADR-004` (Case 15) unless `Intent::Create` stops resetting revisions to `1` (`CE-2`).** Both [relational/src/write.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/families/kor-data-relational/src/write.rs#L212) and [mongodb/src/write.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/adapters/kor-data-mongodb/src/write.rs#L58) initialize every created row at `revision = 1`. In our probe, deleting `Country("BR")` at revision `1` and recreating `"BR"` through `.save().await` allowed a stale `Tracked<Country>` from the first lifetime to match `revision = 1` and silently overwrite the new record.
>
> ### Strongest case against this recommendation
>
> One could argue for proceeding directly to `M0.4` because `M0.4` already touches the persistence and provisioning boundary, so fixing `scoped_layout` retention, non-reused revision tokens, and relationship multiplicity inside `M0.4` avoids an extra checkpoint. The reason to repair `CE-1` and the `Archive` surface first is discipline across waves: `M0.3a-M0.3c` claimed composed scope and archive pipelines, yet left half of `Table`'s own public methods (`verify`, `verify_with`, `change_rules`, `Related::audit`) broken on those exact tables. Fixing a defect from wave `N` inside wave `N + 1` blurs which test guards which contract.
>
> ---
>
> ## 1. Pass 1 baseline: author intent, minimum graph, and law tensions
>
> *(Recorded before inspecting `pillars/`, `families/`, `adapters/`, or `poc/0/` sources.)*
>
> ### 1.1 Smallest Rust an author should expect to write
>
> An application author saving and editing a `Todo` wants to declare the domain struct, create an instance with a fresh key, save it, mutate fields in ordinary Rust, save again, and recover their unsaved value on conflict:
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
> let mut todo = new!(Todo { title: "Buy coffee".into(), done: false })
>     .save()
>     .await?;
> todo.done = true;
> todo.save().await?;
> ```
>
> An outside contributor adding a rule wants one module entry point with no knowledge of web servers, SQL dialects, or manual host schema calls:
>
> ```rust
> pub fn module() -> kor::Module {
>     kor::Module::new().with(
>         Policy::<Todo>::new().must("done_titled", "Name the task.", |t| {
>             !t.done || !t.title.is_empty()
>         })?,
>     )
> }
> ```
>
> Changing a destination should layer cleanly from caller (`cover.save_to("press").await?`) to scope (`app.scope(work).with(store)`) to contributor fallback (`picture.save_preferring(self.gallery).await?`), where an explicit or scoped caller choice always wins over a contributor preference and never moves an already-tracked record across stores. Watching a condition (`Todo::watch(|t| !t.done).when(open).otherwise(close)`) should acquire nothing until subscribed and release when its owning scope exits.
>
> ### 1.2 Minimum dependency graph and first divergence
>
> - **Build host (`proc-macro`):** `kor-macros` and `linqr-macros`.
> - **Portable core (`wasm32` clean, zero I/O, zero executor):** `linqr` (`default-features = false`) and `kor` (`AppBuilder`, `App`, `Module`, `Scope`, `Setting`, `Shared`, `Lifecycle`, `assemble`, `explain`, `Id<T>`, `ScopeKey<T>`).
> - **Independent pillars:** `kor-data`, `kor-storage`, `kor-media`, `kor-ai`, none depending on concrete drivers or on each other.
> - **Capability families:** `kor-data-relational` (using `linqr-store` compiler functions without LinqR drivers), `kor-data-document`, `kor-data-vector`.
> - **Leaf adapters:** `kor-data-sqlite`, `kor-data-postgres`, `kor-data-mongodb`, `kor-data-pgvector`, `kor-storage-file`, `kor-ai-ollama`.
> - **Orthogonal contributors:** `branches` (on `kor` alone), `archive` (on `kor` + `kor-data`), `poster` and `marketing` (on public `Media` and `Data` contracts).
>
> **First divergence between our graph and KoR's current tree:**
> 1. **Manual host provisioning ceremony:** In KoR today, the host author constructs `Arc<Table<T>>` outside `AppBuilder`, passes `store_shared(table.clone())`, and then manually runs `app.scope(table.ensure_managed()).await??` or `app.scope(agents.ensure_related(&tickets)).await??`. When an outside crate contributes a rule, scope key, or relationship, requiring the host author to wire table pairs manually leaks contributor topology into startup boilerplate.
> 2. **`Archive` depth:** In [capability-graph.md](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/docs/architecture/capability-graph.md#four-stars-one-entity-operation), `Branches` attaches to `Core` while `Archive` reaches into `Data` and `Relational` limit checks. Source inspection confirmed that `Archive`'s mechanics live inside `kor-data` and `kor-data-relational` rather than behind a contributor seam.
>
> ---
>
> ## 2. Alignment with the eight laws and ranked deviations
>
> ### Where the implementation excels
>
> - **Foundation (`F0-F12.3`):** Every finding from the `F11` review was resolved cleanly. [roles.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/core/kor/src/roles.rs) binds shared multi-role constructors through ordinary borrowed `Function<Args>` inputs (`0..=12` parameters in [signature.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/core/kor/src/compose/signature.rs)). [assembly.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/core/kor/src/compose/assembly.rs) (`assemble`) and `build_if` let targets combine zero or more visible declarations at build time with full installation provenance while keeping providers demand-driven.
> - **Recursive contributor sovereignty (`P0-P8`):** `kor-media` operates on pixels with zero dependency on `kor`, `kor-data`, or `linqr`. [Sound](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/poc/0/sound/src/lib.rs) adds WAV duration queries and external byte placement without teaching `Core`, `Data`, `Storage`, or `#[entity]` about audio. [Poster](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/poc/0/poster/src/lib.rs), [Marketing](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/poc/0/marketing/src/lib.rs), and [Press](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/poc/0/press/src/lib.rs) compose across crate boundaries and survive after host shutdown.
> - **Dynamic store routing and asymmetric peer contracts (`M0.3a-M0.3c`):** [route.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/pillars/kor-data/src/route.rs) resolves store selection before dispatch and compares both `Arc::ptr_eq(&old.source, &source)` and full `Partition` on `Tracked<T>`. Our independent probe (`CE-4`) also verified two paths missing from the existing suite:
>   1. Retaining only the child (`archive::<Ticket>()` without `archive::<Agent>()`) while mounting an `Agent`-only host correctly propagates `[0xfa, 0, 1]` through `__kor_writers`, allowing `Agent` capacity reduction when its only ticket is archived and refusing with `over_limit` after restore.
>   2. Multi-statement split-batch `Ticket::find_many` (`keys_per_query = 1`) preserves branch isolation, archive filtering, and `Permit` row rules in a single read snapshot.
>
> ### Ranked deviations and defects
>
> #### D1 (High, Confirmed by `CE-1`): Base `Layout` diverges from managed `scoped_layout` across relational verification, audits, rule updates, and handoff
> - **Source:** [mapping.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/families/kor-data-relational/src/mapping.rs#L437-L500), [limit.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/families/kor-data-relational/src/limit.rs#L155-L220), [limit.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/families/kor-data-relational/src/limit.rs#L365-L421), [handoff/mod.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/families/kor-data-relational/src/handoff/mod.rs#L47-L136).
> - **Reproducer (`CE-1`):** Provision `Agent` and `Ticket` with `branches` and `archive` via `ensure_related`. Save an agent and archive a ticket. Calling `agents.verify().await`, `tickets.verify_with(&policy).await`, `related.audit().await`, or `tickets.change_rules(&old, &new).await` returns `Err(kor_data_relational::Error::Schema)`. Furthermore, `Bound::audit(session, None)` omits `NOT __kor_archived` and `GROUP BY __kor_scope_*` / `JOIN p.__kor_scope_* = g.__kor_scope_*`, so whole-store audits would conflate branches and count archived assignments.
> - **Affected author & owner:** Operations/application authors verifying schemas, auditing data, rotating rules, or running offline handoffs. Smallest owner: `kor-data-relational` (`Table` and `Bound`).
>
> #### D2 (High, Confirmed by `CE-2`): `Intent::Create` resets revisions to `1`, breaking `KOR-ADR-004` and M0 Case 15 as soon as hard deletion lands
> - **Source:** [families/kor-data-relational/src/write.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/families/kor-data-relational/src/write.rs#L212), [adapters/kor-data-mongodb/src/write.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/adapters/kor-data-mongodb/src/write.rs#L58).
> - **Reproducer (`CE-2`):** Save `Country { code: "BR", .. }` (gets `revision = 1`), hold `stale_v1`, delete the `"BR"` row, and recreate `Country { code: "BR", .. }` via `.save().await` (again gets `revision = 1`). Calling `stale_v1.save().await` succeeds and silently overwrites the recreated lifetime.
> - **Affected author & owner:** Every application author relying on `Tracked<T>` optimistic concurrency across record deletion and key reuse. Smallest owner: each storage family (`kor-data-relational` and `kor-data-document` / `kor-data-mongodb`), allocating revisions from a persistent per-table or per-store monotonic high-water mark (or non-reused token) that survives row deletion and database restart.
>
> #### D3 (High, Confirmed by `CE-3`): `Table<T>` caps relationships at one (`Option<Arc<Bound>>`), forbids cross-scope parents, and rejects `save_together` on related models
> - **Source:** [mapping.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/families/kor-data-relational/src/mapping.rs#L15), [limit.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/families/kor-data-relational/src/limit.rs#L76), [limit.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/families/kor-data-relational/src/limit.rs#L133-L138), [write.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/families/kor-data-relational/src/write.rs#L34-L39), [README.md](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/README.md#L179).
> - **Reproducer (`CE-3`):**
>   1. On `Agent` and `Ticket` linked by `staffing()`, calling `save_together([&mut agent, &mut ticket]).await` (shown in [README.md](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/README.md#L179)) returns `Err(kor_data::Error::Incompatible)` even when renaming `agent.name` and `ticket.subject`, because `Table::stage` rejects `self.limit.is_some()`.
>   2. Linking a global or tenant-scoped `Agent` (`0` contributed scope keys) to a branch-scoped `Ticket` (`branches::<Ticket>()`) fails in `ensure_related` at `if !a.names().eq(b.names())` with `Err(SqlError::Incompatible)`, blocking M0 Case 23 (*"Allow a global catalog"*).
>   3. Attaching a second relationship to `Ticket` (for example, enforcing live parent integrity on `reporter: Option<Id<Agent>>` or `Customer` alongside `assignee`, M0 Case 3 and Case 23) fails because `self.limit` holds at most one `Bound`.
> - **Affected author & owner:** Domain authors modeling more than one foreign reference or referencing global catalogs, and callers of `save_together`. Smallest owner: `kor-data-relational` (generalizing `limit: Option<Arc<Bound>>` to a `Vec` of relationship bounds resolved against the target parent's declared `ScopeKeys<P>`, and running final-state checks at the end of `StagedEdit::commit`).
>
> #### D4 (Medium-High, Confirmed by subtraction trial): `Archive` verbs pollute universal `Tracked<T>` and `Records<T>`, and dirty `archive()`/`restore()` misreport `Error::Conflict` after opening a write transaction
> - **Source:** [poc/0/archive/src/lib.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/poc/0/archive/src/lib.rs#L1-L33), [pillars/kor-data/src/record.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/pillars/kor-data/src/record.rs#L484-L513), [pillars/kor-data/src/query.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/pillars/kor-data/src/query.rs#L41-L49), [families/kor-data-relational/src/write.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/families/kor-data-relational/src/write.rs#L344-L365).
> - **Reproducer (`CE-3` + removal trial):**
>   1. Without `p1-archive` in `Cargo.toml`, `Tracked<Todo>::archive` still compiles and fails only at runtime with `Error::RetentionRequired`.
>   2. Mutating `dirty.subject = "Unsaved".into()` on `Tracked<Ticket>` and calling `dirty.archive().await` opens a `BEGIN IMMEDIATE` / `SERIALIZABLE` write transaction (`CountBegins == 1`), fails an undocumented all-column SQL `WHERE` clause in `kor-data-relational`, and returns `Error::Conflict` (*"The write conflicted. Read the current record before retrying."*) when no concurrent write occurred. If another family later matches only `(key, revision, archived)`, `kor-data` will not catch the dirty handle at all.
>   3. `Records<T>` has no `find_many`, so `Ticket::archived()` and `Ticket::including_archived()` cannot batch-lookup keys.
>   4. `Tracked<T>` lacks `impl<T: HasKey + Debug> Debug for Tracked<T>`, breaking standard `.unwrap_err()` and assertion ergonomics in application tests.
> - **Affected author & owner:** All `kor-data` application and family authors. Smallest owner: `kor-data` (keep `Observed` clean-scalar baseline or dirty bit on `Tracked<T>` to reject dirty transitions before I/O with a dedicated diagnostic; move user-facing archive verbs onto the archive contributor trait; add `Records::find_many` and conditional `Debug` on `Tracked<T>`).
>
> #### D5 (Medium-High, Confirmed by `CE-5` and Koan comparison): Hardcoded same-table `Tenant(i64)` and column-only `ScopeKey` realization miss Koan's `Logical` / `Container` / `Physical` isolation grades (plus `WatchQuery` whole-record permit requirement)
> - **Source:** [pillars/kor-data/src/record.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/pillars/kor-data/src/record.rs#L21-L33), [pillars/kor-data/src/route.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/pillars/kor-data/src/route.rs#L198-L241), [families/kor-data-relational/src/mapping.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/families/kor-data-relational/src/mapping.rs#L105), [families/kor-data-relational/src/mapping.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/families/kor-data-relational/src/mapping.rs#L223-L265), [pillars/kor-data/src/watch.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/pillars/kor-data/src/watch.rs#L23-L44).
> - **Evidence from Koan (`DataScopePlan.cs` and `TenancyModule.cs`) vs KoR at `d235c6a`:**
>   1. In .NET Koan, omitting `Koan.Tenancy` is a structural no-op (zero tenant columns). Installing `Koan.Tenancy` contributes a `tenant` scope dimension carrying an `IsolationGrade`: `Physical` (separate databases/sources, strongest isolation), `Container` (separate tables/collections in one database, middle isolation), or `Logical` (shared table with a managed column, weakest isolation). Each pillar realizes that grade in its own mechanics without domain code changing.
>   2. In KoR today, two problems compound: first, `kor-data` hardcodes `Tenant(i64)` (`__kor_tenant BIGINT`, silently defaulting to `0`) into every SQL table and MongoDB document even when no tenancy contributor is installed; second, `kor-data-relational` unconditionally realizes every `ScopeKey<T>` as a **same-table `Logical` column** (`__kor_scope_<key>`). As a result, in [routes.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/poc/0/partitions/tests/routes.rs), even when West is routed to a dedicated PostgreSQL database and East to a dedicated SQLite file (`Physical` isolation), every table still carries `__kor_tenant`, `__kor_scope_tenant`, and `__kor_scope_branch` columns and redundant `WHERE` predicates!
>   3. Notice how naturally `linqr-store` already supports `Container` isolation: `PhysicalTemplate` holds no table name (`compile_relational` is relation-name-free and `render_sql_with_tables` binds `&[relation_name]` per execution). Thus `Physical` selects the `Store`, `Container` qualifies the table/collection name with zero extra columns or query recompilation, and only `Logical` adds a managed column.
>   4. Separately (`CE-5`), under a `Permit` denying `#[protected] description`, `Ticket::records().under(&supervisor).select(AttentionItem::project).all().await` succeeds, while `WatchQuery` (`watch.rs`) fails with `WatchError::Revoked` because it executes `plan.all()` (whole `Tracked<Ticket>`) before projecting in Rust.
> - **Affected author & owner:** Multi-tenant and multi-branch application authors and scope contributors. Smallest owner: `kor` (`ScopeKey` isolation grade / contributor setting) + `kor-data` and families (`Data` scope realization retiring hardcoded `Tenant(i64)`).
>
> ### Older binaries and peer-only writers (Section 3, Question 3)
>
> - **Actual pre-M0.3c binary (`9a00874`) against an M0.3c retained database:** At `9a00874`, `Prepared::verify` called `contract::check(session, dialect, &self.layout.name, &self.description)`, requiring exact byte equality (`actual == expected`). Because `M0.3c` (`d235c6a`) appends `[0xfa, parent, children]` to **both** parent and child rows in `__kor_writers` whenever either endpoint uses retention, a real `9a00874` binary mounting the unretained peer fails closed with `Error::Incompatible`. It cannot accept an archived parent or over-count an archived child.
> - **Distinction from `archive_capacity.rs`:** `independent_hosts` in [archive_capacity.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/poc/0/partitions/tests/archive_capacity.rs#L126-L167) exercises two `d235c6a` hosts, where the unretained peer binary already knows how to parse the `[0xfa, parent, children]` suffix in `Bound::verify` and inject `AND NOT __kor_archived`. Rolling out retention onto an already-populated production store will require an explicit `ALTER TABLE ... ADD COLUMN "__kor_archived"` + atomic dual-contract upgrade step under `contract::drain` / `change` (not yet implemented).
>
> ### LinqR 0.4.1 boundary assessment
>
> - **Keep pinned `linqr = "=0.4.1"` unchanged for M0.4.** The scalar `TerminalDemand::Count` handling in [execute.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/families/kor-data-relational/src/execute.rs#L190-L195) matches LinqR 0.4.1's physical contract cleanly and needs no upstream change.
> - **Temporary KoR code slated for later removal:** [core/kor-macros/src/rules.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/core/kor-macros/src/rules.rs) (`Invariants` trait generation) and [core/kor/src/declared.rs](https://github.com/sylin-org/kor/blob/d235c6ab83a0c6a9e920eb33302c206cd6c646bb/core/kor/src/declared.rs#L71-L92) (`PolicySource` autoref dispatch) exist solely because LinqR 0.4.1's `PolicyExt` has an empty blanket fallback in generic contexts and `#[derive(Queryable)]` emits `::linqr` paths. Once a published LinqR `0.4.2+` release ships `DeclaredPolicy::declared_policy()` and configurable macro crate paths (`#[linqr(crate = "::kor::__linqr")]`), delete `kor-macros/src/rules.rs` and `Invariants`/`PolicySource`, re-export `linqr` privately from `kor`, and lock in a single-dependency domain crate (`kor` only in `Cargo.toml`) on Rust 1.89 and `wasm32`.
> - **One new upstream request for LinqR (needed before M1/M2 tracked pagination):** `SeekOp<Out>` currently erases `WholeRow` vs `Projected` mode (`core/linqr/src/exec.rs`), preventing `kor-data` from distinguishing tracked entity pages from projected view pages at compile time.
>
> ### Status of all 25 M0 acceptance cases at `d235c6a`
>
> | Status | M0 cases | Assessment at `d235c6a` |
> | --- | --- | --- |
> | **Proven (7)** | **1, 4, 5, 6, 13, 16, 20** | Verified across SQLite and PostgreSQL (including multi-process races for Case 1 and Case 4, row+column `Permit` ordering ahead of `take(1)` in Case 5, branch/tenant isolation before session open in Case 6, cross-crate `Policy<T>` assembly in Case 13, verbatim `#[protected]` round-trip in Case 16, and concrete `T::model_policy()` binding in Case 20). *Note on Case 20:* SQLite/Postgres audits currently check capacity/parent integrity (`Related::audit`), while general `Policy<T>` failure-predicate pushdown audits remain planned for M2. |
> | **Partial (8)** | **3, 7, 8, 9, 18, 19, 22, 23** | **3:** Single `CountLimit` skips unchanged `assignee`, but `Table` rejects a second enforced link on `reporter`. **7:** Archive `restore()` rechecks capacity and live parent, but hard-delete tombstones vs retention are not yet separated. **8:** `WhileMatching`/`Enter`/`Exit` outbox rows commit without listeners and `kor::watch::Access` revokes cleanly without synthetic exits, but `Outbox` lacks multi-key branch partitions and `WatchQuery` lacks projected-permit watches (`CE-5`). **9:** Failed `save` and `save_together` leave in-memory stamps unchanged; command rollback awaits M0.5. **18:** Detached `save`, `upsert`, and archive refusal work, pending M0.4 recovery ergonomics polish. **19:** Key/route/scope/stale refusals work, but permission-filtered conflict diffs vs `Conflict::Unavailable` are not implemented (`Error::Conflict` is unit today). **22:** `Tracked<T>` reads, `Reporting<M>`, partial-grant refusal (`CE-5`), and compile-time `Entity.distinct()` refusal work; `SeekOp` pagination remains rightly disabled. **23:** Live scoped parent and peer-retention checks work for one equal-scope pair, but global catalog parents (`CE-3`), multi-parent tables, and parent+child creation in one transaction (`save_together` only supports `Edit` on unlinked tables) are still open. |
> | **Planned (9)** | **2, 10, 11, 12, 14, 17, 21, 24, 25** | Belong to **M0.4-M0.7**: `#[command]` sibling modules (`call`, `preview`, `submit`) and active-owner shift entry (`on_shift` on `Sam -> Jo`, Cases 2, 17, 21); pre/post-commit cancellation and durable operation receipts (Cases 10, 11); `OnDeploy::NewTransitionsOnly` and `prepare_reply` crash recovery / private-edit draft protection with real inference (Cases 12, 14, 24); `RetryIds` integration with managed command retries (`RetryIds` already works in `core/kor`, Case 25). |
> | **Contradicted if unaddressed (1)** | **15** | **Key reuse across hard deletion:** Today's `Intent::Create` hardcodes `revision = 1` in both SQL and MongoDB (`CE-2`). Introducing hard deletion in M0.4 without a persistent non-reused revision source will immediately fail Case 15. |
>
> ---
>
> ## 3. Keep, simplify, delete, defer, and missed strategic opportunity
>
> ### Keep, simplify, delete, defer
>
> - **Keep:** `AppBuilder -> App`, contiguous-range lexical visibility (`Module::local`), `assemble` and `build_if`, `ScopeKey<T>`, `Tracked<T>` receipt binding `(source_ptr, partition, key, revision)`, `Database::transaction` (`BEGIN IMMEDIATE` / `SERIALIZABLE`), and `[&mut dyn Edit; N]` unsized array coercion in `save_together`.
> - **Simplify:**
>   1. **Host schema provisioning:** Let `kor-data-relational` register a managed schema verifier/provisioner during `.store(...)` / `.stores(...)` so the host can call one app-scoped provisioning or verification operation instead of juggling external `Arc<Table<T>>` pairs and calling `agents.ensure_related(&tickets)` by hand.
>   2. **Bind assembled `ScopeKeys<T>` and `Retention<T>` once into `Table`'s effective `Layout`** (or resolve them inside `verify`, `verify_with`, `change_rules`, `Related::audit`, `adopt_with`, and `Handoff`) so administrative and runtime paths never disagree on column shape (`CE-1`).
> - **Delete (proven in disposable build):**
>   Remove inherent `.is_archived()`, `.archive()`, and `.restore()` from `kor_data::Tracked<T>` and `.archived_only()`, `.including_archived()` from `kor_data::Records<T>`. Expose them through contributor traits in `archive` (backed by narrow `kor_data::retention` hooks) so unretained models never expose runtime-failing archive methods. In our removal trial, deleting those five inherent methods required zero changes to `core`, `families`, or `adapters`, produced a clean `E0599` when calling `todo.archive()` in `p1-relational`, and passed `p1-partitions` (`archive`, `archive_capacity`) and `p6-live` (`archive`).
> - **Defer:**
>   1. Do **not** build a generic multi-axis lifecycle state-machine engine in `kor-data` right now. Wait until a second real lifecycle contributor (such as legal hold or scheduled embargo) demands it.
>   2. Keep fluent future-chaining extension traits out of `Core` and `Data` (`P8` proved ordinary `async` functions are clearer and cheaper).
>
> ### Strategic opportunity missed outside tickets and artwork: edge-to-cloud local-first sync and simulation replay
>
> Look at the primitives KoR already possesses across `Core`, `Data`, and `LinqR` without noticing what they form together:
> - Portable `wasm32` domain models + `Policy<T>` single-row validation + deterministic `RetryIds` + deterministic `WatchClock`,
> - Monotonic per-record revisions + explicit `Partition` coordinates (`ScopeKey<T>`) + `StagedWrite` single-owner transactions,
> - `KeyedView` delta computation + `Outbox` durable transition records + file-backed `kor-data-sqlite` and server `kor-data-postgres` sharing one relational family.
>
> Outside traditional CRUD web apps or media pipelines, **industrial field appliances, clinical/POS offline terminals, and multiplayer or financial simulation harnesses** desperately lack a Rust meta-framework where the **exact same domain crate and `Policy<T>`** compiles to a browser/Wasm client or offline SQLite edge device, queues typed `#[command]` intents offline with deterministic `RetryIds`, and reconciles them against a central PostgreSQL branch host using the same conflict/refusal algebra (`Conflict` vs `Rejected(codes)`). Framing a local-first edge sync contributor (built purely on public `Data` + `Watch` + `Command` contracts) in M4/M5 would differentiate KoR from every Rust web/ORM stack (`Axum`+`SQLx`, `SeaORM`, `Loco`), none of which share portable rule/query ASTs across client Wasm, SQLite edge, and PostgreSQL cloud.
>
> ---
>
> ## 4. Concrete instructions and open decisions
>
> ### 4.1 Ordered brief for the KoR implementing agent (`M0.3d -> M0.4`)
>
> 1. **Close `M0.3d` before expanding `M0.4` write verbs:**
>    - **Author's sentence:** *"Verify or audit our branch and archive tables, and keep archive verbs out of models that never installed Archive."*
>    - **First failing outside tests to write:**
>      1. In `p1-partitions`, call `table.verify().await`, `table.verify_with(&rules).await`, `table.change_rules(&old, &new).await`, and `related.audit().await` on a branched + archived `Agent`/`Ticket` store (currently all four fail with `SqlError::Schema`, and `Bound::audit(None)` lacks branch grouping and `NOT __kor_archived`).
>      2. Add the asymmetric child-only retention case (`archive::<Ticket>()` alone with an `Agent`-only host reducing `capacity`) and split-batch `keys_per_query(1)` lookup under `Branches` + `Archive` + `Permit`.
>      3. Assert that `dirty.subject = "x"; dirty.archive().await` fails in `kor-data` **before** opening a SQLite/Postgres write transaction, with a distinct dirty-observation error rather than `Error::Conflict`, and add `impl<T: HasKey + Debug> Debug for Tracked<T>`.
>    - **Smallest change:** Move user-facing `.is_archived()`, `.archive()`, `.restore()`, `.archived_only()`, and `.including_archived()` onto `p1-archive` traits over `kor_data::retention` primitives; retain clean observed scalars (or a dirty check) on `Tracked<T>` so `archive`/`restore` reject uncommitted field edits before I/O; update `Table` verification/rule-change and `Related::audit` to honor assembled `ScopeKeys` and `Retention`.
> 2. **Proceed to `M0.4` (`Persistence`):**
>    - **Author's sentence:** *"Delete and recreate `Country(\"BR\")` without letting an old observation overwrite the new record; link `Ticket` to both a global catalog and an `Agent`; and commit related edits together."*
>    - **First failing outside tests to write:**
>      1. **M0 Case 15 (`Country("BR")` hard-delete + recreate + database restart):** Prove that a `Tracked<Country>` loaded before hard deletion fails with `Error::Conflict` after `"BR"` is recreated at a fresh lifetime, on both SQLite and PostgreSQL.
>      2. **M0 Cases 3 & 23 (Multiple relationships + cross-scope parent + grouped save):** Give `Ticket` two references (`assignee` with capacity limit, `reporter` or `Country` with live-parent integrity across global -> branch scope) and exercise `save_together` across related edits and parent+child creation on one transaction owner.
>      3. **M0 Cases 10, 11, 19 (Cancellation, lost commit reply, and authority-checked conflict details):** Exercise pre-admission and mid-flight cancellation and return `Conflict::Unavailable` without leaking existence or field diffs when the caller's current read `Permit` cannot see the conflicting row.
>    - **Smallest change:** Allocate non-reused revisions from durable store state (never resetting recreated keys to `1`); generalize `Table.limit` from `Option<Arc<Bound>>` to multiple relationship bounds joining on the *parent's* declared `ScopeKeys<P>`; run final-state relationship checks once at the end of `StagedEdit::commit`; and check host provisioning from assembled `App` state so hosts do not have to pair `ensure_related` manually.
>    - **What to leave alone:** Keep `linqr = "=0.4.1"` pinned. Do **not** build a generic multi-axis lifecycle engine in `kor-data`. Do **not** add fluent async future-pipeline traits to `Core` or `Data`. Leave `#[command]` generation, active-owner `on_shift` transition checks, and `RetryIds` command retry for `M0.5`, durable outbox/watch fan-out for `M0.6`, and `kor explain`/`verify`/`diff` CLI work for `M0.7`.
>    - **Subtraction & regression gate:** Run `python -B scripts/check_docs.py`, root workspace `--no-default-features` and `--all-features` on Rust `1.89.0` and stable, `wasm32-unknown-unknown` builds, `check_bootstrap.py`, `check_subtraction.py`, and `python -B scripts/check_prototype.py --mutate --postgres --mongodb` using one disposable `CARGO_TARGET_DIR` cleaned up on exit.
>    - **Stopping condition:** Pause after `M0.4` once Cases 3, 10, 15, 18, 19, 22, and 23 pass on both SQLite and PostgreSQL and the new fault mutations trip cleanly.
>
> ### 4.2 Separate note for the LinqR maintainer (non-blocking for M0.4)
>
> 1. When publishing the next point release (`0.4.2`), include `DeclaredPolicy::declared_policy()` and configurable derive/rule crate paths (`#[linqr(crate = "...")]`) already trialed at `053d16e`, allowing KoR to delete `core/kor-macros/src/rules.rs` and `core/kor/src/declared.rs` (`Invariants`/`PolicySource`) and drop `linqr` from downstream domain `Cargo.toml` manifests.
> 2. Before KoR implements tracked keyset pagination (`M1`/`M2`), preserve the `WholeRow` vs `Projected` mode parameter on `SeekOp` (and saved-question composition) so `kor-data` can return `Tracked<T>` pages for whole entities and plain `U` pages for views while rejecting projected untracked entities at compile time.
>
> ### 4.3 Architectural alignment confirmed with Leo (scope isolation grades) and one open decision
>
> 1. **Tenancy as a pure contributor with `IsolationGrade` (`Physical` / `Container` / `Logical`), retiring hardcoded `Tenant(i64)`:**
>    Following Koan's `TenancyModule` and `DataScopePlan`, tenancy must be an opt-in contributor rather than a hardcoded `__kor_tenant BIGINT DEFAULT 0` column on every table. When absent, tables carry zero tenant columns. When installed, a scope dimension (`tenant`, `branch`, `region`) carries its configured separation grade:
>    - **`Physical` (separate database/store, strongest):** Selects the `Store` binding in `kor-data`; adds **no** table suffix and **no** row column.
>    - **`Container` (separate table/collection, better):** Qualifies the physical relation name (reusing `linqr-store`'s relation-free `PhysicalTemplate` + `&[relation_name]` binding at zero recompilation cost); adds **no** row column.
>    - **`Logical` (shared table, fallback):** Adds `__kor_scope_<key>` to the table layout and mandatory filter.
>    Retiring hardcoded `Tenant(i64)` and realizing `IsolationGrade` on `ScopeKey<T>` (starting with `Logical`, `Container`, and `Physical` in `kor-data` / `kor-data-relational` during `M0.3d-M0.4`) eliminates both the phantom `__kor_tenant = 0` column on unscoped apps and the redundant `__kor_scope_*` columns on physically isolated stores.
> 2. **Permitted conflict details in `M0.4` (Case 19):**
>    Today `Tracked<T>::save(&mut self)` returns `Result<(), kor_data::Error>` where `Error::Conflict` carries no diff or current observation, whereas detached `T::save(self)` returns `Result<Tracked<T>, Refused<T>>`.
>    *Recommendation:* Keep `&mut self` on `Tracked<T>::save` (preserving edits in place without boxing `Tracked<T>`), and enrich `Error::Conflict` (or a dedicated `Conflict` payload checked against an optional caller `Permit` in scope) so unauthorized callers receive `Conflict::Unavailable` with zero existence or revision leakage while authorized callers can inspect permitted competing state.
>
> ---
>
> ## 5. Verification log for this review
>
> Executed on Windows x86-64 with `rustc 1.100.1 (20ddd0171 2026-11-25)`, pinned `linqr 0.4.1`, SQLite (via `rusqlite 0.44.0` / `libsqlite3-sys 0.41.0`), and disposable Docker `postgres:17-alpine`, using an isolated `CARGO_TARGET_DIR` (`target/review-m03c`, `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_TEST_DEBUG=0`) removed upon completion:
>
> - `python -B scripts/check_docs.py`: **Passed** (`2,539` local links across `117` pages, `0` issues).
> - `cargo test --frozen --workspace --no-default-features`: **Passed**.
> - `cargo test --frozen --manifest-path poc/0/Cargo.toml -p p1-partitions --no-default-features --features sqlite`: **Passed** (all branch, route, together, unique, archive, capacity, and assembly suites).
> - `python -B scripts/check_postgres.py cargo test --frozen --manifest-path poc/0/Cargo.toml -p p1-partitions -p p6-live --all-features --test archive --test archive_capacity --test assembly`: **Passed** on live PostgreSQL 17 and SQLite, including live polling watches across archive and restore.
> - Disposable counterexample suite (`CE-1` through `CE-5`) and `Tracked<T>` archive-verb removal trial: **All 5 probes and 6 subtraction test runs passed**, confirming `CE-1` through `CE-5` and compile-time `E0599` isolation of `Archive` verbs.
> - *Unrun due to session quota wrap-up:* Full `python -B scripts/check_prototype.py --mutate --postgres --mongodb` sweep against `d235c6a` (`mongo:9.0` and `postgres:17-alpine` are cached locally; run that single command first when resuming `M0.3d`).

</details>
