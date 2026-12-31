# Independent review: Koan's EntityController and serving business capabilities in KoR

[Review brief](kor-serving-business-capabilities-review-prompt.md) · [Proposal under review](../serving.md) · [Study index](README.md) · [Revision 8 decisions](../../architecture/decisions.md#6-revision-8-decision-ledger) · [Founding laws](../../../VISION.md#seven-founding-laws)

## Verdict and strongest counterargument

**Endorse the core shift from serving tables (`EntityController<T>`) to serving business questions (`publish("triage", rule)`), and cut three pieces of proposed surface syntax before Milestone 1.** Specifically:

1. **Keep** `manage::<Todo>()` and `read::<Product>()` as zero-ceremony shorthands over the exact same `Publication` descriptor as `publish("triage", Ticket::rule(|t| t.needs_attention()))`, backed directly by [`LinqR`'s `Permit` and `Restricted`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/exec.rs#L10-L35) so one declaration drives REST, OpenAPI 3.1, `/_kor/client.mjs`, caller-filtered MCP discovery, and `KeyedView` live updates without HTTP loopback.
2. **Cut** the uninhabited intermediate `.web()` step in `.web().restful()` (use direct peer contract verbs `.rest()` and `.mcp()`), **replace** bare `.live()` with explicit `.follow(AllOrError { max_rows: 500 })` so completeness budgets never hide behind defaults, **invert** `app.for_role(Role::Supervisor).publish(...)` to capability-first `app.publish(...).allow(Role::Supervisor)` so multiple roles can share one resource with distinct read and action grants, and **bind** commands via `assign::op` (or a generated trait item on `pub mod assign`) because an ordinary Rust `fn` value cannot carry parameter schemas, docstrings, or managed `assign::call` hooks in stable Rust 1.89.
3. **Require** whole-entity `manage::<T>()` types to implement `PublicResource` (automatically absent whenever `T` holds `Pii<U>`), turning the moment a harmless `Todo` gains `note: Pii<String>` into an immediate compile error instead of a silent data leak, and require `If-Match` / observed revisions on `manage::<T>()` updates by default (closing `.NET Koan`'s silent `before.Version` copy on omitted `If-Match`).

**Strongest counterargument to this design:** Elevating filtered business questions (`"triage"`, `"overdue-renewals"`, `"my-assigned-tickets"`) into primary REST and MCP resources creates **multi-address identity and post-action disappearance**. The same `Ticket #42` can appear under `/triage/42` for a supervisor and `/assigned/42` for an agent with different views and permitted actions, and assigning `#42` through `POST /triage/42/assign` causes `#42` to vanish from `/triage` immediately. Client authors accustomed to one canonical `/api/tickets/42` CRUD URL must treat `"triage"` as a work queue whose mutations return **action receipts** rather than canonical entity representations. That mental shift pays off whenever authority and workflow follow business state, and is unnecessary when a team genuinely wants whole-record table management (`manage::<Todo>()`).

## First pass: independent analysis of Koan and a first-principles KoR design

*Recorded before opening [`serving.md`](../serving.md). Sibling baselines inspected directly from source: [.NET Koan 2.0](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/README.md) at `c7dd101a8e2854310fce9dab443704ae81515d3c` (local docs modified in working tree; all `src/`, `samples/`, and `tests/` files clean) and [LinqR 0.4.0](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/README.md) at `50987378027fc9f9a2c9c3369c6a391656bdfc83` (clean working tree, zero drift).*

### 1.1 What `FirstUse` gives an author for forty lines of C#

In [`FirstUse`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/FirstUse/Program.cs#L9-L14), the application author writes four tiny files:

1. [`Program.cs`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/FirstUse/Program.cs#L4-L14): `[assembly: KoanApp(...)]`, `builder.Services.AddKoan()`, and `await app.RunAsync()`.
2. [`Approval.cs`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/FirstUse/Domain/Approval.cs#L10-L23): `Approval : Entity` carrying `[DataAdapter("sqlite")]`, `[Mcp("A business request awaiting a decision", Name = "approval")]`, `[Access(read: Access.Anyone, write: Access.Anyone, remove: "origin:local")]`, `[StreamChanges]`, validation attributes (`[Required, MaxLength(200), Trim]`) on `Subject`, `ApprovalState`, and `[Version] public long Version`.
3. [`ApprovalsController.cs`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/FirstUse/Web/ApprovalsController.cs#L6-L8): a single empty declaration, `[Route("api/approvals")] public class ApprovalsController : EntityController<Approval>;`.
4. [`appsettings.json`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/FirstUse/appsettings.json#L1-L8) and [`koan.lock.json`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/FirstUse/koan.lock.json#L58-L78): four direct package references (`Connector.Sqlite`, `Mcp`, `Web.Sse`, `Sylin.Koan.App`) expanding to 14 active modules, with streamable HTTP MCP enabled in configuration.

From those decisions, [`FirstUseGoldenPathSpec`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Samples/Koan.Samples.FirstUse.Tests/FirstUseGoldenPathSpec.cs#L18-L114) verifies that the author never had to write repository plumbing, SQLite DDL, JSON serialization, `ETag` formatting, `If-Match` parsing, RFC 9457 Problem responses, `/mcp` JSON-RPC framing, per-caller tool filtering, SSE stream wiring, or `/.well-known/Koan/facts` health reporting `[test expectation in Koan]`.

| Capability observed in `FirstUse` | What triggers it | Actual owner in `.NET Koan` |
| --- | --- | --- |
| SQLite table lifecycle and persistence | `Connector.Sqlite` package + `[DataAdapter("sqlite")]` | `Koan.Data.Core` + SQLite connector (`koan.data.adapter.selected` fact) `[source-inspected]` |
| REST collection, item, write, bulk, and patch routes | Empty `ApprovalsController : EntityController<Approval>` | [`EntityController<T>`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Controllers/EntityController.cs#L314) -> [`EntityEndpointService<T>`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Endpoints/EntityEndpointService.cs#L458) `[source-inspected]` |
| `ETag: "1"` emission and `412` on stale `If-Match` | `[Version] long Version` + caller sending `If-Match` on `PUT` | [`ApplyETag`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Controllers/EntityController.cs#L301-L312) and [`TryReadIfMatch`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Controllers/EntityController.cs#L784-L821) -> [`EntityEndpointService.Upsert`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Endpoints/EntityEndpointService.cs#L997-L1008) `[source-inspected]` |
| Principal and origin gate (`remove: "origin:local"`) | `[Access(...)]` on `Approval` + caller HTTP connection | [`EntityGate`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Authorization/EntityGate.cs#L20-L58) issuing `Admitted<T>` `[source-inspected]` |
| MCP `approval_collection` / `approval_upsert`, hiding `approval_delete` | `Koan.Mcp` package + `appsettings.json` + `[Mcp(...)]` + `[Access]` | [`McpEntityRegistry`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Mcp/McpEntityRegistry.cs#L235-L272) + [`DescriptorMapper`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Mcp/DescriptorMapper.cs#L62-L128) + caller-filtered `tools/list` `[source-inspected, test expectation]` |
| Live SSE feed and synthesized `/_koan/client.mjs` | `Koan.Web.Sse` + `[StreamChanges]` + `Koan.Web` | `StreamChangesEndpointContributor` and [`KoanClientSurfaceBuilder`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Client/KoanClientSurfaceBuilder.cs#L51-L91) `[source-inspected]` |

### 1.2 Tracing the three execution journeys in `.NET Koan`

1. **Filtered, ordered collection and lookup by ID.** [`EntityController.GetCollection`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Controllers/EntityController.cs#L314-L419) parses `page`, `pageSize`, `filter`, `set` (partition), `with` (relationship expansion), `shape`, `?access=true`, and DataProtection-sealed keyset tokens, then delegates to [`EntityEndpointService.GetCollection`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Endpoints/EntityEndpointService.cs#L458-L600). That service calls [`EntityGate.Issue`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Authorization/EntityGate.cs#L42-L58) once per request and action, checks field-level filter/sort permissions (`AdmitFields`), composes the caller's JSON filter with the mandatory `frozenReadFilter` so user filters cannot escape owner or tenant bounds ([`EntityConstrainE2ESpec`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Web/Koan.Web.Extensions.Tests/EntityConstrainE2ESpec.cs#L62-L70)), seals an `EndpointReadProof` against mid-hook tampering, and calls [`ReadExecutor.Prepare`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/Reads/ReadExecutor.cs#L73-L110). `ReadExecutor` invokes [`ReadPlan.Compile`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/Reads/ReadPlan.cs#L170-L280), which refuses the read outright if a `PinnedScope` isolation predicate cannot be pushed down to the store (`lines 195-202`). Single-item lookup (`GetById`, [`EntityEndpointService.cs` lines 830-911](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Endpoints/EntityEndpointService.cs#L830-L911)) runs the same `frozenReadFilter` and returns uniform `Absent` (`404 NotFound`) when a row belongs to another owner, then attaches `Koan-Access` row permissions and `ETag`.
2. **Create, edit, stale edit, and row constraints.** [`EntityController.Upsert`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Controllers/EntityController.cs#L859-L875) (`POST`) and [`Put`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Controllers/EntityController.cs#L877-L930) (`PUT {id}`) converge on [`EntityEndpointService.Upsert`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Endpoints/EntityEndpointService.cs#L913-L1035). Before writing, `Upsert` loads `before = Data.Get(id)` (`line 962`), enforces `WithinReadFloor` (`lines 967-969`, returning `404` rather than `403` on another user's row so row existence stays hidden), blocks revival of soft-deleted tombstones unless the caller also holds `Remove` (`lines 972-978`), stamps server-owned fields on create while freezing ownership on update (`lines 981-995`, verified in [`EntityConstrainE2ESpec`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Web/Koan.Web.Extensions.Tests/EntityConstrainE2ESpec.cs#L28-L88)), checks `ExpectedVersion` when supplied (`lines 997-1008`), supports `DryRun` (`lines 1016-1022`), and persists via `Insert` or `Upsert`.
3. **Where REST and MCP share execution, where they share only metadata, and how narrowing propagates.** `.NET Koan` actually runs **two different MCP execution pipelines** `[source-inspected]`:
   - **Built-in `[Mcp]` entity tools** (`approval_collection`, `approval_upsert`) are synthesized by [`DescriptorMapper`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Mcp/DescriptorMapper.cs#L62-L128) after inspecting [`ControllerSurface`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Mcp/Execution/ControllerSurface.cs#L40-L100) and executed by [`EndpointToolExecutor`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Mcp/Execution/EndpointToolExecutor.cs#L112-L169), which adds schema-derived `didYouMean` payload hints (`lines 134-149`) and calls `IEntityEndpointService<T>` directly in-process, **bypassing ASP.NET HTTP middleware**.
   - **Narrowed `[Declared]` controller tools and route verbs** ([`Notices.cs`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Mcp/Koan.Mcp.Verbs.Tests/Notices.cs#L35-L63), [`DeclaredOperationsSpec`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Mcp/Koan.Mcp.Verbs.Tests/DeclaredOperationsSpec.cs#L16-L165)) suppress generic `notice_*` CRUD tools in [`McpEntityRegistry`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Mcp/McpEntityRegistry.cs#L240-L247) and execute through [`RouteToolInvoker`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Mcp/CustomTools/RouteToolInvoker.cs#L107-L128), which builds an `InProcessRequest` (stripping transport-spoofing headers) and runs the **full ASP.NET HTTP pipeline** (`pipeline.Send`).
   - **Following `[Storage(ReadOnly = true)]` across all three surfaces:** Marking an entity read-only in storage propagates through `EntityStoragePolicies.For(entity).ReadOnly` into [`EntityWriteSurface.IsRefused`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Endpoints/EntityWriteSurface.cs#L42-L45) (returning HTTP `405` and hiding inherited writes from OpenAPI), [`KoanClientSurfaceBuilder`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Client/KoanClientSurfaceBuilder.cs#L62-L72) (re-fingerprinting `/_koan/client.mjs` and omitting `.upsert()`, `.patch()`, and `.delete()`), and [`McpStoragePolicy.Hides`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Mcp/Execution/McpStoragePolicy.cs#L14-L19) (hiding write tools from `tools/list`, `koan://entities`, and `koan://self` over both HTTP and `stdio`, as verified in [`ReadOnlyMcpToolsSpec`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Mcp/Koan.Mcp.Verbs.Tests/ReadOnlyMcpToolsSpec.cs#L26-L130)). However, [`EntityWriteSurface.ResolveWrittenEntity`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Endpoints/EntityWriteSurface.cs#L47-L82) only recognizes *inherited* write actions and state-machine transitions; a custom controller method that mutates a read-only entity remains visible in discovery and fails only when its write hits the data chokepoint (`EndpointToolExecutor.cs:114-115`).

### 1.3 Three traps a `.NET Koan` developer can walk into

1. **Optional optimistic concurrency disguised as mandatory (`EntityEndpointService.cs:1004-1007`).** Putting `[Version]` on `Approval` does **not** require callers to present a version! `POST /api/approvals` ([`EntityController.cs:859-875`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Controllers/EntityController.cs#L859-L875)) passes `expectedVersion: null` and ignores `If-Match`. Worse, on `PUT /api/approvals/{id}` without `If-Match` (or MCP `approval_upsert` with `version: 0`), [`EntityEndpointService.cs` lines 1004-1007](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Endpoints/EntityEndpointService.cs#L1004-L1007) silently copy `before.Version` onto `request.Model` (`vt.Set(request.Model, vt.Get(before))`) and overwrite concurrent edits. On top of that, `ApplyETag` ([`EntityController.cs:301-312`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Controllers/EntityController.cs#L301-L312)) stamps raw entity versions onto responses even when hidden fields caused the increment.
2. **Whole-table over-exposure by default, followed by a 45-line cliff to narrow it.** `EntityController<T>` inherits `EntityBulkController<T>`, automatically mounting `DELETE /all`, `DELETE ?q=...`, `DELETE /bulk`, `POST /bulk`, `PATCH /{id}`, and `POST /query` ([`ControllerSurface.cs:136-170`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Mcp/Execution/ControllerSurface.cs#L136-L170)). The moment an author wants a business-scoped slice instead of raw table CRUD, the 1-line `ApprovalsController` turns into [`NoticesController`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Mcp/Koan.Mcp.Verbs.Tests/Notices.cs#L35-L78): `[Declared]`, four `override` methods, `[Writes(nameof(...))]` string lists, auxiliary `Listing` and `Posting` records, and imperative `IRequestOptionsHook` / `IModelHook` plumbing. Meanwhile, `[DataAdapter]`, `[Mcp]`, `[Access]`, and `[StreamChanges]` live directly on the domain class `Approval`.
3. **Silent full-table scans behind paginated endpoints (`ReadPlan.cs:166-277`).** Whenever a request filters or sorts on a `[Classified]` (`TransformedMembers`) field, carries a non-pushdown `MovableScope` or `admit` predicate, or seeks across an order whose null placement the store leaves undeclared, [`ReadPlan.Compile`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/Reads/ReadPlan.cs#L166-L277) sets `StoreTake = null` (`ReadsWhole = true`). Every `?page=1&size=20` call then pulls the entire candidate population from the database into CLR memory so [`ReadExecutor.Finish`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/Reads/ReadExecutor.cs#L160-L170) can decrypt, filter, sort, and slice in C#.

### 1.4 Independent KoR serving proposal (formed before Pass 2)

**Best lesson to keep from Koan:** One publication decision should drive execution, caller-filtered discovery (`tools/list`, OpenAPI, runtime facts), live streaming, and typed client synthesis together so they cannot drift.

**Biggest choice to reconsider:** Stop making **unrestricted table CRUD (`EntityController<T>`)** the default unit of serving, and stop placing transport, storage, and RBAC attributes on domain structs. In KoR, the unit of publication should be a **governed business capability** declared in the domain module's composition function, while **delivery protocols** (HTTP/REST, SSE, MCP over `stdio` or HTTP) are attached at the `App` host boundary.

Here is the least Rust an author should write for the two baseline experiences `[proposed KoR design]`:

```rust
// 1. Shared task list: pure domain + explicit collaborative operations (no silent DELETE /all).
use kor::prelude::*;

#[entity]
pub struct Todo {
    pub title: String,
    pub done: bool,
}

pub fn tasks(app: &mut DomainModule) {
    app.publish("todos", Todo::all())
        .allow(Role::Member)
        .create()
        .edit()
        .follow(AllOrError { max_rows: 500 });
}
```

```rust
// 2. Supervisor triage queue: restricted population, explicit view, and one domain command.
#[view(Ticket)]
pub struct AttentionItem {
    pub id: Id<Ticket>,
    pub subject: String,
    pub priority: u8,
}

#[command]
pub fn assign(ticket: &mut Ticket, agent: &Agent) -> Result<()> {
    ticket.assignee = Some(agent.id);
    ticket.stage = Stage::Assigned;
    Ok(())
}

pub fn support(app: &mut DomainModule) {
    app.entities::<(Agent, Ticket)>();

    app.publish("triage", Ticket::rule(|t| t.needs_attention()))
        .describe("Tickets awaiting supervisor triage")
        .allow(Role::Supervisor)
        .view::<AttentionItem>()
        .act(assign)
        .follow(AllOrError { max_rows: 500 });
}
```

**Three boundary behaviors when pieces are absent:**

- **No publication (`app.entities::<(Agent, Ticket)>()` only, or no delivery pillar installed):** Domain rules, `Tracked<T>::save()`, and `assign::call` work in Rust and tests with full invariant enforcement. Neither HTTP routes nor MCP tools exist.
- **Published capability with no matching grant for the caller (or zero `.allow(...)` clauses):** Fail-closed. `tools/list` and client discovery omit `"triage"` and `assign` for that caller; direct HTTP or MCP calls return `AccessDenied` (or uniform `Unavailable` when probing a specific ID outside the caller's read scope).
- **No capable provider (`assign` requires single-store read stability and parent serialization, or storage is read-only `Parquet`):** `app.build()` refuses to start before binding any port, naming `"triage"`, operation `assign`, the missing guarantee (`WritableStore` / `ReadStability`), and the remedy. Unlike Koan's `EntityWriteSurface`, because `assign` has `&mut Ticket` in its Rust signature, KoR knows at compile and composition time that `assign` mutates `Ticket`!

**Our strongest independent strategic opportunity: zero-query, state-gated action affordances across MCP and hypermedia UIs.** Because KoR knows both the published population (`Ticket::needs_attention`), the permitted view (`AttentionItem`), and each attached command's `LinqR` eligibility rule (`t.stage == Stage::Triage`), every delivered item or tool inspection can carry **caller- and state-valid next actions** (`can: ["assign"]` with built-in `preview`, and never `edit` or `delete`) evaluated in O(1) over the already-loaded queryable row without extra SQL queries, without exposing `Pii<T>` or `ETag` revision side-channels, and without dumping 40 disconnected CRUD tools into an agent's context window.

**Main objection to our Pass 1 design (the post-action vanishing-row paradox):** In `app.publish("triage", Ticket::rule(|t| t.needs_attention()))`, assigning Ticket `#42` changes `stage` from `Triage` to `Assigned`, causing `#42` to **exit the `"triage"` population immediately**. If `assign` were modeled as a REST `PUT /triage/42` returning the resource from `"triage"`, the post-commit read through `needs_attention` would fail with `404` on the caller's own successful action! Any sound design must separate **collection membership** (`GET /triage` and `Exited(#42)` on the live stream) from **action receipts** (`POST /triage/42/assign` returning a typed command outcome or transition confirmation, while subsequent `GET /triage/42` honestly reports that `#42` is no longer in triage).

## Second pass: comparing and challenging [`serving.md`](../serving.md)

### 2.1 Where we converged independently and where we disagree

Reading [`serving.md`](../serving.md) after locking Pass 1 reveals four strong independent convergences:

1. **Publishing a named business question (`publish("triage", Ticket::rule(|t| t.needs_attention()))`)** with a `#[view]` and a specific command instead of narrowing a full-table CRUD controller.
2. **The Ticket 42 vanishing-row insight:** both analyses identified that `Ticket::needs_attention` governs **pre-action target membership**, that committing `assign` legitimately removes `#42` from `"triage"`, that the caller receives an action receipt rather than continuing read access to `#42`, and that revocation during refresh must discard buffered rows without synthesizing `Exited` deltas.
3. **Peer Web and MCP execution without HTTP loopback:** unlike `.NET Koan`'s `RouteToolInvoker` synthetic `InProcessRequest` pipeline, both Web and MCP should invoke the same governed KoR capability boundary directly.
4. **Fail-closed authority, explicit mass-delete opt-in, and refusing non-pushdown scans** (noting `.NET Koan`'s [`AuthorizeOptions.cs:10`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Authorization/AuthorizeOptions.cs#L10) defer-allows fallback and `ReadPlan.ReadsWhole` scans).

We disagree with the proposal on five concrete design points:

| Topic | Proposal in `serving.md` | Our challenge |
| --- | --- | --- |
| Surface chaining | `.web().restful()` (leaving unfinished `.web()` open) | **Cut `.web()`.** An unfinished `.web()` builder state has no valid runtime meaning. Use concrete peer contract verbs `.rest()` and `.mcp()` (and `.pages()` if an HTML pillar arrives later). |
| Live updates | `.live()` | **Require `.follow(AllOrError { max_rows: 500 })`.** Hiding the completeness budget inside `.live()` conceals the difference between a bounded complete queue (`AllOrError`) and a ranked window (`Top(20)`). |
| Grant ordering | `app.for_role(Role::Supervisor).publish("triage", ...)` | **Put the capability first (`app.publish("triage", ...).allow(...)`).** Nesting `publish` inside `for_role` prevents granting `Role::Auditor` read-only access and `Role::Supervisor` `assign` access on the same `/triage` resource without duplicating the publication. |
| Command binding | `.action(assign)` passing the plain `fn` item | **Use `.action(assign::op)` (from `pub mod assign`).** In stable Rust 1.89, a plain `fn(&mut Ticket, &Agent) -> Result<()>` value cannot implement a custom descriptor trait carrying `"assign"`, parameter names, docstrings, `preview`, and `assign::call` (`unboxed_closures` is nightly-only). |
| Growing `Todo` safety | Open question on what happens when `Todo` gains a private note and server-assigned owner | **Enforce `T: PublicResource` on `manage::<T>()` and `read::<T>()`.** Adding `Pii<String>` to `Todo` automatically removes `PublicResource`, forcing an explicit `#[view]` at compile time; scope-owned fields (`owner`) live in the scope contributor and are stamped/frozen automatically. |

### 2.2 Testing the words across four deployment topologies

| Expression | What it communicates | Failure mode across HTML, MCP-only `stdio`, and combined REST + MCP-over-HTTP |
| --- | --- | --- |
| `.http()` | Names a wire transport rather than an application contract. | Confuses REST with Streamable HTTP MCP (`POST /mcp` is also HTTP!) and HTML pages, and reads falsely in a multi-transport domain module. |
| `.http().restful()` | Mixes transport with architectural style. | `.http()` is redundant once `.restful()` is stated, and unfinished `.http()` still dangles. |
| `.web().restful()` | Separates Web from MCP, at the cost of an empty intermediate `.web()` step. | Unfinished `app.manage::<Todo>().web();` either compiles into a silent no-op or panics at `app.build()`. Neither earns a two-method chain. |
| **`.rest()` / `.mcp()` / `.pages()`** *(endorsed)* | Each method names one self-contained delivery contract. | Works cleanly in all four hosts: an HTML app uses `.pages()`, an MCP-only `stdio` binary honors `.mcp()`, a JSON API uses `.rest()`, and an Axum server hosting both REST and `/mcp` over HTTP serves `.rest().mcp()` from one capability binding. |

**Who owns which decision:**

- **Domain author (`pub fn support(app: &mut DomainModule)`):** Owns business meaning, population rule, `#[view]` output contract, allowed roles/grants, attached commands (`assign::op`), completeness budget (`AllOrError { max_rows: 500 }`), and which delivery contracts (`.rest()`, `.mcp()`) are approved for this capability. Because these builders record pure descriptors in `kor-core`, the domain crate stays free of `axum` or transport dependencies.
- **Host (`main.rs`):** Owns physical ports, TLS, authentication verification, `Posture`, store adapters, and which delivery servers (`kor-web` listener, `kor-mcp` `stdio` or `/mcp` endpoint) run in this process. If a domain capability declares `.rest().mcp()` and the binary runs as a local `stdio` MCP helper without `kor-web`, the host explicitly selects MCP-only hosting; if `kor-web` is mounted without a store capable of honoring `assign::op`, `app.build()` refuses before binding the socket.
- **Consumer (browser, partner client, or runtime AI agent):** Chooses filters, sort orders, page sizes within server `WireLimits`, `preview` vs `apply`, and whether to open the SSE/watch stream, strictly inside the intersections of the capability's `Permit` and the caller's live `CallerAuthority`.

**Solving the "growing `Todo`" test:** Suppose Day 1 ships `app.manage::<Todo>().allow(Role::Member).rest();`. Six months later, `Todo` acquires `pub personal_note: Pii<String>` and team-member ownership:

1. Because `Pii<String>` omits `ColumnType` and `Serialize`, `Todo` no longer implements `PublicResource`. `app.manage::<Todo>()` **fails compilation** with a targeted diagnostic instructing the author to either select a public `#[view(Todo)]` or keep `manage` off protected entities. Zero chance exists of accidentally serializing `personal_note` to REST, OpenAPI, `/_kor/client.mjs`, or MCP.
2. When member ownership is added as a `ScopeDimension` contributor (or `#[owned_by_caller]` scope field), `kor-data` stamps the authenticated principal on create, freezes ownership on edit, narrows `GET /todos` to the caller's scope, and returns uniform `404 Unavailable` on cross-owner `PUT /todos/{id}` or `DELETE /todos/{id}` (matching Koan's `EntityConstrainE2ESpec` without manual hooks).

### 2.3 Testing the business promise on Ticket 42 (and where collections fail)

Trace Ticket `#42` (`"Webhook retry delay"`, `Stage::Triage`, `priority = 9` after priority bump; `Sam` on shift with `capacity = 1` and `0` assigned tickets):

| Step | Supervisor (REST / SSE / MCP, `Role::Supervisor`) | Background worker or customer | What may be learned (and what stays hidden) |
| --- | --- | --- | --- |
| **1. Discovery** | `GET /triage` and MCP `triage_list` return `AttentionItem { id: #42, subject: "Webhook retry delay", priority: 9 }`. `tools/list` and `/_kor/client.mjs` advertise `triage_assign(id, agent, preview?)`, omitting generic ticket edit/delete. | Idle. | Supervisor learns `#42` is in triage at priority 9 and `assign` is offered. Input `agent` is typed `"x-kor-reference": "Agent"`; it does **not** enumerate off-shift or full agents unless the supervisor holds a separate `Permit<Agent>`. |
| **2. Preview** | Calls `POST /triage/42/assign?preview=true` (or MCP `preview: true`) with `agent: sam`. Transaction runs on disposable clone and rolls back. | Idle. | Learns `would_apply: true, exits_collection: "triage"`. Zero locks held after reply, zero revision advance, zero capacity reserved. |
| **3. Race for Sam's last slot** | Submits `POST /triage/42/assign` (`agent: sam`) slightly after worker. Enters `BEGIN IMMEDIATE`, rechecks `Role::Supervisor`, `needs_attention(#42)`, and `Sam::within_capacity` across full business scope. | Commits `assign(#43, sam)` first, consuming Sam's single slot (even if `#43` is hidden from this supervisor). | Supervisor receives `409 Conflict` (`CapacityExceeded` for `sam`). Learns Sam has no free slot; learns **nothing** about `#43`'s ID, customer, or existence. `#42` stays in `/triage`. |
| **4. Private correction** | Watching `/triage/events` (SSE). | Customer updates `#42`'s `description: Pii<String>` (`R -> R1`). Worker's in-flight `prepare_reply` from `R` fails `StaleRevision`. | Supervisor stream emits **zero events**; `GET /triage/42` payload and view hash stay identical. No `ETag` changes. |
| **5. Successful assignment** | Submits `POST /triage/42/assign` (`agent: jo`, spare capacity). Transaction verifies `#42` currently matches `needs_attention`, applies `assign`, preserves `R1` `description`, commits `R2`. | `KeyedView` reconciles `/triage` after commit. | Caller receives `ActionReceipt { action: "assign", target: #42, status: "applied" }`. Live stream emits `Delta::Exited(#42)`. Later `GET /triage/42` or `POST /triage/42/assign` returns uniform `404 Unavailable`. |
| **6. Direct ID probe** | Client supplies `GET /triage/41` (already `Assigned`), `GET /triage/999` (nonexistent), or another tenant's UUID. | None. | Every case returns identical `404 Unavailable`. Supplying an ID directly intersects `id == target` with sealed `tenant && !deleted && needs_attention` and never widens membership. |
| **7. Mid-delivery revocation** | Admin revokes `Role::Supervisor` while a stream refresh or `assign` request is in flight. | None. | Buffered refresh rows are dropped before write to socket; stream closes with `AccessDenied` and **zero `Exited` events**. Concurrent `assign` fails `AccessDenied` before reading SQLite. |

**Where a published collection is the wrong model:** **Blind intake and population-level process commands.** Consider a public customer security-report endpoint (`submit_vulnerability`) or a shift-lead handover operation (`close_shift(from_agent, fallback_pool)`):

- A customer reporting a vulnerability must have **zero read or lookup access** to `/vulnerabilities` or `/vulnerabilities/{id}`, even for an ID they just submitted or guessed. Wrapping intake inside `publish("vulnerabilities", ...)` fights the collection metaphor.
- `close_shift` coordinates capacity across a variable set of tickets rather than targeting one browsed row ID.

Both belong to standalone command publication (`app.action(submit_vulnerability::op).allow(Access::Public).rest().mcp()`), keeping published collections strictly for browsable populations and member-targeted actions.

### 2.4 Architectural sufficiency: collapsing publication onto existing LinqR primitives

Testing what happens if we remove the publication layer altogether exposes an immediate failure: without a shared capability descriptor, the author must hand-wire an Axum route, an OpenAPI schema, a `KeyedView` SSE loop, and an MCP tool definition that each repeat `Ticket::needs_attention`, `AttentionItem`, and `Role::Supervisor`, recreating the drift KoR exists to eliminate.

Yet **inside** KoR, almost every piece of enforcement machinery already exists in `LinqR 0.4.0` `[source-inspected]`:

1. **Hidden-column membership + restricted caller queries = `LinqR`'s `Permit` + `Restricted` (`0` new query mechanics).** In [`core/linqr/src/guard/exec.rs` (lines 10-35)](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/exec.rs#L10-L35), `Restricted` seals mandatory row predicates ahead of stage 0 and checks column `Guard` permissions **only on the caller's query stages** (`// The source already owns every mandatory predicate. Check only the caller's question.`). Compiling `publish("triage", Ticket::rule(|t| t.needs_attention())).select::<AttentionItem>()` into a `Permit<Ticket>` whose sealed row rule is `needs_attention` (`t.stage == Stage::Triage && t.priority >= 8`) and whose `Guard` allows only `AttentionItem`'s columns (`id`, `subject`, `priority`) automatically evaluates hidden `stage` in SQL while refusing any caller filter, sort, cursor, or projection on `stage` or `assignee`!
2. **REST query strings, MCP filter schemas, and completeness caps = `linqr_wire::Questions`.** `permit.answers(WireLimits::default())` compiles bounded collection reads and emits the `Permit`-filtered JSON Schema for MCP discovery; `permit.answers(AllOrError { max_rows: 500 })` compiles the complete keyed selection for [`KeyedView::refresh`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-stream/src/keyed.rs#L443).
3. **Pre-action membership check = [`Rule::matches`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/query/plan_ext.rs#L477) inside `driver.immediate`.** When `POST /triage/42/assign` runs, `kor-data` loads authoritative `#42` inside `BEGIN IMMEDIATE`, checks active tenant scope and `needs_attention.matches(&before)?` (returning uniform `Unavailable` on false!), runs `assign(&mut working, &agent)?`, enforces concrete `Policy<Ticket>` and `Agent::within_capacity`, and returns `ActionReceipt`.

| Retained concept | Smallest owner | Concrete failure if removed |
| --- | --- | --- |
| `Publication<T, View>` descriptor (`publish`, `manage`, `read`) | `kor-core` | REST, MCP, SSE, and `kor explain` cannot share one population rule, view contract, and grant binding. |
| `T: PublicResource` bound on `manage::<T>()` / `read::<T>()` | `kor-core` + `#[entity]` | Adding `Pii<String>` to `Todo` later silently exposes or breaks whole-entity endpoints instead of failing compilation. |
| `assign::op` command descriptor + `ActionReceipt` | `#[command]` (`kor-macros`) | Plain `fn` pointers lose parameter names/schemas in stable Rust 1.89, and post-action reads fail `404` when `#42` exits `"triage"`. |
| `.follow(AllOrError { max_rows })` explicit budget | `kor-stream` + `linqr-wire` | Silent truncation or unbounded memory growth when a watched queue exceeds expected cardinality. |
| Mandatory `If-Match` / revision on `manage::<T>()` edit | `kor-web` / `kor-mcp` | Reproduces `.NET Koan`'s silent lost-update bug when a client omits `If-Match` (`EntityEndpointService.cs:1004-1007`). |

### 2.5 Smallest author-facing examples we endorse

```rust
// Shared task list (requires `Todo: PublicResource`; edits require observed revision / If-Match; no mass DELETE /all).
app.manage::<Todo>()
    .allow(Role::Member)
    .rest()
    .mcp()
    .follow(AllOrError { max_rows: 500 });

// Read-only product catalog.
app.read::<Product>()
    .allow(Access::Public)
    .rest();

// Supervisor triage queue (capability-first: auditors may read, supervisors may also assign).
app.publish("triage", Ticket::rule(|t| t.needs_attention()))
    .describe("Tickets awaiting supervisor triage")
    .select::<AttentionItem>()
    .allow_read([Role::Supervisor, Role::Auditor])
    .action(assign::op, Role::Supervisor)
    .rest()
    .mcp()
    .follow(AllOrError { max_rows: 500 });

// Standalone blind-intake command where a collection is the wrong model.
app.action(report_incident::op)
    .allow(Access::Authenticated)
    .rest()
    .mcp();
```

### 2.6 Ranked strategic opportunities (including new domains and late contributors)

Keep **coding-agent authoring context** (files, rules, diagnostics, and `kor diff` output read while changing the app) separate from **runtime agent operational context** (tool schemas, descriptions, and row payloads sent to an assistant using the live app).

| Rank | Opportunity | Experience unlocked & context impact | New burden & evidence that would change our mind |
| --- | --- | --- | --- |
| **1** | **One business rule as a governed capability** *(Proposal #1 + #4)* | Lowering `needs_attention` from `8` to `7` updates `/triage`, `GET /triage/{id}`, MCP `triage_list`, SSE membership, `triage_assign` target eligibility, OpenAPI, and `/_kor/client.mjs` in one 1-character diff, verified by `kor diff` with zero historical draft backfill. Shrinks **authoring context** to one method. | Multi-address identity when one entity backs several queues. Falsified if real teams duplicate rules anyway because every surface wants slightly different eligibility. |
| **2** | **Capability-scoped MCP + zero-query per-item action affordances** *(Proposal #2 + Pass 1 opportunity)* | Replaces 60+ generic CRUD tools across 10 tables with focused capability tools (`triage_list`, `triage_assign` with `preview: bool`) and O(1) `LinqR`-evaluated `can: ["assign"]` hints per item, cutting **runtime agent context** and dead-end tool calls while withholding hidden staffing reasons. | Affordance predicates touching columns outside the caller's `Permit` must be withheld or coarsened so `can` never acts as a side-channel oracle. Falsified if frontier agents perform equally well and cheaply against raw CRUD toolsets. |
| **3** | **Late compliance contributor: Four-eyes dual-control approvals (`kor-approvals`)** *(New domain: fintech payouts & clinical overrides)* | Year 1 publishes `.action(release_payout::op, Role::TreasuryOfficer)` on `Payout`. Year 2 adds `approvals.require_second_officer(release_payout::op, Payout::rule(|p| p.amount_cents >= 2_500_000))` without editing `Payout` or `release_payout`. High-value calls run `preview`, stage a durable request (`202 PendingApproval`), project a live checker queue (`checker != maker`), and re-execute `release_payout::call` atomically upon second sign-off. | HTTP/OpenAPI/MCP action schemas must represent `Applied` vs `PendingApproval` receipts, and staged inputs must freeze maker identity and arguments. Falsified if domain-specific state columns on `Payout` prove simpler in 90% of compliance audits. |
| **4** | **Late analytics & SLA contributor (`kor-analytics`)** *(Proposal #3)* | Consumes published `Ticket::needs_attention` (or `Subscription::can_auto_renew`) a year later to materialize tenant-scoped `Parquet` groupings by branch/chapter, and vanishes cleanly when uninstalled without touching domain or Web code. | Historical trend reports require `HistoryTable` / event retention that a current-state `Rule<T>` alone does not store; contributor must refuse historical claims when retention was absent. |
| **5** | **Capability-synthesized security & race certification (`certify_app!`)** *(New contributor: `kor-conformance`)* | Automatically tests every published capability for ungranted `403`/`tools/list` omission, direct-ID scope-escape (`404`), zero `Pii<T>` leakage across payloads/errors/`ETag`s, mid-stream revocation, and two-client HTTP-vs-MCP race serialization on attached commands. | Requires deterministic test fixtures (`Seed<T>`) for entities with custom invariants. Falsified if fixture setup cost exceeds handwritten integration tests. |

### 2.7 Summary of recommendations and the single decision to settle next

- **Keep:** `manage::<T>()`, `read::<T>()`, and `publish(name, rule)` unified on one `Publication` model; direct in-process MCP + Web execution without loopback; pre-action membership checks returning `ActionReceipt` on disappearance; fail-closed grants; honest refusal of non-pushdown reads and incapable stores.
- **Change:** `.web().restful()` -> `.rest()`; `.live()` -> `.follow(AllOrError { max_rows })`; `for_role(...).publish(...)` -> `publish(...).allow(...)` / `.action(cmd::op, role)`; require `T: PublicResource` + mandatory revision check on `manage::<T>()` edits.
- **Defer:** Server-rendered HTML `.pages()`, multi-step `kor-approvals` dual-control staging, and ranked top-K live stream budgets (`Top(n)`) until after Milestone 1's REST + MCP + `AllOrError` SSE proof.
- **Remove:** Unfinished intermediate `.web()` builder states, implicit mass removal (`DELETE /all`), optional `If-Match` fallback on whole-entity `PUT`, and whole-row `ETag` emission on projected `#[view]` routes.

**Single decision to settle next:** Lock the **command descriptor and receipt contract generated by `#[command]` (`cmd::op` and `ActionReceipt<Out>`)** before Milestone 0/1 macro implementation begins. Once `#[command]` emits a typed zero-sized `cmd::op` descriptor binding the target entity (`&mut Ticket`), external parameter schemas (`agent: Id<Agent>`), `preview` hook, and typed `ActionReceipt`, both Milestone 0 headless commands and Milestone 1 `.action(assign::op, Role::Supervisor)` publications compile against one permanent signature.

## Follow-up notes: one-liner ROI, custom method extensions, and `Accept` pipelines

*Captured from follow-up architectural discussion on harvesting `.NET Koan`'s highest-ROI surface extensibility without inheriting `EntityController` flaws.*

### 3.1 Why the one-liner has higher ROI in KoR than in traditional web stacks

Traditional CRUD generators (`ModelViewSet`, Rails `resources`, or auto-generated REST over passive structs) fail on Day 2 because passive structs hold zero domain guarantees. When safety lives in HTTP handlers, teams rip out the one-liner as soon as tenancy, field confidentiality, or cross-entity invariants appear.

In KoR, the supporting stack already enforces identity and optimistic concurrency (`#[entity]` + `Tracked<T>`), single-row and relational invariants (`#[must]`), field confidentiality (`Pii<T>` + `T: PublicResource`), mandatory pre-stage-0 isolation (`Scope`), and injection-safe query/schema compilation ([`linqr-wire`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/src/lib.rs) + `Permit`). Replacing 600 to 1,200 lines of handwritten `axum` + `sqlx` + `utoipa` + `rmcp` glue per entity with one transparent capability declaration eliminates three compounding taxes at once:

1. **Compile and monomorphization tax:** far less repetitive handler, DTO, and schema macro code for `rustc` to build on every incremental edit.
2. **Unsubsidized coding-agent context tax:** changing a rule touches one domain method rather than four parallel route, DTO, OpenAPI, and MCP layers.
3. **Opaque-handler blindness:** unlike an opaque `axum` closure, a `Publication` exposes its exact `LinqR` AST, `#[view]`, `Permit`, and `#[command]` signatures to `kor diff`, precision SSE/cache invalidation, `/_kor/client.mjs`, `certify_app!`, and optional `kor-koi` LAN mesh advertisement.

### 3.2 Harvesting custom resource methods without controller subclassing

In `.NET Koan`, authors expand an `EntityController<T>` in place by adding custom methods to the controller ([`ArticlesController` in `Forum.cs`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Mcp/Koan.Mcp.Verbs.Tests/Forum.cs#L356-L375)) or domain verbs on the entity ([`GatedLedger` in `DomainVerbEntityGateSpec.cs`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Mcp/Koan.Mcp.Verbs.Tests/DomainVerbEntityGateSpec.cs#L68-L85)), governed by gate intersection (`EntityGate ∩ VerbGate`, [`DomainVerbExposureSpec.cs`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Mcp/Koan.Mcp.Verbs.Tests/DomainVerbExposureSpec.cs#L58-L65)). However, C# custom controller methods still manually load by ID, return `NotFound()`, and return opaque `Task<IActionResult>` values that [`EntityWriteSurface.cs` (lines 33-45)](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Endpoints/EntityWriteSurface.cs#L33-L45) cannot classify when storage becomes read-only.

In Rust, method receivers (`&self`, `&mut self`, and `Rule<T>`) let a one-liner grow custom endpoints directly while keeping the domain transport-free:

```rust
app.manage::<Article>()
    .allow(Role::Editor)
    .read_item("words", Article::word_count)                    // &self -> GET /articles/{id}/words + read-only MCP tool
    .action(Article::retitle::op)                               // &mut self -> POST /articles/{id}/retitle + previewable MCP tool
    .filter("by-tag", Article::by_tag)                          // Rule<T> -> GET /articles/by-tag?tag=... + SQL pushdown
    .read_item_for("audit", Article::word_count, Role::Auditor) // Intersects: Editor AND Auditor
    .web_get("{id}/pdf", render_article_pdf)                    // HTTP-only Axum escape hatch over admitted row; omitted from MCP
    .rest()
    .mcp();
```

- **Compile-time read vs. write classification:** `&self` methods set MCP `readOnlyHint: true`, skip write locks, and stay online when storage is read-only; `&mut self` commands run inside `BEGIN IMMEDIATE`, gain `?preview=true`, enforce `#[must]` invariants, and automatically disappear from OpenAPI, `/_kor/client.mjs`, and `tools/list` when the backing route is read-only.
- **Structural IDOR immunity and gate intersection:** KoR hydrates the target row through the publication's sealed `Scope`, `Permit`, and collection `Rule<T>` before invoking `&self` or `&mut self`, returning uniform `404 Unavailable` on unauthorized or missing keys and intersecting any per-method grant with the publication's base gate.

### 3.3 Harvesting representation pipelines and `Accept` / `Content-Type` negotiation

`.NET Koan` pairs ordered same-shape enrichers ([`IEntityEnricher.cs`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Transformers/IEntityEnricher.cs)) with bidirectional content-negotiated terminal transformers ([`IEntityTransformer.cs`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Transformers/IEntityTransformer.cs), [`EntityOutputTransformFilter.cs`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Transformers/EntityOutputTransformFilter.cs)) and deferred emission projections ([`EmitDecision.cs`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Hooks/EmitDecision.cs)). In C#, running hooks over mutable `QueryOptions` and `List<TEntity>` after full-entity database loads required runtime reflection boxing and extensive `EndpointReadProof` tamper checks ([`EntityEndpointService.cs` lines 502-599](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Endpoints/EntityEndpointService.cs#L502-L599)).

Separating the pipeline into four typed stages in KoR preserves all of that flexibility with zero reflection, zero `EndpointReadProof` overhead, and zero `Pii<T>` exposure:

1. **Append-only inbound query narrowing:** uses [`LinqR::NarrowScope`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/scoped.rs#L85), which can append filters or default sorts while remaining structurally unable to widen or strip mandatory `Scope` and `Permit` predicates.
2. **Batch-only view enrichment (`&[View] -> Result<Vec<EnrichedView>>`):** runs over the already-projected `#[view]` across both REST and MCP (preventing N+1 per-row queries and keeping unprojected `Pii<T>` fields unreachable).
3. **SQL-pushdown `Accept` view negotiation (`.accept_view::<V>("application/vnd.acme.v1+json")`):** selects the target `#[view]` *before* query execution so SQLite/PostgreSQL only reads the columns required by the negotiated representation.
4. **Streaming output formats and batch-triaged input codecs (`.format(Csv)`, `.codec(VCard)`):** output codecs pull batches from [`LinqR`'s `Rows` cursor](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/rows.rs) in constant RAM; input codecs (`POST` with `Content-Type: text/csv`) feed directly into [`Policy::validate_batch`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/policy.rs#L417) and [`Policy::triage`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/policy.rs#L431) to report exact row indices and failed `#[must]` clauses.

```rust
app.publish("triage", Ticket::rule(|t| t.needs_attention()))
    .select::<AttentionItem>()
    .allow_read(Role::Supervisor)
    .enrich_batch(attach_sla_countdown)
    .rest()
        .accept_view::<LegacyTriageV1>("application/vnd.acme.triage.v1+json")
        .format(Csv)
        .format(MarkdownTable)
    .mcp();

app.manage::<Contact>()
    .allow(Role::Staff)
    .rest()
        .codec(Csv)
        .codec(VCard)
    .mcp();
```

### 3.4 Five emergent strategic opportunities from composing publications, custom methods, and `Accept` pipelines

1. **Zero-code dry-run bulk import triage (`Codec` + `Policy::triage` + `?preview=true`).** Every `.codec(Csv)` resource automatically supports `POST /contacts?preview=true` with `Content-Type: text/csv`: KoR parses the upload, runs `LinqR` batch policy triage and relational invariants inside a rolled-back transaction, and returns a structured preview receipt of accepted rows versus rejected CSV line numbers and failed business clauses before committing a single record.
2. **Single-URL multi-consumer convergence (SPA, HTMX hypermedia, v1 partner, spreadsheet, and lakehouse).** One governed publication can serve JSON to an SPA, `v1+json` to a legacy partner via SQL-pushdown `accept_view`, semantic HTML partials with per-row `can: ["assign"]` buttons to an HTMX frontend (`Accept: text/html`), streaming `.ics` calendar feeds (`text/calendar`), and tenant-scoped Apache Parquet streams (`Accept: application/vnd.apache.parquet` via pure-Rust `linqr-parquet`) without duplicating routes or authorization rules.
3. **Half-token compact tabular reads for AI agents (`text/markdown` and `text/csv`).** Repeated JSON keys inflate LLM input tokens by 40% to 65% on 200-row tool reads. Because format codecs sit downstream of `#[view]` and `Permit`, both REST agents (`Accept: text/markdown`) and MCP resources (`kor://triage.md`) can deliver compact tabular rows with identical row/column security.
4. **Pipeline-derived `Vary`, `Cache-Control`, and leak-free `304 Not Modified` caching.** Because every negotiated `accept_view`, `format`, `Scope`, and `enrich_batch` declares its header and authority inputs on the `Publication`, KoR can synthesize `Cache-Control: private`, exact `Vary: Accept, ...` headers, and representation-hashed `ETag`s (`hash(view_fingerprint, media_type, bytes)`) automatically, supporting conditional `If-None-Match` `304` responses across JSON and CSV without ever exposing `__kor_rev` private-edit side-channels.
5. **Cross-format and custom-verb breaking-change detection in `kor diff`.** Registering custom `&self` / `&mut self` methods, negotiated `accept_view` media types, and enrichers on the `Publication` descriptor lets `kor explain` print the complete multi-format contract and lets `kor diff main..HEAD` catch breaking schema changes across v1 partner views, MCP tools, and custom verbs before deployment.
