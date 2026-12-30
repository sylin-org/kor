# Meta-framework architecture: capability elevation, relationship graphs, auditable behaviors, and zero-compromise development floors

[Study index](README.md) · [Product vision](../../../VISION.md) · [Sixth-law review](kor-sixth-law-review.md) · [Targeted LinqR prompt](linqr-capability-elevation-and-note-lineage-prompt.md) · [Colleague review brief](kor-meta-framework-review-prompt.md)

This study captures the architectural conclusions and strategic opportunities established after the [sixth-law review](kor-sixth-law-review.md). KoR remains deliberately in its ideation and mental-model design stage (`KoR:Prelude`), using targeted compiler and source probes to verify Rust feasibility without prematurely locking workspace crates into an incomplete conceptual model.

## 1. Why a meta-framework is not a vertical framework

An application encodes concrete business rules ("mask customer phone numbers in partner directories; encrypt tax IDs with AWS KMS; cap relationship expansion at one hop"). An opinionated vertical framework bakes one preferred stack of those rules into its core.

A **meta-framework** has a tighter job:

1. **Keep domain code semantically lean.** Application domain files express business concepts, relationships, rules, transitions, and operations (`#[entity]`, `#[value]`, `#[view]`, `#[prompt]`, `#[event]`, `#[command]`, `Id<Parent>`) with ordinary Rust types and zero infrastructure plumbing.
2. **Concentrate intermediate complexity underneath.** `kor-core` holds zero opinions about PII, HIPAA, cipher suites, retention windows, or HTTP headers. Instead, it guarantees that semantic facts and contributor metadata declared once on a model thread losslessly across projections, joins, transactions, net-committed outbox diffs, live streams, and explanations until leaf actors (`kor-web`, `kor-mcp`, `kor-crypto`, `kor-ai`, storage drivers, loggers) act on the facts they understand.
3. **Design for the next reference corpus rather than yesterday's boilerplate.** Current LLM training weights reflect millions of lines of `axum + sqlx + serde` glue written to wire single endpoints by hand. Compromising a meta-framework's conceptual model to mimic that glue would forfeit its main advantage. When the underlying grammar is small, orthogonal, and free of ceremony, coding agents learn it in-context from a short specification on Day 1, and applications built on it establish the new reference corpus.

### The carrier-and-leaf contract

Cross-cutting domain rules travel from declarations to leaf actors through four domain-agnostic mechanisms owned by the meta-framework:

- **Opaque `Note` carriage:** Contributors define their own attributes (`#[protected]`, `#[encrypted]`, `#[searchable]`, `#[retention("7y")]`), which lower to [`LinqR::Note`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/entity/schema.rs#L96-L105) entries (`{ owner, key, value }`) that `linqr` and `kor-core` carry without interpreting.
- **Automatic lineage across intermediate shapes:** `#[view(T)]`, `#[derive(Projection)]`, container elements (`Vec<T>`), relationship joins, and `#[prompt]` input bindings preserve originating `(Schema, FieldId)` lineage so leaf actors downstream still see field notes without authors repeating annotations on every view.
- **Phase-separated `Answer` settlement:** Leaf presentation defaults run when initializing `Answer` from `(&Entity, &Permit)`, *before* application shaping code (`answer.phone = branch.reception.clone()` or `answer.phone = customer.phone.clone()`). Downstream JSON, CSV, and MCP codecs serialize the settled `Answer` with zero second masking pass.
- **Graph compilation and realization checks at `app.build()`:** Notes and operations distinguish `Advisory` hints from `MustHonor(stage)` requirements so `app.build()` can verify whether each active requirement is realized natively by a leaf adapter, bridged locally by a shared pillar, or gated by host `Posture`.

## 2. Universal shared capability elevation

Earlier KoR drafts reacted against silent client-side fallbacks by proposing blanket `app.build()` refusals whenever a storage or service adapter lacked an operator ([AGENTS.md](../../../AGENTS.md#rust-boundaries) Invariant 7, `KOR-ADR-017`). Inspecting `.NET Koan`'s [ClassifiedRealization.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/ClassifiedRealization.cs#L18-L52) and [ReadPlan.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/Reads/ReadPlan.cs#L166-L280) alongside `LinqR`'s [provider matrix](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/PROVIDERS.md?plain=1#L444-L493) exposed the flaw in blanket refusal:

- In `LinqR 0.4.0`, `linqr-sqlx` SQLite refuses 18 of 48 capability groups, managed `linqr-sqlite` refuses `TextPattern`, PostgreSQL refuses `TextPattern` and `ExactDecimalDivision`, MongoDB refuses `CaseFold`, `BytesOrder`, and `TextPattern`, and no SQL or document engine can push `ends_with("0199")` into AEAD ciphertext.
- Meanwhile, `linqr-parquet`, `linqr-redb`, and `linqr-qdrant` verify **48 of 48** capability groups because they push down what their engine handles natively and let `linqr-store` evaluate the remaining `LinqR` stages over streamed candidates via [`InputDriver`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/storage/linqr-store/tests/native_input.rs#L1-L115).

If KoR hard-refuses every non-uniform adapter capability, swapping stores or adding `#[encrypted]` breaks existing domain rules and pushes developers into writing unbatched `.all().await?.into_iter().filter(...)` loops in application code.

### The capability-elevation rule across all pillars

**Whenever a capability is not uniformly shareable across provider adapters, evaluate first whether the shared pillar above the adapters can realize it with identical semantics, explicit budgets, and full bootstrap/`kor explain` visibility.**

| Pillar | Adapter gap | Shared meta-framework elevation | Physical boundary that still refuses |
| --- | --- | --- | --- |
| **Data & Queries (`kor-data`, `linqr-store`)** | Engine lacks `TextPattern`, `CaseFold`, `ExactDecimalDivision`, `BytesOrder`, cross-store joins, or predicates over decrypted `#[encrypted]` fields | **Budgeted `StorePrefix + LocalResidual` split plan:** pin mandatory `Scoped`/`Restricted` filters to the store, stream candidate batches via `Rows`, reverse field transforms, and evaluate residual `LinqR` predicates/sorts locally under `data.query.local_candidate_cap` ([targeted LinqR prompt](linqr-capability-elevation-and-note-lineage-prompt.md)) | Unrepresentable stored values without a `#[stored]` codec (such as sub-millisecond timestamps in MongoDB BSON dates or NUL bytes in SQL text), or unpushable mandatory tenant scopes on shared remote stores |
| **Cryptography (`kor-crypto`)** | Storage engines (SQLite, Postgres, Mongo, Redb, Parquet) lack field-level AEAD, contextual AAD, or PQ envelope wrapping | **Pre-driver scalar sealing:** `kor-data` seals scalars before storage writes and opens them on read, binding `(scope_id, entity, field_path)` as AEAD associated data and `(adapter_id, key_version)` headers for streaming `kor-cutover` rekeying | None for storage; deterministic equality pushdown requires an explicit opt-in `BlindIndex` capability because equality tokens leak value frequency |
| **Reactions & Streams (`kor-jobs`, `kor-stream`)** | Embedded or standard relational stores lack external CDC clusters (Debezium, logical replication slots) | **Transaction-ledger reconciliation:** `kor-data` diffs net `(original, final)` states inside the write transaction, persists outbox rows atomically, and feeds post-commit per-subscriber settled answers to `DeliveryHost` | External unmanaged SQL writers bypassing KoR cannot trigger in-process stream deltas without database triggers or polling |
| **Structured AI (`kor-ai`)** | Model vendors differ wildly on JSON Schema enforcement, local vs. cloud tool calling, and retry behavior | **Policy-backed output validation and bounded repair:** `kor-ai` validates decoded responses against concrete `LinqR::Policy<Output>` and rechecks observed source revisions before committing drafts | Non-idempotent external side effects inside multi-step runs require provider idempotency keys or reconciliation |

### Scoped cryptographic adapters (`kor-crypto`)

Replacing `.NET Koan`'s single-cipher `Koan.Classification` ([ClassificationModule.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Classification/Initialization/ClassificationModule.cs#L19-L29)) and KoR's ownerless `kor-classification` placeholder with an adapter-backed **`kor-crypto`** pillar lets applications route cryptographic protection by **scope, tenant, and boundary** using the same mental model as `Data` and `Ai`:

- **Packaging mobility in Rust:** Prototype on a 100% pure-Rust local keyring adapter (`aes-gcm`, `ml-kem`, zero C toolchain), and swap in host wiring to FIPS / post-quantum `aws-lc-rs` (already used by Koi in [Cargo.toml](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/Cargo.toml#L50)), AWS KMS, HashiCorp Vault, or per-tenant BYOK HSMs without editing domain entities.
- **Post-quantum envelope wrapping:** Symmetric 256-bit AEAD is already quantum-resistant; per-cell `ML-KEM-768` would add 1,088 bytes to every value. `kor-crypto` wraps cached scope-bound Data Encryption Keys (DEKs) with hybrid `X25519 + ML-KEM-768` envelopes, protecting database dumps and cold `Parquet` S3 archives against harvest-now-decrypt-later attacks at ~30 to 40 bytes per cell.
- **Scoped REST and edge usage (distinct from transport TLS):** Transport encryption stays in TLS 1.3 / `Koi` mesh. A REST-scoped crypto binding seals **application-layer wire artifacts**: fast-rotating stateless keys for keyset pagination cursors and preview tokens (isolated from long-lived database keys), and recipient-addressed HPKE / `ML-KEM` payload or field sealing for B2B partner exports and webhooks.

## 3. First-class relationship graphs: `Id<Parent>`, `.relatives()`, `?with=`, and cross-entity queries

In `.NET Koan`, adding `[Parent<User>]` to `Todo.UserId` ([Todo.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/fundamentals/TaskGraph/Todo.cs#L42-L46)) registers bidirectional parent and child edges without coupling `User` to its children, powers 3-cardinality `Relatives()` loading (single entity, finite set, and async stream using one batched `IN` query per edge in [RelationshipGraphLoader.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Relationships/RelationshipGraphLoader.cs#L15-L145)), enforces `OnDelete` (`Restrict`, `Cascade`, `SetNull`), and drives selective `?with=` graph expansion on `EntityController` and MCP ([GovernedRelationshipExpander.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Endpoints/GovernedRelationshipExpander.cs#L23-L140), [RelationshipExpansionGateSpec.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Web/Koan.Web.WellKnown.Tests/RelationshipExpansionGateSpec.cs#L25-L60), [SearchableAndSelectiveWithSpec.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Web/Koan.Web.WellKnown.Tests/SearchableAndSelectiveWithSpec.cs#L51-L120)).

In Rust, the field type `pub user: Id<User>` or `pub category: Option<Id<Category>>` **already names the parent entity**:

```rust
#[entity]
pub struct Todo {
    pub title: String,
    pub done: bool,
    pub user: Id<User>,
    pub category: Option<Id<Category>>,
}

#[entity]
pub struct TodoItem {
    pub description: String,
    pub done: bool,
    #[parent(on_delete = Cascade)]
    pub todo: Id<Todo>,
}
```

Under Law 1, `Id<Parent>` *is* the parent declaration; `#[parent(...)]` appears only when overriding the default `Restrict` delete rule (`Cascade`, `SetNull`, `Historical`) or naming multiple roles to the same parent (`assignee` vs. `reporter`). Because `Id<T>` resolves statically to `<T as HasKey>::Key`, cross-key graphs (`i32` customer -> `String` invoice -> `Uuid` tag) compile with zero runtime key coercion or reflection visitors.

One `Id<Parent>` declaration powers four coordinated capabilities across KoR:

1. **Relational querying across parent and child edges (native pushdown + cross-store elevation):**
   `#[entity]` lowers `Id<Parent>` into a typed `LinqR` `Rel<Parent, Child>`. Domain queries, REST wire filters, and MCP tools can filter across relationships (`Todo` where `user.name == "Alex"` and `category.name == "Work"`, or `User` with open `Todo`s). Co-located entities push down to SQL `JOIN`/`EXISTS` or MongoDB `$lookup`; entities split across different stores elevate automatically to `LinqR`'s bounded `locally` / batched `IN` bridge with `kor explain` visibility.
2. **Cardinality-uniform `.relatives()` and governed `?with=` expansion (`SEC-0043`):**
   - Domain code loads `RelationshipGraph<T>` across `todo.relatives().await?`, `todos.relatives().await?`, and `Todo::query(...).rows().relatives()` using one batched query per edge.
   - Published REST (`?with=user,todo_items`, `?with=all`) and MCP (`with: ["user", "todo_items"]`) endpoints never call raw app-authority `relatives()`. Each requested edge passes through the related entity's own admission gate, mandatory scopes, row `Permit`, settled `Answer` (`#[protected]` masking and author overrides), and configurable hop/result budgets (`data.relatives.max_hops`, `data.relatives.max_results`), preserving Koan's **walled-means-silent** rule: unpermitted child types or walled parent rows are omitted silently without leaking counts or errors.
   - Runtime MCP agents retrieve *"Alex's incomplete Work todos with checklist items"* in **one governed tool call** instead of four sequential lookup turns.
3. **Flattened cross-entity `#[view(Todo)]` projections:**
   When a fixed partner or UI contract wants flat fields (`#[select(user.name)] pub owner: String`, `#[select(category.name)] pub category: Option<String>`), `#[view(Todo)]` compiles the traversal to a scoped `LinqR` join, intersecting both entities' mandatory scopes and propagating `User::name` and `Category::name` `Note`s automatically.
4. **Ledger-mediated cascades and cross-entity live invalidation:**
   - `Cascade` and `SetNull` execute through `kor-data`'s transaction ledger rather than raw SQL `ON DELETE CASCADE`, ensuring relational `#[must]` invariants, `#[on_exit]` outbox jobs, and live `KeyedView` streams observe every cascaded change.
   - Declaring `pub branch: Id<Branch>` on `Customer` gives `kor-stream` and HTTP validators an explicit compiled relationship owner to wake `Customer` subscribers when `Branch.reception` changes in `answer.phone = branch.reception.clone()`.

## 4. Auditable Behavior Directory and the four-tier posture lifecycle

In a meta-framework governed by Law 6, sane operational limits (`max_hops = 1`, `max_results = 200`, `local_candidate_cap = 5000`) must be **documented, overridable defaults**, never hardcoded walls. Conversely, conveniences that keep local development frictionless (such as a simulated OIDC login or an auto-generated local encryption key) must never silently slip into production.

Building on `.NET Koan`'s [KoanEnvGate.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/KoanEnvGate.cs#L10-L270), [ProvenanceModuleWriter.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Provenance/ProvenanceModuleWriter.cs#L101-L212), and [TestAuthModule.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Connectors/Web/Auth/Test/Initialization/TestAuthModule.cs#L26-L131) / [TestProviderGate.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Connectors/Web/Auth/Test/Infrastructure/TestProviderGate.cs#L10-L35), KoR unifies configuration, posture safety, and documentation around two rules.

### Mechanical `<pillar>.<capability>.<setting>` directory and provenance

Every configurable behavior in `kor-core`, pillars, and third-party contributors registers a typed `BehaviorDescriptor` using a three-segment dot key that maps mechanically to every surface:

- **Canonical key & Wiki anchor:** `data.relatives.max_hops` (`wiki/Behaviors#data-relatives-max-hops`)
- **`kor.toml`:** `[data.relatives]` `max_hops = 2`
- **Environment variable:** `KOR_DATA_RELATIVES_MAX_HOPS=2`
- **Scoped Rust builder (`#[track_caller]`):** `.relatives(|r| r.max_hops(2))` (capturing `file!()` and `line!()` in safe Rust)

At runtime, KoR's `ProvenanceRegistry` records every active setting alongside its exact `SettingSource` (`FrameworkDefault`, `PostureAssumption`, `ConfigFile`, `EnvironmentVar`, or `ApplicationCode("src/directory.rs:42")`), affected consumers, risk note, and secret redaction flag.

This powers four operational workflows:

1. **Zero-drift GitHub Wiki & `llms.txt` generation:** CI renders the complete Behavior Directory directly from compiled `BehaviorDescriptor`s (matching `LinqR`'s `.github/render_wiki.py` discipline), guaranteeing every key, default, posture badge, risk explanation, and override syntax matches the code.
2. **Pre-deploy production rehearsal (`kor preflight --posture production`):** Simulates booting the compiled application graph under `Posture::Production` locally or in CI, listing every unsatisfied production adapter requirement or unconsented convenience before deployment.
3. **Override delta auditing (`kor explain --overrides`):** Prints *only* where an application diverged from framework defaults and points to the exact env var, TOML line, or Rust `file:line`. Reviewers auditing AI-authored pull requests see any relaxed cap or production-magic consent in seconds.
4. **Self-documenting runtime refusals:** Hitting a limit (`413` on `max_results` or `BudgetExceeded` on `local_candidate_cap`) returns the exact Behavior Directory key and Wiki anchor in the structured diagnostic.

### The four-tier lifecycle matrix and zero-compromise development floors

Following [KoanEnvGate.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/KoanEnvGate.cs#L56-L270), **`Production` is the gate, never `!IsDevelopment()`** (so `Test`, `Staging`, and `CI` continue running with `WARN` notices rather than breaking automated suites), an **unnamed environment defaults to `Production`**, and `LooksDeployed` (such as container detection) picks cautious defaults.

Every default and built-in floor falls into one of four lifecycle classes:

| Class | Examples | `Development` | `Test` / `Staging` / `CI` | `Production` (and unnamed env) |
| --- | --- | --- | --- | --- |
| **1. Production-safe defaults** | `data.relatives.max_hops = 1`, `data.relatives.max_results = 200`, `data.query.local_candidate_cap = 5000`, `jobs.on_deploy = NewTransitionsOnly` | Active silently | Active silently | **Runs in Production with zero config required**; overridable via TOML, `KOR_*`, or Rust code |
| **2. Production-gated conveniences** (`PostureMagic`) | `data.ddl.auto_migrate`, `crypto.key_custody = local_file`, plain-HTTP OIDC authority, unencrypted storage of `#[encrypted]` fields | Active; listed in bootstrap "configure before Production" ledger | Active with `WARN` naming environment, risk, and remedy | **Refused at `app.build()`** unless replaced by a production mechanism or explicitly consented to (`KOR_...` or `KOR_ALLOW_MAGIC_IN_PRODUCTION=true`, logged at `WARN`) |
| **3. Zero-compromise `DevelopmentOnly` floors** | Local OIDC/OAuth2 simulator (`test-oidc`), local outbox mailbox (`/_kor/mailbox`), embedded Studio & MCP persona inspector (`/_kor`) | **Auto-elected** when no real adapter is configured; exercises **100% of the real contracts** offline | **Physically absent** from router and provider graph | **Physically absent and non-unlockable (`SEC-0001`).** If the compiled app graph demands the capability (e.g., `allow_role` requires an auth provider, or `kor-comm` sends mail) and `0` real adapters are configured, **`app.build()` refuses startup** |
| **4. Architectural impossibilities** | Single-commit crash ACID across two independent databases; lossy value storage without `#[stored]` | **Refused** with architectural remedy | **Refused** | **Refused** |

### Why zero-compromise development floors eliminate AI-era technical debt

In conventional stacks, asking a developer or coding agent to prototype an authenticated, multi-tenant, encrypted, notification-sending app on a laptop forces them to write throwaway mocks (`user = "dev-admin"`, plaintext columns, `std::fs::write`, `tokio::spawn`) just to pass `cargo run`. Retrofitting real infrastructure months later tears open the whole application.

By giving every external-facing pillar (`kor-auth`, `kor-crypto`, `kor-sqlite` + `kor-jobs`, `kor-storage`, `kor-comm`, `kor-ai`, `kor-web`/`kor-mcp` Studio) a built-in local floor that speaks the **real** PKCE/JWT/`CallerAuthority`, AEAD+AAD, `BEGIN IMMEDIATE` outbox, `BlobRef` orphan-GC, and 3-phase revision-fenced protocols on Day 1, **Commit 1 is already the production architecture**. Moving to production becomes adapter configuration verified by `kor preflight --posture production`, never an application rewrite.

## 5. Strategic opportunities and open mental-model frontiers

### Emergent strategic opportunities

1. **Premier compilation target for AI-authored business backends:** An agent writes less code in KoR than in TypeScript/Prisma or Python/FastAPI, needs zero throwaway Week-1 mocks thanks to dev floors, and compiles straight to a race-checked, tenant-isolated native binary whose changes are auditable via `kor diff` and `kor explain --overrides`.
2. **Instant deterministic MCP "digital twin" sandboxes (`kor sandbox`):** Combining `kor-sim`, SQLite snapshot cloning, `Note`-driven anonymization, and `kor-mcp` lets any KoR application spin up an isolated, deterministic MCP rehearsal twin in milliseconds so teams can evaluate, benchmark, and red-team operational AI agents against real business invariants before granting production access.
3. **Graph-verified compliance and privacy contributors (`kor-privacy`, `kor-audit`):** Because `kor-core` exposes compiled `Edge<Parent, Child>` graphs and lossless `Note` lineage at `app.build()`, a standalone contributor crate can statically verify complete GDPR subject-export and right-to-erasure coverage across every table and `BlobRef` referencing `Id<Customer>`.
4. **Brownfield spec extraction and live data auditing (`StorageLifecycle::External`):** Pointing KoR at legacy SQL tables lets teams codify invariants in Rust, audit live dirty rows via `LinqR::Policy`, project governed REST/MCP views immediately, and archive or cut over partitions incrementally via `kor-cutover`.

### Open mental-model frontiers to pressure-test next

1. **Universal adapter algebra across all eight pillars:** Confirm whether `BlobStorage`, `Cache`, `Messaging/Transport`, `Identity`, and `AI` cleanly fit the exact same 4-part contract (`Intent/Note` -> `Adapter capabilities` -> `Shared local bridge / Dev floor` -> `Scoped routing & Posture gate`) or expose missing seams.
2. **Multi-step durable business processes over time:** In the current roadmap, durable multi-step playbooks sit inside `kor-ai` (M3). Long-running workflows spanning days, timeouts, human approvals, external webhooks, retries, and compensations (order fulfillment, onboarding, billing dunning) are core business constructs even without AI; they likely deserve a clean domain primitive alongside instantaneous `#[command]` and one-shot `#[on_enter]`.
3. **Month-6 model, outbox, and cold-archive evolution:** Define how Active Record entities, in-flight outbox payloads, and historical `Parquet` partitions evolve when fields split, rename, or change variants without drowning authors in ceremonial migration layers.
4. **First-class business refusals and `Permit`-safe remediation hints:** Define how `#[must]` rules and commands express structured domain refusal reasons and next-action hints for humans and MCP agents without leaking unpermitted field facts.
