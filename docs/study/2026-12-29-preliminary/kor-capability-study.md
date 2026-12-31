# KoR capability study: Mapping `.NET Koan` 2.0 to Rust

*29 December 2026 · Source baseline: [.NET Koan 2.0 product surface](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/docs/reference/product-surface.md) (`c7dd101a8`, 36 assessed capability claims across 75+ packages), cross-referenced against [LinqR 0.4.0](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/PROVIDERS.md) (`50987378`), [Koi 2.3.3](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/README.md) (`b1a47571`), and [S² 0.6.2](https://github.com/sylin-org/s2/blob/d518157b64cab0c67811902cd06017abc15743cc/README.md) (`d518157`)*

## 1. Executive overview

`.NET Koan` 2.0 spans twelve functional areas: Core composition, Entity data lifecycle, 15 Data persistence connectors, 10 Vector search connectors, DuckDB declared analytics, Multi-axis scope/tenancy/classification, Identity & OAuth 2.1 authentication, Web/REST/SSE/OpenAPI/Admin surfaces, MCP agent projections, 8+ AI model connectors & durable playbooks, Jobs/Outbox/Communication, and Object Storage/Media/Cache/Canon/Testing.

Porting all 75+ `.NET` packages mechanically 1:1 into Rust would waste years reproducing connector breadth while missing where `LinqR`, `Koi`, and `S²` already leapfrog the `.NET` implementation. Auditing `.NET Koan` against the existing Rust workspace shows four distinct disposition buckets for **KoR**:

| Disposition | Count of capability families | Meaning for `KoR` |
|---|---:|---|
| **Already solved or upgraded by `LinqR` / `Koi` / `S²`** | 9 | Query algebra, lowering, 7 certified storage/columnar/vector engines, wire/MCP schemas, console codecs, keyed stream deltas, formal verification, and LAN trust mesh already exist in Rust. |
| **Core `KoR` semantic foundation (port & strengthen)** | 11 | Entity provenance (`Tracked<T>`), lifecycle transitions, relational `#[must]` invariants, synchronous/async `#[command]`, net-committed Outbox, multi-axis `Scope`, developer-selected AI routing, and `Axum` HTTP/SSE/MCP surfaces. |
| **Deferred secondary pillars (stage after core proof)** | 10 | `BlobRef` object storage & post-commit GC, Identity/OIDC/OAuth 2.1 AS, `Canon` entity resolution, L1/L2 Cache, external brokers (Redis/AMQP), Media recipes, and Admin Studio UI. |
| **Pruned or reshaped for Rust** | 6 | MSBuild/`RegistrySourceGenerator`/`koan.lock.json` reflection ceremony, silent `ClrFilter` in-memory query fallbacks, low-demand legacy SQL connectors (Firebird, CouchDB, SQL Server in early trains), and SSR form helpers (`Web.Forms`, `Web.OpenGraph`). |

---

## 2. Pillar-by-pillar capability matrix

Read the KoR targets under the [six founding laws](../../../VISION.md#seven-founding-laws) and the [Revision 8 amendment](../../architecture/developer-sovereignty.md). A leaf such as REST supplies defaults only where the application has left a choice open. The guarantees the developer selects still apply across every participating path.

### 2.1 Core composition, activation, and runtime facts

| `.NET Koan` 2.0 capability (`product-surface.md`) | `.NET` mechanism | `KoR` mechanism & disposition | Target milestone |
|---|---|---|---|
| **Bootstrap, discovery & startup reporting** | `AddKoan()`, MSBuild reference manifest, Roslyn whole-compilation source generator, `koan.lock.json`, `SemanticActivationCompiler` ([SemanticActivationCompiler.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Semantics/SemanticActivationCompiler.cs#L10-L169)). | **Reshaped for Rust.** Cargo features make providers available. `app.with(domain)` supplies declarations. Each active pillar binds its own requirements. The host rejects unsupported fixed combinations at startup and reports the bindings to `kor explain`. See the [ownership review](kor-architectural-sufficiency.md#build-the-application-once). | **M0** |
| **Environment posture gates** (`ARCH-0128`) | `KoanEnv.Gate` (`KoanMagic` unlocked outside Production; `DevelopmentOnly` never unlocked). | **Direct port (`kor-core`).** Explicit `Posture` enum (`Development`, `Test`, `Staging`, `Production`) with `DevelopmentOnly` compile/boot gates for dev personas, cutover buttons, and Studio. | **M0 / M1** |
| **Ambient host & context flow** | CLR `AsyncLocal<HostFlow?>` ([AppHost.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Hosting/App/AppHost.cs#L18-L120)). | **Strengthened in Rust.** `ExecutionScope` binds the host and mandatory scopes. Access fails without a required scope. Watches recheck authority before refresh and delivery. Total revocation discards pending data and ends the watch without row exits. `kor::spawn` propagates scope and Clippy helps diagnose mistakes. | **M0** |
| **Runtime facts & health** (`/.well-known/Koan/facts`, `koan://facts`, `/health/live`, `/health/ready`) | `ProvenanceRegistry`, `IKoanRuntimeFactRecorder`, redacted JSON/MCP endpoints. | **Upgraded (`kor-core` + `kor-cli`).** Serves `/health/live`, `/health/ready`, and redacted `/.well-known/kor/facts` + `kor://facts`, unified with static CLI `kor explain`, `kor verify`, and `kor diff`. | **M0 (CLI) / M1 (HTTP & MCP)** |

### 2.2 Entity model, lifecycle, state machines, and brownfield mapping

| `.NET Koan` 2.0 capability | `.NET` mechanism | `KoR` mechanism & disposition | Target milestone |
|---|---|---|---|
| **Entity data semantics & routing context** (`Koan.Data.Core`, `supported-foundation`) | `class Todo : Entity`, `Save()`, `Get()`, `Query()`, `EntityContext` (`Source`, `Adapter`, `Partition`, `Clock`). | **Planned for KoR.** A generated nominal UUIDv7 or an explicit business key exists before storage. [Plain saves create, tracked saves check the observed revision and explicit upserts may replace](../../architecture/decisions.md#saving-a-value). Managed reads return `Tracked<T>` with complete values and stamps from one snapshot. Projections stay plain. Reject projected entity materialization. [Narrower command conditions](../../architecture/decisions.md#semantic-concurrency-under-review) remain under review. Data owns partition and source selection. Unsupported filters are refused. | **M0** (partitioning in **M2**) |
| **Declarative state machines & transition verbs** (`DATA-0178`, `supported-foundation`) | `Lifecycle.States(r => r.Status, s => s.On("acknowledge", ...))`, auto-projecting `POST /{id}/{verb}` and MCP tools. | **Shared state comparison.** Compare the original and proposed active relationships across saves, upserts, restores and managed commands. Serialize new owner checks against the affected parent. Expose authorized command verbs explicitly through HTTP and MCP. | **M0 (guard) / M1 (HTTP & MCP verbs)** |
| **Cross-entity business invariants** *(Gap in `.NET Koan`: required imperative `BeforeUpsert`)* | Imperative `BeforeUpsert` / `AfterUpsert` closures ([EntityLifecycleBuilder.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Lifecycle/EntityLifecycleBuilder.cs#L51-L135)). | **Planned for KoR.** Bind concrete LinqR policies for single-row checks. Relational `#[must]` methods supply inspectable predicates. Data uses relationship roles, field usage and lifecycle changes to find affected parents. Serialize the checks in business scope. Cooperating writers must satisfy the current store contracts even after a migration. [Scoped references](../../architecture/decisions.md#scoped-relationships) must survive competing parent deletion. Verify SQL audits against the selected adapter. | **M0** |
| **First-class indivisible commands** *(Partial in `.NET Koan` via `EntityContext.Atomic` / `Hold`)* | `EntityContext.Atomic` / `Hold` (`TransactionGuarantee.Coordinated` default, [TransactionGuarantee.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Transactions/TransactionGuarantee.cs#L7-L22)). | **Planned for KoR.** `#[command]` preserves `approve(...)` for in-memory use. `approve::call`, `approve::preview` and `approve::submit` share the managed operation. Require one transaction owner, stable decision reads and serializable semantics for execution. | **M0** |
| **Brownfield columns & `[Stored]` value encodings** (`DATA-0183`, `ParadigmShift`) | `[Storage(Name = "legacy_orders", Layout = Columns)]`, `[Column]`, `[Stored(True = "Y", False = "N", Format = "yyyyMMdd")]`, `StorageLifecycle.External`, `Schema.Investigate()`. | **Ported onto `linqr-store` (`M2`).** `linqr-store` already has `#[relational(table = ..., column = ...)]` and `VerifySchema` ([traits.rs](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/storage/linqr-store/src/driver/traits.rs#L65-L70)). Add typed bidirectional `#[stored(...)]` scalar codecs in `kor-data` that push encoded literal comparisons down to SQL while refusing read-only DDL mutations. | **M2** |

### 2.3 Data persistence connectors and verified cutover

| `.NET Koan` 2.0 connector / capability | `.NET` maturity | Existing `LinqR 0.4.0` asset | `KoR` disposition & rationale | Target milestone |
|---|---|---|---|---|
| **SQLite** (`Connector.Sqlite`) | `supported-foundation` | `linqr-sqlite` (47/48 conformance groups, zero-Tokio worker, custom UDFs) | **Foundation.** Extend `linqr-sqlite` with `driver.immediate` transaction callback and managed metadata envelope. | **M0** |
| **InMemory & Local JSON** (`Connector.InMemory`, `Connector.Json`) | `supported-foundation` | `linqr` slices/`Vec` + `linqr-jsondoc` (47/48 conformance groups) | **Already built in `LinqR`.** Wrap `linqr-jsondoc` in `kor-data` for zero-SQL ephemeral/conformance oracle runs. | **M1** |
| **PostgreSQL** (`Connector.Postgres`, `Relational.Npgsql`) | `supported-extension` | `linqr-sqlx` (`Postgres` pool + `tx` + `pgvector` + `IndexDialect::advise_indexes`) | **Core scale-out store.** Add parent-locking / guard-rev serialization, SSI retry, and transactional outbox DDL over `linqr-sqlx`. | **M2** |
| **MongoDB** (`Connector.Mongo`) | `supported-extension` | `linqr-mongodb` (async + sync, `Decimal128`, `$lookup`, `$expr` validators) | **Core document store.** Wrap `linqr-mongodb` with replica-set transaction capability reporting and `app.build()` capability checks (`CaseFold`, ms timestamps). | **M2** |
| **Embedded KV (`Redb`) & Columnar (`Parquet`)** *(Not in `.NET Koan`)* | N/A in `.NET` | `linqr-redb` (pure-Rust B-tree KV) & `linqr-parquet` (pure-Rust Arrow/Parquet with row-group pruning) | **Net-new `KoR` advantage.** Zero-C-dependency embedded KV and cold analytical partition target sharing 100% of `LinqR` query semantics. | **M2** |
| **Verified default Data cutover** (`Koan.Data.Cutover`, `DATA-0111`) | `supported-extension` | `LinqR` `Rows::pull` / `seek_after` + canonical `Scalar` encoding | **Upgraded (`kor-cutover`).** Constant-RAM (`O(page_size)`), zero-GC streaming copy + BLAKE3 canonical `Scalar` digest verification across SQLite, Postgres, MongoDB, and **hot-to-cold `Parquet` partition archiving**. | **M2** |
| **CockroachDB** (`Connector.Cockroach`) | `supported-extension` | `linqr-sqlx` Postgres wire | **Thin delta (`M4+`).** Reuse `kor-postgres` with CockroachDB `40001` retry and DDL dialect notes when demanded. | **M4+** |
| **DuckDB, MySQL/MariaDB, SQL Server, Redis Entity Data, Couchbase, CouchDB, Firebird, DynamoDB** | `supported-extension` / `unassessed` | None in `LinqR` (`Parquet` covers columnar lakehouse reads) | **Pruned from early trains.** `linqr-parquet` covers single-binary analytical storage without bundling C++ `libduckdb`; defer MySQL/SQL Server/DynamoDB until concrete enterprise pull justifies full `linqr-conformance` mutant certification. Never ship uncertified connectors. | **Post-1.0 (on demand)** |

### 2.4 Vector runtime and progressive hybrid search

| `.NET Koan` 2.0 capability | `.NET` packages | Existing `LinqR 0.4.0` asset | `KoR` disposition & target |
|---|---|---|---|
| **Provider-neutral Entity vector search** (`Vector<T>`, `InMemory`, `SqliteVec`, `PgVector`, `Qdrant`) | `Koan.Data.Vector` + 4 core connectors (`supported-foundation` / `supported-extension`) | **`LinqR` natively includes `Vector<N>` (`l2_distance`, `cosine_distance`, `inner_product`)** certified across `Vec`, `linqr-sqlite` (built-in `VEC_L2`/`VEC_COSINE`/`VEC_INNER` BLOB UDFs without needing external `sqlite-vec` shared libraries!), `linqr-sqlx` (`pgvector` HNSW), `linqr-parquet`, `linqr-redb`, `linqr-jsondoc`, and `linqr-qdrant`! | **Major simplification (`M3`).** `LinqR` unifies scalar filters and vector Top-K inside *one* query plan rather than splitting `Data` and `Vector` repositories! `KoR` only needs to add `[embed("...")]` save-time / outbox embedding generation on top of `LinqR`'s `Vector<N>` columns. |
| **Progressive lexical & hybrid search** (`[Searchable]`, BM25 / FTS5 / `tsvector`, `DATA-0175`) | `Koan.Data.Core`, `Koan.Data.AI` | `LinqR` portable string predicates (`icontains`, `contains_at_least`) | **Ported with explicit ranking provenance (`M3`).** Add `#[searchable]` generating SQLite FTS5 / PostgreSQL `tsvector` indexes and RRF hybrid fusion with `Vector<N>`, reporting the active search mode (`Hybrid`, `LexicalBm25`, `ExactSubstring`) in response metadata so ranking differences are never silent. |
| **Secondary vector connectors** (`Milvus`, `Weaviate`, `Chroma`, `MongoAtlasVector`, `RedisVector`, `ElasticSearch`, `OpenSearch`) | 7 additional vector packages | `linqr-qdrant` + `pgvector` + embedded `linqr-sqlite` cover local, relational, and dedicated vector tiers | **Defer past 1.0.** Embedded `linqr-sqlite` (`Vector<N>`), `pgvector`, `Parquet`, and `Qdrant` cover 95% of Rust deployments with full conformance rigor. |

### 2.5 Declared entity analytics

| `.NET Koan` 2.0 capability | `.NET` limits (`DATA-0123`, `DATA-0128`) | `KoR` upgrade (`M4`) |
|---|---|---|
| **Named analytics catalog, materialized cadence & coverage-gap log** (`Koan.Data.Analytics`, `Analytics.Web`, `Connector.DuckDb`) | Restricted parameter-free property-only grammar; C++ `libduckdb` native RID binaries; **cannot materialize under Tenancy, SoftDelete, or row scopes** (falls back to live unscoped-only tables). | **Planned with LinqR and `linqr-parquet`.** A supported grouped or aggregated LinqR question can register in the analytics catalog with `.materialize(Every::hours(6), ServeWithin::mins(15))`, writing tenant-partitioned/row-group-pruned `Parquet` snapshots in pure Rust (`#![forbid(unsafe_code)]`), preserving **full `Tenancy` and `SoftDelete` isolation** on materialized reads while keeping provenance (`engine`, `age`, `served_from`) and the agent coverage-gap log. |

### 2.6 Multi-axis scope, tenancy, soft deletion, and field-at-rest classification

`#[protected]` on a `String` tells consuming leaves how to classify the field. It leaves the Rust type, storage and query semantics alone. [ADR-003 is deprecated](../../architecture/developer-sovereignty.md#adr-003-is-deprecated). Developers can opt into at-rest encryption independently.

| `.NET Koan` 2.0 capability | `.NET` packages | `KoR` disposition & target |
|---|---|---|
| **Multi-tenancy & `ScopeParticipation`** (`ARCH-0137`) | `Koan.Tenancy`, `Tenancy.Web` | **Core (`M0` engine, `M1` admin surface).** `ScopeDimension` trait (`Tenancy`, custom `BranchScope`) verified fail-closed across every active pillar at `app.build()`, with dev-open / prod-closed posture gates. |
| **Recoverable soft deletion** (`ARCH-0101`) | `Koan.Data.SoftDelete` | **Core (`M0`/`M1`).** Lifecycle axis (`#[soft_delete]` or contributor policy) providing `.with_deleted()`, `.restore()`, and `.hard_delete()` while structurally preserving all security axes (`Tenancy` × `SoftDelete` two-axis proof). |
| **Field-at-rest authenticated encryption** | `Koan.Classification`, `Classification.Contracts` | **Ported (`M1`/`M2`, `kor-classification`).** `#[classified(encrypt_at_rest)]` applies AEAD (`AES-256-GCM` / `ChaCha20-Poly1305`) with scope-derived key custody (dev ephemeral floor; prod KMS/key-provider requirement). Startup capability check explicitly refuses server-side range/substring pushdown on encrypted columns (unlike `.NET`'s silent `TransformedMembers` client-pull in [ReadExecutor.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/Reads/ReadExecutor.cs#L33-L41)). |

### 2.7 Identity, authentication, OAuth 2.1, and sovereign mesh trust

| `.NET Koan` 2.0 capability | `.NET` packages | `KoR` disposition & target |
|---|---|---|
| **Principal authority, `[Access]` gates & dev persona floor** | `Koan.Web.Auth`, `Connector.Test`, `Security.Trust` (`ES256`) | **Core (`M1`, `kor-auth`).** Role/claim/scope `CallerAuthority`, ES256/EdDSA bearer & workload token verification, `DevelopmentOnly` `/auth/dev` persona switcher, and unified HTTP + MCP + SSE admission. |
| **Durable Identity & Tenant Memberships** (`SEC-0007`) | `Koan.Identity`, `Identity.Tenancy`, `Identity.Web` | **Ported (`M4`/`M5`, `kor-identity`).** `#[entity]`-backed `Identity` and `Membership` models binding authenticated subjects to active tenant/branch roles with dual-control impersonation audit. |
| **External OIDC / OAuth2 & Embedded OAuth 2.1 AS** (`SEC-0006`) | `Web.Auth.Server` (PKCE + Device Grant), `Google`, `Microsoft`, `Discord`, `Atproto` | **Staged (`M5`).** Standard OIDC discovery connector (covering Google, Microsoft Entra, Keycloak, Okta in one generic OIDC crate + OAuth2 presets) and optional embedded OAuth 2.1 PKCE/Device server for MCP CLI clients; defer niche `Atproto` PDS writes. |
| **Post-Quantum LAN & Machine Identity** *(Not in `.NET Koan`)* | N/A in `.NET` | **Net-new Sylin stack advantage (`M5`, `kor-koi`).** Direct `koi-wire` integration mapping enrolled `Koi` `ML-DSA-65` machine and member identities into `CallerAuthority` with zero cloud IdP required. |

### 2.8 Web, REST, SSE, OpenAPI 3.1, Studio, and client generation

| `.NET Koan` 2.0 capability | `.NET` packages | `KoR` disposition & target |
|---|---|---|
| **Governed Entity & Rule HTTP endpoints + SSE** | `Koan.Web`, `Web.Extensions`, `Web.Sse` | **Core (`M1`, `kor-web` over `Axum`).** Derive read, CRUD, transition, command and SSE routes for published operations. REST masks a `#[protected]` field by default when the caller lacks field read access. [Application code owns the final output](../../../VISION.md#developer-sovereignty-in-practice) for that field and audience, including a replacement or the original value. Other fields retain their defaults. |
| **Truthful OpenAPI 3.1 & zero-build typed JS client** (`WEB-0093`) | `Koan.Web.OpenApi`, `/_koan/client.mjs` | **Ported (`M1`/`M2`).** Describe the published answer for each audience in OpenAPI 3.1 and `/_kor/client.mjs` (plus `.d.ts`). Derive caller input from `Permit` and command declarations independently. Showing a phone number grants no right to filter or write it. |
| **Development Studio** (`GET /_koan`) | `Koan.Web.Admin` | **Ported (`M4`, `kor-studio`).** Embedded zero-CDN vanilla JS/CSS console (following Koi Night-Garden and S² `s2-web/ui` `#![forbid(unsafe_code)]`, zero-`innerHTML` standards!) projecting `kor explain`, schema investigation, live endpoint explorer, and redacted runtime facts in `DevelopmentOnly`. |
| **HTML form helpers & SPA OpenGraph social cards** | `Koan.Web.Forms`, `Koan.Web.OpenGraph` | **Deferred / non-core.** Small `Axum` middleware crates if ever needed after `1.0`. |

### 2.9 MCP and agent-facing operational surfaces

| `.NET Koan` 2.0 capability | `.NET` packages | `KoR` disposition & target |
|---|---|---|
| **Entity, Command & Playbook MCP projection** | `Koan.Mcp` (stdio & Streamable HTTP) | **Upgraded (`M1`, `kor-mcp` over `linqr-wire` + `linqr-codec`).** Projects `Permit`-governed entity queries, `#[command]` tools (with built-in S²-style `preview` dry-run mode and `"x-kor-reference"` ID typing!), and compact 2-tool catalog discovery/execution mode to minimize runtime agent prompt tokens. |
| **MCP Explorer & Governed Operations** | `Koan.Mcp.Explorer`, `Koan.Mcp.Operations` | **Ported (`M4`).** Fold MCP tool inspection into `kor-studio` and expose opt-in, grant-gated operator tools (`kor explain`, job status, schema investigation) with destructive-action confirmation receipts. |

### 2.10 AI runtime, model connectors, and durable playbooks

| `.NET Koan` 2.0 capability | `.NET` packages | `KoR` disposition & target |
|---|---|---|
| **AI election, model routing, structured output & `AiReceipt`** | `Koan.AI`, `Koan.AI.Web` | **Planned for M3.** Validate and repair structured outputs using the concrete LinqR policy. Follow the application’s model routing choices and locality guarantees. Recheck eligibility and the full revision before saving a draft. Record per-step cost and latency. |
| **In-process ONNX embeddings, JEV judges & reranking** | `AI.Connector.Onnx` | **Core local floor (`M3`, `kor-ai-onnx`).** Local sentence embeddings (`384-d` / `768-d`), fast `AiJudge` gates (like `PulseDesk`'s `SafetyGate`), and reranking with zero external server or API key. |
| **Local & Cloud LLM connectors + zero-key CLI bridges** | `Ollama`, `LlamaCpp`, `LMStudio`, `OpenAI`/GLM, `Anthropic`, `Gemini`, `ComfyUi`, CLI (`claude`, `codex`, `gemini`) | **Ported cleanly (`M3`).** One shared `OpenAiWire` Rust client covers `OpenAI`, `GLM`, `LlamaCpp`, and `LMStudio`; dedicated native connectors for `Ollama`, `Anthropic`, and `Gemini` (plus dev-gated CLI adapters and S² LAN GPU peer discovery); defer `ComfyUi` image workflows to post-`1.0` media extensions. |
| **Entity AI (`[Embed]`, `Similar`) & crash-resumable playbooks** (`AI-0046`) | `Koan.Data.AI`, `AiPlaybook.RunDurable` | **Planned for M3.** `#[embed("{name}. {description}")]` maintains `Vector<N>` columns for `.similar(&entity, top_k)`. The durable step journal lets workers reuse recorded results. A provider call that succeeded before its result was recorded requires idempotency or reconciliation to avoid a second charge. |

### 2.11 Jobs, transactional outbox, and communication

| `.NET Koan` 2.0 capability | `.NET` packages | `KoR` disposition & target |
|---|---|---|
| **Transactional Outbox & Entity Jobs** (`DATA-0182`) | `Koan.Jobs`, `Jobs.Testing`, `KoanOutboxEntry` | **Upgraded (`M0` core, `M3` cron/schedules).** Persist net committed `#[on_enter]` and `#[on_exit]` jobs in the same transaction. Keep explicit requests such as `approve::submit(...)` distinct. Use leases for recovery. Run external work outside locks and recheck revision and eligibility before saving results. |
| **Entity Events & Transport** | `Koan.Communication`, `Connector.RabbitMq`, `Connector.Redis` | **Staged (`M0` in-process occurrences, `M5` external brokers).** Preserve `.NET Koan`'s crisp distinction: `events().raise(...)` announces an uncoalesced business occurrence; `transport().send(...)` distributes an isolated entity snapshot. Start with Outbox-backed local broadcast; add Redis / NATS / RabbitMQ wakeups and cross-process transport in `M5`. |

### 2.12 Storage, media, cache, canon, observability, and testing

| `.NET Koan` 2.0 capability | `.NET` packages | `KoR` disposition & target |
|---|---|---|
| **Object Storage & `BlobRef` post-commit orphan GC** (`STOR-0012`, `STOR-0013`) | `Koan.Storage`, `Storage.Local`, `Storage.S3`, `Koan.Media.*` | **Ported (`M5`, `kor-storage`).** Scope-prefixed Local & pure-Rust SigV4 S3 storage with `BlobRef` value objects; post-commit orphan blob GC hooks straight into `KoR`'s net-committed `(original, final)` transaction ledger! Defer image-recipe `Media` rendering past `M5`. |
| **Tagged L1 / L2 Entity Cache** | `Koan.Cache`, `Adapter.Sqlite`, `Adapter.Redis` | **Staged (`M5`, `kor-cache`).** Scope-encoded (`ScopeKeyEncoder`) in-memory (`moka`-style), persistent SQLite, and Redis remote cache with post-commit tag invalidation hooked to `AfterCommit`. |
| **Canonical Entity resolution (`Canon`)** | `Koan.Canon`, `Canon.Web` | **Deferred extension (`Post-1.0`, `kor-canon`).** Entity deduplication/matching (`[MatchKey]`, union vs. `HoldOnUnion`) can be built cleanly on top of `KoR` entities and `#[command]` once core `1.0` stabilizes. |
| **OpenTelemetry observability** | `Koan.Observability` | **Core (`M1`, `kor-telemetry`).** Bridges `linqr-tracing` (`Monitor` / `Observe` run timings & row counts), `AiReceipt`, command receipts, and outbox metrics into `tracing` + OpenTelemetry OTLP. |
| **Inherited conformance & deterministic testing** (`TEST-0003`) | `Koan.Testing`, `Testing.Hosting`, `Testing.Containers` | **Upgraded (`M0`–`M4`, `kor-conformance` & `kor-sim`).** Combines `linqr-conformance` 34-mutant adapter certification, an app-inherited entity/scope conformance macro (`kor_conformance::certify_app!`), and **`kor-sim`** (single-threaded deterministic race, crash, clock, and revocation simulator). |

---

## 3. Summary of net-new `KoR` capabilities beyond `.NET Koan` 2.0

1. **Cross-entity declarative `#[must]` invariants** with field and relationship dependencies, parent serialization and provider-verified SQL violation audits. Skip checks on exit only when their result is provably unaffected.
2. **Per-instance provenance and managed commands.** Keep observed revisions in `Tracked<T>`. Commands preserve read stability and support preview. Replay requires repeatable effects.
3. **Net committed transition reconciliation** suppressing phantom outbox jobs and SSE churn when intra-transaction edits cancel out before commit.
4. **Formal predicate verification and semantic PR diffs (`kor verify` & `kor diff`)** materializing counterexample structs via `linqr::verify`.
5. **Deterministic concurrency & fault simulation (`kor::sim`)** guided by `linqr::Router` over recorded transaction `Question` dependencies.
6. **Zero-C-library `Parquet` & `Redb` storage tiers** enabling constant-RAM BLAKE3-verified hot-to-cold partition archiving and tenant-scoped materialized analytics in a single `#![forbid(unsafe_code)]` binary.
7. **Sovereign single-binary to `Koi` post-quantum LAN mesh & `wasm32` client rule sharing.**
