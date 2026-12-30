# KoR · Revision 5 record

This historical record preserves the decisions and two examples examined in the first application review and fifth-law review. Use the [Revision 8 ledger](../../architecture/decisions.md#6-revision-8-decision-ledger) for current work. The [Revision 6 findings](kor-revision-6-findings.md) explain the first round of changes.

## Assignment in the former README

This excerpt placed shift eligibility inside the command. A direct save could miss it.

```rust
#[command]
pub fn assign(ticket: &mut Ticket, agent: &Agent) -> Result<()> {
    ensure!(agent.on_shift, "agent is off shift");
    ticket.assignee = Some(agent.id);
    ticket.stage = Stage::Assigned;
    Ok(())
}
```

## Private input and public draft in the former example

The original view projected a summary of a draft generated from unrestricted ticket input. The review challenged what happened when the model repeated the private description.

```rust
#[entity]
pub struct Ticket {
    pub id: Id<Self>,
    pub subject: String,
    #[pii]
    pub description: String,
    pub priority: u8,
    pub stage: Stage,
    pub assignee: Option<Id<Agent>>,
    pub draft: Option<DraftReply>,
}

#[view(Ticket)]
pub struct AttentionItem {
    pub id: Id<Ticket>,
    pub subject: String,
    pub priority: u8,
    #[select(draft.summary)]
    pub draft_summary: Option<String>,
}

    #[on_enter(Self::needs_attention)]
    async fn prepare_reply(&mut self) -> Result<()> {
        if self.draft.is_none() {
            self.draft = Some(DraftReply::infer(self).await?);
        }
        Ok(())
    }
```

## 6. Revision 5 decision ledger

The table below reproduces the prior choices verbatim.

| ID | Decision | Settled choice | Rejected alternative & rationale |
|---|---|---|---|
| `KOR-ADR-001` | Application idiom | Business-process-idiomatic Rust (`#[entity]`, `#[must]`, `#[command]`, `#[on_enter]`) | Conventional explicit `&Cx` / repository / handler scaffolding; causes super-linear agent context cost and cross-surface rule drift. |
| `KOR-ADR-002` | Observation vs. Entity | Keep `#[derive(Queryable)]` / `#[value]` distinct from persisted `#[entity]` | Making every `Queryable` an `Entity`; distorts read-only telemetry (S²) and derived daemon tables (Koi). |
| `KOR-ADR-003` | Domain type attributes | Four-category taxonomy (`#[entity]`, `#[value]`, `#[view]`, `#[prompt]`, `#[event]`, `#[command]`) with PII-redacting `Debug` | Raw `#[derive(Clone, Copy, Debug, PartialEq, Eq, Queryable, Serialize)]` lists; pure mechanical noise and leaks `#[pii]` in logs. |
| `KOR-ADR-004` | Persistence provenance | `Tracked<T>` wrapper (`DerefMut<Target = T>`) carrying `PersistenceStamp`; plain `T` has zero hidden fields | Injecting private `__stamp` field into `T` (breaks struct literals `E0063`/`E0451`) or scope-only revision map (breaks `first.clone()`). |
| `KOR-ADR-005` | Query execution grammar | `kor::Rule<T>` and `kor::Question<T, K>` newtypes implementing `IntoFuture` | `impl IntoFuture for linqr::Question` (violates orphan rules or pollutes `core/linqr`) or `.watch()`-only extension trait (inconsistent with `.count()`). |
| `KOR-ADR-006` | Async scope propagation | Managed `ExecutionScope` + eager scope capture in `WatchStream` + Clippy-enforced `kor::spawn` | Raw `tokio::task_local!` with `tokio::spawn` (silently drops tenant/host context across spawned tasks and returned SSE streams). |
| `KOR-ADR-007` | Entity identifier typing | Nominal concrete generated `AgentId` (`#[linqr(transparent)]`) + `type Id<T> = <T as HasKey>::Key` | Generic `Id<T>` or raw `Id<Self>` passed to `Queryable` (hits `E0401`/`E0275` and `transparent.rs` generic restrictions). |
| `KOR-ADR-008` | Inverse relationship resolution | Child-crate extension trait (`TicketInverses`) implemented on `ProxyOf<Parent>`, disambiguated by `#[inverse(...)]` | Shared macro global state or `unsafe` linker sections (`inventory`/`linkme`); violates `#![forbid(unsafe_code)]` and macro isolation. |
| `KOR-ADR-009` | Cross-entity invariants | Synchronous `&self -> bool` lowered to `LinqR` relational plans + `LogicalPlan::needed_fields` reverse index | Opaque `#[must] async fn(&self) -> Result<bool>`; hides reverse dependencies on child writes and permits MVCC write skew. |
| `KOR-ADR-010` | Concurrency & invariant scope | True parent conflict serialization (`BEGIN IMMEDIATE` / parent lock or guard-rev write / SSI) evaluated in business scope | Read-only parent revision check (fails when parent row is unmodified) or evaluating under caller's read `Permit` (hides rows). |
| `KOR-ADR-011` | Command model | First-class `#[command]` (`direct`, `.await?`, `.preview().await?`, `.submit().await?`), `&T` read stability, serializable default | `TransactionGuarantee::Coordinated` partial-commit default or SQL isolation knobs on application commands. |
| `KOR-ADR-012` | Command determinism | Managed deterministic execution (frame-pinned clock/IDs, buffered events, lints, test double-evaluation checks) | Claiming non-`async` Rust guarantees purity, or forcing callers to pass `now` and `rng` arguments into domain logic. |
| `KOR-ADR-013` | Cross-store atomicity | Refuse cross-store entity pairs inside `Indivisible` `#[command]` at `app.build()`; use workflows/outbox across stores | Hidden cross-database 2PC/XA coordinators; masks partial locks and partition failure modes. |
| `KOR-ADR-014` | Transition reconciliation | Net committed `(original_db_pre_image, final_state)` reconciliation: whole-row `Delta::matching` to Outbox pre-commit; `selection.change` to `KeyedView` post-commit | Per-save immediate outbox enqueueing; fires false jobs on intra-transaction `3 -> 10 -> 3` edits that cancel before commit. |
| `KOR-ADR-015` | `#[on_enter]` persistence & deploy | Dispatcher-owned 3-phase persistence (no `self.save()` inside reaction; no DB lock held across inference) + `OnDeploy::NewTransitionsOnly` default | User-called `self.save()` on `&mut T` or automatic historical backfill on deploy (causes 10,000-job LLM storms). |
| `KOR-ADR-016` | View projections | `#[view(Entity)]` compile-time name-matched projection over `Entity::Proxy` + `*OptProxy` (`#[select(...)]` for computed paths) | Positional tuple/constructor projections `\|t\| View(t.a, t.b)`; duplicates field lists and risks silent same-type field swaps. |
| `KOR-ADR-017` | Query fallback & adapter swaps | Cargo facade feature switchboard + `app.build()` capability verification; preserve `LinqR`'s strict refusal of unsupported ops | `.NET Koan`'s `ClrFilter` silent client-side residual pull-and-filter and warn-once degradation; hides $O(N)$ scans and drifts from `LinqR`. |
| `KOR-ADR-018` | Repository & SQLite foundation | Dedicated `KoR` repo over `LinqR` crates; extend managed `linqr-sqlite` with `driver.immediate` from Milestone 0 | Starting on `SqlxSqlite` (`SqliteHeadless`, which refuses 18/48 capability suites and suffers multi-connection upgrade `SQLITE_BUSY`). |
