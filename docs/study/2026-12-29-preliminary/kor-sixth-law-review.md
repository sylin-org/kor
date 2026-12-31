# Independent review of KoR under the sixth founding law

[Study index](README.md) · [Review brief](kor-sixth-law-review-prompt.md) · [Sixth-law amendment](../../architecture/developer-sovereignty.md) · [Amended ledger](../../architecture/decisions.md#6-revision-8-decision-ledger) · [Targeted LinqR prompt](linqr-capability-elevation-and-note-lineage-prompt.md)

## Verdict

**Affirm developer sovereignty and the deprecation of `KOR-ADR-003`, then push the meta-framework separation one step further.**

A meta-framework is neither an application nor an opinionated vertical framework. `kor-core` should hold zero domain opinions about PII, masking formats, HIPAA, retention, or cipher suites. Its job is to concentrate the intermediate machinery underneath so semantic metadata declared once on a model threads reliably across projections, queries, transactions, streams, and capabilities until leaf actors (`kor-web`, `kor-mcp`, `kor-crypto`, `kor-ai`, storage adapters, loggers) can act on the metadata they understand and step aside wherever the application author supplied an explicit answer.

The same principle resolves adapter fragmentation across the framework. Whenever a capability cannot be pushed down uniformly across provider adapters (field encryption at rest, residual query operators such as `TextPattern` or `CaseFold`, predicates over locally decrypted columns, transactional outbox diffing, structured AI output repair), KoR should evaluate elevating that capability into the shared layer above the adapters, announcing the local bridge at bootstrap and in `kor explain` under explicit budgets and posture gates rather than issuing blanket build refusals.

### Smallest convincing Rust example

```rust
use kor::prelude::*;

#[entity]
pub struct Customer {
    pub name: String,
    #[protected]
    #[encrypted]
    pub phone: String,
    #[protected]
    pub email: String,
}

#[entity]
impl Customer {
    pub fn by_phone(phone: String) -> Rule<Self> {
        Self::rule(move |c| c.phone == phone)
    }
}

pub fn directory(app: &mut DomainModule) {
    app.publish("directory", Customer::rule(|_| true))
        .allow_read(Role::Partner)
        .filter("by_phone", Customer::by_phone)
        .map_answer(|_customer, branch: &Branch, answer| {
            answer.phone = branch.reception.clone();
        })
        .rest()
        .mcp();
}
```

Every piece of machinery stays underneath while each participant acts only on facts it owns:

1. `Customer` keeps ordinary `String` fields. Domain code normalizes, compares, and saves `customer.phone` without wrapper types or release tokens.
2. `kor-crypto` (an optional contributor/adapter) claims the `encrypted` field note above the storage driver, sealing `phone` with contextual AEAD associated data `(scope, "Customer", "phone")` across SQLite, PostgreSQL, MongoDB, or Redb alike. If no encryption provider is wired in `Development`, bootstrap warns with the exact field and Cargo remedy; `Production` refuses startup unless the author consents.
3. Because `phone` is encrypted at rest, SQL cannot push `c.phone == phone` into ciphertext. Within the tenant's store-pushed `PinnedScope`, `kor-data` bridges `Customer::by_phone` locally over streamed batches under a bounded `ExaminationCap` (or uses an opt-in keyed `BlindIndex` if configured) and logs that execution fact at bootstrap and in `kor explain`.
4. Before `map_answer` runs, `kor-web` and `kor-mcp` initialize `CustomerAnswer` for `Role::Partner`: `name` copies through, while unpermitted `phone` and `email` receive default masks from the `protected` note. `map_answer` overwrites `answer.phone` with `branch.reception`; `answer.email` keeps its default mask; downstream JSON, CSV, and MCP encoders serialize `CustomerAnswer` directly with zero second masking pass. Untrusted caller wire filters (`?filter={"field":"phone","op":"starts_with",...}`) remain blocked by `Permit`.

### Strongest counterargument

Retiring `Pii<T>` (`KOR-ADR-003`) gives up Rust's type-level barrier against accidental disclosure inside application code (`tracing::info!("{customer:?}")`, passing `&customer.phone` to an unapproved HTTP client, or shaping an HTTP handler while leaving an independent MCP surface on defaults) and risks turning classification hints into unenforceable comments when data crosses projections or adapter boundaries.

The meta-framework answer is to close accidental leaks through **default leaf behavior and lossless lineage** rather than revoking the author's ownership of their own struct fields:

- Thread `Note` lineage automatically across `#[view(Customer)]`, nested paths, and `#[prompt]` inputs so contributors never lose field metadata when an entity is projected.
- Have `#[entity]` redact `#[protected]` fields in generated `fmt::Debug` output by default while keeping `customer.phone` a plain `String` for intentional reads (`%customer.phone`).
- Couple default output masking on `#[protected]` fields with default external caller `Filter`, `Sort`, and `Cursor` denial in `LinqR`'s `GuardContributor` ([guard.rs](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard.rs#L212-L225)), so an unauthorized caller cannot binary-search a masked phone number through query predicates.
- Distinguish advisory presentation notes from `MustHonor` operational notes at `app.build()`, surfacing unrealized requirements through `Posture`-aware bootstrap gates ([ClassifiedRealization.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/ClassifiedRealization.cs#L18-L52)).

## First pass: independent conclusions

Recorded before reading [developer-sovereignty.md](../../architecture/developer-sovereignty.md), the amended [Revision 8 decision ledger](../../architecture/decisions.md#6-revision-8-decision-ledger), [kor-serving-pipelines-and-extensions-review.md](kor-serving-pipelines-and-extensions-review.md), [support.md](../../guides/support.md), [serving.md](../serving.md), [delivery.md](../../plans/delivery.md), or [SECURITY.md](../../../SECURITY.md).

Consider the entity from the review brief:

```rust
#[entity]
pub struct Customer {
    pub name: String,
    #[protected]
    pub phone: String,
    #[protected]
    pub email: String,
}
```

### 1. One ordinary REST publication

Suppose a partner-directory route publishes `Customer` to callers who may read the customer record, lack `phone` access, and lack `email` access.

In Rust, the statement `answer.phone = branch.reception.clone();` only compiles if `answer.phone` has type `String`. Assignment in Rust cannot be overloaded to accept a `String` on a field of type `Field<String>`. That single language rule determines where default masking must happen.

If KoR handed the author an unmasked `Customer` buffer and ran default masking later in a wire encoder, the later encoder could only inspect the resulting `String` bytes. When an author intentionally wrote `answer.phone = customer.phone.clone()` (or assigned a branch number that happened to match the stored number), zero bytes would change. A byte-comparing encoder would misread the field as untouched and overwrite the author's value with a mask.

Default masking therefore belongs at **answer initialization**, before any author shaping function runs, and **never** in a second pass afterward:

1. Storage hydrates the authoritative `Customer` value with ordinary `String` fields.
2. KoR constructs a distinct outbound `CustomerAnswer` from `(&customer, &permit)`. Fields permitted by `permit` copy their values (`answer.name = customer.name.clone()`). Fields marked `#[protected]` that `permit` does not grant receive their default mask immediately (`answer.phone` and `answer.email` both start as `"[REDACTED]"`).
3. If the publication defines a shaping closure, it runs against `(&customer, &mut answer)`.
4. The wire serializer (JSON, CSV, MCP content) encodes `CustomerAnswer` directly and performs no masking of its own. Type separation between `Customer` (domain value) and `CustomerAnswer` (settled outbound payload) is what tells every downstream encoder that field protection has already been resolved.

Under that execution order, each of the five cases stays small and predictable while `answer.name` keeps `customer.name` and `answer.email` keeps its default mask:

```rust
// 1. Supply a branch reception number
pub fn directory_answer(customer: &Customer, branch: &Branch, answer: &mut CustomerAnswer) {
    let _ = customer;
    answer.phone = branch.reception.clone();
}

// 2. Supply an application-specific last-four mask
pub fn support_preview(customer: &Customer, answer: &mut CustomerAnswer) {
    let tail: String = customer.phone.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    answer.phone = format!("***-***-{tail}");
}

// 3. Supply an empty string
pub fn blank_phone(_customer: &Customer, answer: &mut CustomerAnswer) {
    answer.phone.clear();
}

// 4a. Structural omission for an audience (preferred when no caller on this surface ever receives phone)
#[view(Customer)]
pub struct DirectoryCard {
    pub name: String,
    #[protected]
    pub email: String,
}

// 4b. Per-row omission on the generated answer when one route serves mixed callers
pub fn omit_unlisted(customer: &Customer, answer: &mut CustomerAnswer) {
    if customer.unlisted {
        answer.omit_phone();
    }
}

// 5. Supply the original value intentionally (changes zero bytes when caller already had access,
//    and replaces the initial mask when the application grants self-service access here)
pub fn verified_callback(customer: &Customer, answer: &mut CustomerAnswer) {
    answer.phone = customer.phone.clone();
}
```

When an audience never receives `phone`, `#[view(Customer)]` is better than dynamic omission because `phone` disappears from the SQL projection, the Rust struct, the OpenAPI schema, and the MCP tool schema together. When one REST endpoint includes `"phone"` for authorized callers and drops the JSON key for others, a small `omitted` bitset inside `CustomerAnswer` (toggled by `answer.omit_phone()`, while `answer.phone` remains a plain `String` field) lets the serializer skip the key and marks `phone` optional in OpenAPI without inventing a wrapper type for every assignment.

What if an audit log or `kor explain` trace wants to distinguish a framework-defaulted mask from an author assignment that happened to write the literal string `"[REDACTED]"`? If KoR never needs that runtime distinction, pre-masking needs zero hidden flags. If runtime provenance of the answer field is needed for audit headers, `CustomerAnswer` can snapshot the pre-hook masked strings (or expose `&mut CustomerFields` via `DerefMut` only when a hook is registered), though in Rust `DerefMut` alone still sees struct-level rather than field-level borrows. Keeping masking strictly prior to author code solves correctness without per-field dirty tracking.

### 2. An edit and an answer

The four operations act on different state and require different authority:

| Operation | State changed | Who authorizes it | Side effects |
| --- | --- | --- | --- |
| `customer.phone = next; customer.save().await?` | Persisted state | Domain write authority on `Customer` (and `phone`, or an authorized command) | Runs `#[must]` checks, advances monotonic storage revision, invalidates stale full-revision readers, reconciles net transitions and views |
| `answer.phone = branch.reception.clone()` | Permitted outbound state for one response | Application author in compiled Rust, bounded by caller's row read `Permit` | Alters only that response (and surfaces sharing that publication); database row and revision do not change |
| Write-only correction (`update_phone(&mut customer, next)`) | Persisted state without prior read disclosure | Application command exposure (`allow_role`) granting mutation of `phone` without `phone` read access | Updates stored `phone` and revision; receipts and conflict/validation errors must withhold the previous `phone` value |
| Self-service profile (`MyProfile` view or `/me` answer shaping) | Permitted outbound state scoped to the owning principal | Application author scoping the query (`c.owner_id == principal`) and projecting `phone` | Emits the unmasked stored `phone` only on that capability; general REST and directory routes keep their masks |

Developer sovereignty belongs exclusively to **application code and host wiring compiled by the author**, never to runtime requests from a caller:

- **Caller submits a value:** Sending `{"phone": "+1-555-0100"}` to a generic update route where the caller lacks `phone` write permission must fail before mutation rather than silently dropping the field or overriding permissions. Only an application-exposed command (such as `update_phone`) grants write-only replacement.
- **Caller requests a format:** Sending `Accept: text/csv` changes the wire codec applied to the already-settled `CustomerAnswer` or `#[view]`. It never bypasses `#[protected]` defaults or author shaping.
- **Caller names a hidden field:** Sending `?select=phone`, `?sort=phone`, `?filter={"field":"phone","op":"starts_with","value":"+1555"}`, or a keyset cursor on `phone` is untrusted caller query input. `LinqR`'s `Permit` check must refuse filtering, sorting, projecting, and cursoring `#[protected]` columns whenever the caller lacks `phone` read access (unless the author explicitly opened a bounded lookup such as exact-match caller-ID routing). Without query-side refusal, an unauthorized caller seeing `"[REDACTED]"` in responses could still recover `customer.phone` digit by digit through filter predicates.

### 3. A contributor arrives late

Adding `kor-mcp`, CSV export, `kor-tracing`, or `kor-ai` six months later tests whether classification hints and author decisions sit at the right layer:

- **What travels with the entity (`#[protected]` schema note):** Every contributor reads the `protected` field note on `Customer::phone` and `Customer::email`. A newly added MCP read tool masks both fields for unentitled callers and withholds filter/sort access on them. `kor-tracing` redacts `#[protected]` fields in generated `Debug` and structured entity span attributes unless the author explicitly logs `&customer.phone`. `kor-ai` refuses to send `#[protected]` fields to an unapproved external model route unless the author explicitly bound that prompt or field to an approved route.
- **What travels with a shared publication:** If `directory_answer` (replacing `phone` with `branch.reception`) or `DirectoryCard` (`#[view(Customer)]`) is attached to a capability in `DomainModule`, every surface hung off that capability (`.http()`, `.csv()`, `.mcp()`, `.stream()`) serves the same settled representation.
- **What stays local to one consumer:** Transport framing (HTTP cache headers, HTML links, CSV column headers, MCP tool descriptions, or an HTTP-only response decorator attached inside `.http_with(...)`) stays with that consumer and does not leak into sibling surfaces.

Checking the seven lifecycle cases:

1. **Installation and removal:** Adding or removing `kor-mcp`, CSV support, `kor-tracing`, or `kor-ai` requires zero changes to `Customer`. Removing a contributor leaves remaining surfaces unchanged.
2. **Reversed order:** `app.with(classification).with(directory)` and `app.with(directory).with(classification)` (and `.http().mcp()` versus `.mcp().http()`) must produce identical effective permissions and schemas because `DomainModule` declarations resolve at `app.build()` rather than executing imperatively in registration order.
3. **Private correction:** Suppose `customer.phone` changes from `+1-555-0199` to `+1-554-0199`. Persisted storage advances `__kor_rev`, invalidating any background worker holding the old snapshot. On a publication that masks `phone` as `"[REDACTED]"`, replaces it with `branch.reception`, or formats last-four `"***-***-0199"`, the settled `CustomerAnswer` before and after commit is equal. The live `KeyedView` stream stays silent, and the representation `ETag` does not change.
4. **Visible suffix change:** Suppose `customer.phone` changes from `+1-555-0199` to `+1-555-0200`. Under default `"[REDACTED]"` or `branch.reception`, the settled answer is still unchanged and the stream stays silent. Under the author's last-four mask, the settled answer changes from `"***-***-0199"` to `"***-***-0200"`. Diffing the settled `CustomerAnswer` in `KeyedView` emits `Delta::Modified` with the new last-four and rotates the representation `ETag`.
5. **Conditional reads:** `ETag` values on masked or shaped publications must derive from the **settled permitted representation** (plus `Vary: Authorization, Accept`), never from the raw row revision `__kor_rev`. Exposing or hashing `__kor_rev` directly into `ETag` for unentitled callers would turn `304 Not Modified` versus `200 OK` into a side channel revealing when hidden fields changed.
6. **Pending stream:** When updates queue in a live stream buffer, authority and answer shaping must be checked against the subscriber's active permit before delivery, and coalesced batches must emit only the net difference between the subscriber's last delivered answer and the current settled answer.
7. **Revocation:** If a subscriber loses `phone` read permission mid-stream while retaining access to `Customer`, the next refresh shapes `answer.phone` to its masked or branch value; because that differs from the previously delivered unmasked answer, the stream delivers a `Delta::Modified` that overwrites the previously shown phone number on the client. If the subscriber loses access to the publication altogether, the stream closes with an authorization stop rather than emitting synthetic `Delta::Exited` tombstones.

What `kor explain` reports to a human or coding agent:

- Field classification on `Customer`: `name` (unclassified), `phone` (`#[protected]`), `email` (`#[protected]`).
- Effective behavior per consumer: for `GET /directory/customers`, `MCP directory_customers`, `CSV`, and `SSE`, `email` uses the default `#[protected]` mask and denies caller filtering/sorting, while `phone` is governed by author code `directory_answer` (`src/directory.rs:14`) with no downstream re-masking.
- Verification boundary: `kor explain` distinguishes statically provable structural omission (`DirectoryCard` omits `phone`) from an opaque Rust shaping function (`directory_answer` reads `&Customer` and mutates `answer.phone`; runtime output is author-owned).

### 4. Beyond fields: conventions, vetoes, and broken promises

Two non-field areas show the two opposite mistakes a framework can make under law six: turning a default convention into an unbreakable veto, or silently relaxing an author-chosen guarantee through a fallback.

#### Example A: typed keys and historical relationships

- **Default convention:** `#[entity]` generates a concrete UUIDv7 key (`Id<Self>`) and treats any `Id<Parent>` field (such as `assignee: Option<Id<Agent>>`) as an enforced relationship in the active scope that verifies parent existence on child writes and restricts parent deletion while live children reference it.
- **When the convention becomes a wrong veto:** A currency table keyed by ISO code (`#[key] pub code: CurrencyCode`) does not want a synthetic UUID column. Likewise, an audit field `pub resolved_by: Option<Id<Agent>>` on an archived `Ticket` records historical attribution; blocking `Agent` archival forever, or refusing a typo fix on an old ticket because the resolving agent left the company two years ago, mistakes historical attribution for live ownership.
- **How the author changes it intentionally:** Declare `#[key]` on the business key field to replace generated UUIDv7 identity, and mark `#[historical]` (or `#[unlinked]`) on `resolved_by: Option<Id<Agent>>` to keep compile-time `AgentId` type safety while opting out of active-parent existence and `Restrict` deletion checks.
- **Promise a helpful fallback would break:** When the author leaves `assignee: Option<Id<Agent>>` as an active relationship governed by `Agent::within_capacity`, an adapter or delete helper that "helpfully" nulled out `assignee` on parent deletion or skipped parent-level serialization during concurrent saves would break referential and capacity guarantees the author chose. KoR must refuse writes or adapters that cannot uphold active relationship contracts.

#### Example B: transition reactions, deployment backfills, and AI routes

- **Default convention:** `#[on_enter(needs_attention)]` fires on `NewTransitionsOnly` so changing a threshold from `8` to `7` does not enqueue thousands of historical rows by surprise, and `kor-ai` refuses to send `#[protected]` fields to external model providers unless an approved route is selected.
- **When the convention becomes a wrong veto:** A team introducing a new classification reaction may genuinely want to backfill all currently matching tickets on deploy, and a company operating under an enterprise zero-retention BAA with a cloud model vendor may explicitly decide that `Ticket.description` and `Customer.phone` belong in that prompt.
- **How the author changes it intentionally:** Opt into backfill explicitly on the reaction or deployment command (`on_deploy = BackfillMatching` or `kor jobs backfill`), and authorize the model route explicitly in host wiring (`ai.route("support-drafter", enterprise_provider).allow_protected()`).
- **Promise a helpful fallback would break:** If the enterprise AI endpoint times out and `kor-ai` "helpfully" fails over to a secondary public API key configured only for public marketing prompts, or if a worker restart silently re-evaluates historical rows when the author chose `NewTransitionsOnly`, the framework breaks a chosen locality or trigger guarantee. Unavailable approved routes must queue/retry or fail visibly.

### First-pass summary before reading Pass 2

- **Preferred experience:** Plain Rust fields on `#[entity]` (`pub phone: String` with `#[protected]`), pre-masked `CustomerAnswer` construction from `(&Customer, &Permit)` prior to optional author shaping (`answer.phone = ...`), zero post-hook masking passes, `#[view(Customer)]` for static structural omission, and `Permit` enforcement against caller filter/sort/cursor probing on `#[protected]` fields.
- **Strongest objection:** Retiring `Pii<T>` (`KOR-ADR-003`) removes compile-time prevention against accidental disclosure in ordinary Rust (`format!("{customer:?}")`, ad-hoc Axum handlers, or shaping `answer.phone` only in an HTTP hook while leaving MCP or `?filter=phone...` exposed). KoR must counter the accidental paths without taking ownership away from the author: redact `#[protected]` fields in generated `Debug` impls by default, block untrusted caller `Filter`/`Sort`/`Cursor` on `#[protected]` columns via `LinqR`'s `Permit`, and attach answer shaping to the shared publication so HTTP, CSV, MCP, and streams agree.
- **Independent strategic opportunity:** Keeping `#[entity]` fields as ordinary `Queryable` Rust types (`String` rather than `Pii<String>`) restores native `FromRow` hydration across every entity. That eliminates the parallel `QueryShape` shadow structs needed in Revision 8 for `linqr::verify` counterexample synthesis, allowing `kor verify` and `kor diff` to generate concrete domain witnesses and run internal authorized queries over `#[protected]` columns (such as exact-match caller-ID lookup) using standard `LinqR` plans and `Guard`/`Permit` notes.

## Where the second pass and meta-framework lens changed our mind

Reading [developer-sovereignty.md](../../architecture/developer-sovereignty.md), [kor-serving-pipelines-and-extensions-review.md](kor-serving-pipelines-and-extensions-review.md), and the primary implementations in `LinqR` and `.NET Koan` confirmed Pass 1's core conclusion on pre-hook answer initialization and zero post-hook masking passes, while changing our mind in five places:

1. **Move PII and `#[protected]` out of `kor-core` vocabulary altogether.** In Pass 1 (and in parts of [VISION.md](../../../VISION.md#nine-founding-laws), [AGENTS.md](../../../AGENTS.md#where-work-belongs), and [SECURITY.md](../../../SECURITY.md#who-decides-what-is-allowed)), `#[protected]` still looks like a privileged core rule. In a meta-framework, `kor-core` should not know what PII or masking means. PII is one contributor-owned proof case demonstrating that arbitrary field and entity notes thread losslessly through intermediate machinery (`#[view]`, query plans, `Answer` construction, transactions, `kor explain`) to leaf actors that understand them.
2. **Replace `KOR-ADR-017`'s blanket refusal of unpushable operators and encrypted-field queries with shared capability elevation.** Earlier revisions treated any local residual query evaluation as an unacceptable fallback ([AGENTS.md](../../../AGENTS.md#rust-boundaries) Invariant 7). Inspecting `.NET Koan`'s [ClassifiedRealization.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/ClassifiedRealization.cs#L18-L52) and [ReadPlan.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/Reads/ReadPlan.cs#L166-L280) alongside `LinqR`'s [conformance matrix](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/PROVIDERS.md?plain=1#L444-L493) changed our verdict. `linqr-parquet`, `linqr-redb`, and `linqr-qdrant` already achieve 48/48 capability support by pairing native pushdown with `linqr-store`'s local reference evaluator over `InputDriver`, whereas SQL and Mongo drivers fail all-or-nothing on `TextPattern`, `CaseFold`, `ExactDecimalDivision`, `BytesOrder`, or locally encrypted columns. Elevating residual evaluation and field encryption into a budgeted, bootstrap-announced shared bridge (`StorePrefix + LocalResidual` within `ExaminationCap`) preserves adapter portability instead of pushing unbounded `.all().await?.into_iter().filter(...)` loops into user code.
3. **Withdraw `answer.omit_phone()` and hidden `omitted` bitsets.** Pass 1 Case `4b` sketched a hidden `omitted` bitset on `CustomerAnswer` for per-row key omission. Under Law 5, Rust's standard `Option<String>` on a `#[view(Customer)]` already expresses optional omission cleanly in Rust types, JSON serialization, and OpenAPI 3.1 without inventing hidden struct state. Also note that Pass 1 Case `4a` repeated `#[protected]` on `DirectoryCard::email`; once `#[view(Customer)]` propagates source-field `Note` lineage automatically, repeating `#[protected]` on views becomes unnecessary.
4. **Tighten cross-consumer sharing and expose unowned external dependencies.** [developer-sovereignty.md](../../architecture/developer-sovereignty.md#one-field-several-legitimate-answers) sharpens Pass 1's sharing rule: an authored answer travels across formats and protocols **only** when they are attached to that same named publication (`directory`), never by leaking into an independent MCP tool, log sink, or AI prompt on `Customer`. Equally important, if `map_answer` is an arbitrary Rust closure capturing an unjoined record (`branch.reception`), no component owns waking `Customer` streams when `Branch` changes unless `Branch` is declared as an explicit input (`|customer, branch: &Branch, answer|`) or joined in the view.
5. **Handle non-`String` fields honestly.** Pass 1 focused on `String` masks. Putting `#[protected]` on `salary_cents: i64`, `birth_date: Date`, or `draft: Option<DraftReply>` ([decisions.md](../../architecture/decisions.md#sensitive-inputs-and-outputs)) exposes a static type constraint: substituting `"[REDACTED]"` breaks typed JSON/OpenAPI clients, while substituting `0` fabricates false business numbers. Non-`String` unpermitted fields must default to `None` when `Option<T>`, or require a `#[view]` omission or type-valid author value rather than emitting untyped string masks.

## Second pass: laws one, five, and six in a meta-framework

Applying Laws 1, 5, and 6 together separates three questions that frameworks routinely conflate:

| Question | Governing law | Meta-framework rule |
| --- | --- | --- |
| What can the application author omit? | Law 1 (Irreducible declaration) | Mechanical trait stacks, UUIDv7 allocation plumbing, transaction acquisition, outbox persistence, repeated annotations on `#[view]` types, and default boundary handling for contributor notes. |
| What can `kor-core` omit? | Law 5 (Architectural sufficiency) | Wrapper types (`Pii<T>`), exemption attributes (`#[allow_raw]`), per-field dirty/omission bitsets, central masking or classification policy engines, duplicate entity schemas, and per-adapter re-implementations of capabilities the shared data/AI/web layer can supply once. |
| Who decides when intent is stated? | Law 6 (Developer sovereignty) | Compiled application code and host wiring override conventions for the specific field, operation, route, or audience they address, while leaving unrelated defaults and chosen invariants intact. Remote caller payloads never count as developer intent. |

### The carrier-and-leaf contract

To keep domain declarations lean without hardcoding vertical policies into `kor-core`, cross-cutting rules such as PII, AEAD encryption, residency, currency formatting, or retention should travel through four domain-agnostic mechanisms concentrated inside the meta-framework:

1. **Opaque note carriage (`Note { owner, key, value }`).** Contributors define their own attributes (`#[protected]`, `#[encrypted]`, `#[retention("7y")]`), which lower to schema and operation notes ([schema.rs](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/entity/schema.rs#L96-L105)). `kor-core` and `linqr` carry them and never interpret their keys.
2. **Automatic lineage across intermediate shapes.** When `#[view(Customer)]` or a query selection projects `row.phone` (or `row.draft.summary`), the generated view schema inherits the originating `(EntitySchema, FieldId)` lineage and its notes automatically. Leaf actors downstream (`kor-web`, `kor-mcp`, `kor-ai`, `kor-tracing`) see the original notes without the author re-annotating every view.
3. **Phase-separated settlement (`(&Entity, &Permit) -> Answer`).** Leaf presenters apply their defaults when constructing `Answer` from the hydrated domain value and caller `Permit`, *before* any application shaping function runs. Once `Answer` is handed to author code and then to wire codecs (JSON, CSV, MCP), presentation defaults are finished. No downstream serializer ever runs a second masking pass or diffs bytes.
4. **Capability elevation and `Posture`-gated realization at `app.build()`.** Each carried note declares whether it is `Advisory` (safe for uninterested leaves to ignore, such as a REST mask hint in a headless CLI) or `MustHonor(stage)` (such as `encrypt_at_rest` on storage writes). At `app.build()`, after compiling the full entity, rule, contributor, and adapter graph:
   - If the bound leaf adapter honors the capability natively, use the native path.
   - If the adapter lacks native support and the shared pillar can realize it locally with identical semantics (pre-driver AEAD field sealing in `kor-data`, or `StorePrefix + LocalResidual` query completion within `ExaminationCap`), activate the local bridge, emit a structured bootstrap notice, and record the execution fact for `kor explain`.
   - If a `MustHonor` requirement has neither native nor local realization (for example, `#[encrypted]` is declared on `Customer.phone` with no `kor-crypto` provider registered, or local dev key custody is active), enforce `.NET Koan`'s posture gate ([ClassifiedRealization.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/ClassifiedRealization.cs#L48-L52), [ClassificationModule.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Classification/Initialization/ClassificationModule.cs#L39-L53)): lower postures warn clearly with entity, field, risk, and Cargo remedy; `Posture::Production` refuses startup unless the sovereign developer gives explicit consent.

### Two places where the current sixth-law interpretation goes too far

1. **Saying a classification hint "supplies no grant or veto" without separating application Rust code from external caller wire queries.**
   In [developer-sovereignty.md](../../architecture/developer-sovereignty.md#adr-003-is-deprecated) (*"does not mandate... a global ban on filtering"*) and `KOR-ADR-006` ([decisions.md](../../architecture/decisions.md#6-revision-8-decision-ledger), *"A hint cannot create a grant or a veto"*), removing the ban on **application code** querying `Customer::phone` is essential; `Pii<T>` previously blocked developers from writing `Customer::query(|c| c.phone == input)` in their own domain logic. Extending "no veto" to **default caller-supplied wire queries** on a one-line `app.read::<Customer>().rest()` or `.mcp()` publication goes too far. If REST masks `answer.phone` for an unentitled caller while leaving ad-hoc caller `?filter=` and `?sort=` open on `phone` unless the developer separately configures a filter block, an unentitled caller can extract a 10-digit phone number in roughly 35 `starts_with` or range requests. Whenever a delivery contributor masks an unpermitted `#[protected]` field by default, its `GuardContributor` must also default-deny untrusted caller `Filter`, `Sort`, `Aggregate`, and `Cursor` access on that column ([guard.rs](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard.rs#L212-L225)), yielding only when the developer explicitly publishes a refinement rule such as `.filter("by_phone", Customer::by_phone)`.
2. **Requiring identical behavior with and without `#[protected]` across `fmt::Debug` diagnostics (`M0` Case 16).**
   [delivery.md](../../plans/delivery.md#m0-acceptance-cases) Case 16 states: *"Repeat without `#[protected]`. Application behavior must match."* Domain field access, mutation, query semantics, and persistence must match verbatim. Extending that equivalence to macro-generated `std::fmt::Debug` formatting goes too far: a single `#[tracing::instrument]` span or failed assertion on `Customer` or `Ticket` would dump unredacted `phone`, `email`, and `description` values to logs and OTLP traces. Having `#[entity]` redact fields carrying a secrecy/protection note in generated `Debug` output (`phone: "<protected>"`) introduces zero wrapper types, preserves direct `tracing::info!(phone = %customer.phone)` when the author chooses to log a value, and closes the most common accidental leak in Rust services.

## Technical constraints grounded in primary source paths

| Subject | Evidence in primary source | Inference | Proposed behavior for KoR / LinqR |
| --- | --- | --- | --- |
| Wire veiling vs. authored answers | In `LinqR 0.4.0`, [`present_row`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/src/present.rs#L50-L63) runs `veil.replacement(Some(col), scalar)` during final `ScalarRow -> serde_json::Value` serialization and wraps every veiled cell in `Value::String(text)`. | Routing an already-shaped `CustomerAnswer` through `present_row` would overwrite `answer.phone = customer.phone.clone()` or `branch.reception` with a mask, and veiling a non-text column (`i64`, `Date`) in `present_row` silently mutates its JSON type to `string`. | Resolve default field masks during `(&T, &Permit) -> Answer` construction prior to author shaping; pass settled `Answer` values to plain JSON, CSV, and MCP serializers with no second masking pass; disallow untyped string replacement on non-`String` columns. |
| Column query checks vs. sealed row scopes | [`Permit::check`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/permit.rs#L318-L320) delegates to `Columns::check_access`, where [`Guard::allowed_column`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard.rs#L212-L225) blocks `Cursor` and unpermitted `Filter`/`Sort` on veiled columns; [`Under<&Permit>`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/restricted.rs#L155-L165) separately seals `permit.scope` ahead of user stages via `NarrowScope`. | Calling `Permit::check` alone validates column usage without installing tenant or row restrictions, while trusted application `Rule<T>` predicates narrowed via `NarrowScope` can filter on `stage` or `phone` without granting caller wire access. | Keep trusted publication predicates (`needs_attention`, `by_phone`) on `NarrowScope` and run `Permit::check` strictly against caller-supplied `WireQuery` filters, sorts, projections, and cursors. |
| Post-action output pipelines | `.NET Koan`'s [`EntityOutputTransformFilter`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Transformers/EntityOutputTransformFilter.cs#L49-L95) inspects runtime `ObjectResult` values via reflection after controller execution, chains `IEntityEnricher` instances, and switches `ContentTypes` on terminal `IEntityTransformer` selection. | Reflection over erased `object?` payloads after query execution cannot prune SQL columns, cannot distinguish an author's byte-identical `customer.phone.clone()` from an untouched field, and lets batch enrichers reorder or drop admitted rows. | Select the authorized `#[view]` or `Answer` contract before query planning, keep row identity and cardinality host-owned during keyed enrichment, and treat `Accept` codecs (JSON, CSV) as pure encoders over the settled answer. |
| `Note` carriage across projections and arrays | [`Note`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/entity/schema.rs#L96-L105) is carried on `Schema` and `ColumnDef` without `linqr` core reading it, whereas [`ColumnDef::array_element`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/entity/schema.rs#L339) sets `notes: &[]` and [`#[derive(Projection)]`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr-macros/src/derive/projection.rs#L24) builds a fresh `Schema` from the projection struct's AST with empty notes unless re-annotated. | Any contributor note (`#[protected]`, `#[encrypted]`, currency, retention) placed on `Customer::phone` or `Vec<String>` disappears when projected into `#[view(Customer)]` unless lineage is threaded by the macro/plan layer. | Patch `ColumnDef::array_element` in `linqr` to retain `self.notes`, and emit source `(Schema, FieldId)` lineage on `#[derive(Projection)]` / `#[view(T)]` so leaf actors see inherited notes automatically ([targeted LinqR prompt](linqr-capability-elevation-and-note-lineage-prompt.md)). |
| Entity witness synthesis in `linqr::verify` | [`verify::search`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/verify/search.rs#L173-L189) hydrates candidate scalar rows via `witness.complete()` (`T::try_from_row`) and returns `Unknown` whenever hydration fails. | Under deprecated `ADR-003`, `Pii<T>` fields broke `FromRow` and forced parallel `QueryShape` structs; with plain Rust fields restored, every `#[entity]` hydrates natively inside `linqr::verify` within its decidable expression fragment. | Run `kor verify` and `kor diff` directly on domain entities with zero `QueryShape` shadow structs, and format synthesized `Witness<T>` outputs through the active `Permit` / `Answer` pipeline so CLI and PR outputs redact unpermitted protected values by default. |
| Hybrid pushdown and local residual completion | In [`PROVIDERS.md`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/PROVIDERS.md?plain=1#L444-L493), `linqr-parquet`, `linqr-redb`, and `linqr-qdrant` verify 48/48 capabilities via [`InputDriver`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/storage/linqr-store/tests/native_input.rs#L1-L115), whereas SQL and Mongo drivers refuse `TextPattern`, `CaseFold` (Mongo/SQLx-SQLite), or `ExactDecimalDivision` (PG/Mongo) as all-or-nothing errors. `.NET Koan`'s [`ReadPlan.Compile`](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/Reads/ReadPlan.cs#L187-L280) pins `PinnedScope` to the store and finishes `TransformedMembers` and unsupported conjuncts locally over seek batches under `ExaminationCap`. | Refusing the entire query when one conjunct hits an adapter gap or a locally AEAD-encrypted column breaks provider mobility, while silent unbounded fallback risks production table scans. | Add opt-in budgeted split execution (`StorePrefix + LocalResidual` with pinned mandatory scopes and `max_candidates`) to `linqr-store` ([targeted LinqR prompt](linqr-capability-elevation-and-note-lineage-prompt.md)), and surface active bridges at `app.build()` and in `kor explain`. |

## Audit of all 18 architectural decisions

| ID | Verdict | Smallest owner | Convention an author may replace | Chosen guarantee | First concrete failure if removed |
| --- | --- | --- | --- | --- | --- |
| `KOR-ADR-001` | Clarify | `kor-macros` (`#[entity]`, `#[value]`) | Generated derives, redacted `Debug` for noted secret fields, direct field edits + `.save().await?`; replaceable with custom constructors, methods, collaborators, or explicit `Debug`/`Display`. | Domain files stay plain, testable Rust free of `&Cx`, connection handles, and derive ceremony. | Every entity regresses to 6-trait boilerplate or leaks `#[protected]` fields in `#[instrument]` debug spans. |
| `KOR-ADR-002` | Simplify | `kor-macros`, `kor-data`, delivery leaves | Single entity struct serving storage, `Queryable`, and default leaf presentation; replaceable with `#[view(T)]`, authored `map_answer`, or `#[stored]` codecs. | Persisted, queryable, and permitted responsibilities stay distinct without maintaining three structs or `#[linqr(skip)]` shadow rows. | Display masks overwrite stored data on round-trip, or private columns and revisions leak into default public responses. |
| `KOR-ADR-003` | **Deprecated** | None (retired; reserve ID for history) | Former `Pii<T>`, provenance swaps, and `release_pii` gates removed; contributor notes (`#[protected]`, `#[encrypted]`) remain optional and author-overridable. | Ordinary Rust field types remain directly readable, writable, and queryable by the application author. | N/A (see residual dependencies below for five leftover artifacts to delete). |
| `KOR-ADR-004` | Retain | `kor-core` (`Tracked<T>`) + `kor-data` adapter CAS | Plain `T::save()` creates, `Tracked<T>::save()` checks observed revision, tombstones block both; replaceable explicitly via `T::upsert()` or authorized `restore`. | No silent lost updates, no accidental overwrite from detached values, no ABA stamp reuse after delete/recreate, and recoverable edits via `SaveError::recover()`. | Saving a stale clone or an old handle after key recreation silently overwrites another writer's committed state. |
| `KOR-ADR-005` | Retain | `kor-data` (`Managed` `LinqR::Answer` impls) | Complete authorized entity queries return `Tracked<T>` from one snapshot; replaceable with `.select(...)` or `#[view]` for plain untracked values. | Editable entities always carry a consistent snapshot stamp; partial or `.distinct()` entity projections fail at compile time rather than returning detached `T`. | `Todo::query(...).distinct().all()` yields untracked `Todo` structs whose `.save()` attempts duplicate inserts or torn-read overwrites. |
| `KOR-ADR-006` | Amend | `kor-core` (`ExecutionScope`) + `LinqR::Permit` | Inherited mandatory scope, dual-point watch reauthorization, and default denial of **caller** `Filter`/`Sort`/`Cursor` on unpermitted `#[protected]` columns; replaceable by explicit scope bindings or `.filter("by_phone", ...)`. | Active scopes prepend ahead of stage 0; revoked streams stop without buffered leaks or fake `Exited` events; caller input never elevates authority. | `take(1)` before scope leaks cross-tenant rows, revoked watches emit synthetic deletions, or unentitled callers binary-search masked fields via `?filter=`. |
| `KOR-ADR-007` | Retain | `kor-macros` (`FooId`, `new!`) + `LinqR::HasKey` | Generated nominal UUIDv7 `id` allocated before first save via `new!`; replaceable with `#[key]` on any field using ordinary struct literals. | Unsaved entities can link in memory with distinct ID types (`AgentId` vs. `TicketId`), while natural-key tables carry zero synthetic UUID columns. | Swapped `agent_id`/`ticket_id` arguments compile silently, or brownfield tables like `Country` require fake UUID primary keys. |
| `KOR-ADR-008` | Retain | `kor-macros` (`Edge`) + `kor-data` (`_kor_contracts`) | `Id<Parent>` implies live same-scope integrity and `Restrict` deletion; replaceable with global-catalog scope bindings, `#[inverse(role)]`, or `#[historical]` attribution. | Live enforced references resolve to live parents in scope under shared concurrency and transaction-checked writer contract versions. | Concurrent parent deletion leaves orphaned active assignments, or a stale parent-only binary lowers `Agent.capacity` below active child count. |
| `KOR-ADR-009` | Retain | `kor-core` (`DomainModule`) + `LinqR::Policy` | Concrete `Policy<T>` and relational `#[must]` bind across all write paths independently of HTTP/MCP exposure; replaceable per rule with advisory `#[should]`. | Headless saves, commands, imports, and tools enforce identical domain invariants; advisory diagnostics never block commits. | Generic `T::policy()` hits `LinqR 0.4.0`'s empty fallback (`policy.rs:192`) and commits an `Assigned` ticket with `assignee: None`. |
| `KOR-ADR-010` | Retain | `kor-data` + adapter parent serialization | Full business-population counting under parent serialization and full-revision tracked saves; replaceable with an explicit narrow `#[command]` when an operation intentionally tolerates unrelated private edits. | Concurrent writes cannot overbook the last capacity slot even when a caller's read `Permit` hides sibling rows. | Two workers read 0/1 active tickets for Sam and both commit (write skew), or restricted callers undercount active assignments. |
| `KOR-ADR-011` | Retain | `kor-macros` + `kor-data` + optional `kor-jobs` | `#[command]` keeps plain `fn` and generates sibling module (`call`, `preview`, `submit`) stabilizing `&T` decision reads; replaceable with plain Rust methods or explicit multi-store workflows. | Decision reads (including recorded `Question` queries and empty results) hold through commit; `preview` rolls back all state and stamps. | Concurrent modification of a read-only `&CreditPolicy` commits unvalidated, or `preview` mutates live rows or leaks provisional stamps. |
| `KOR-ADR-012` | Retain | `kor-core` (frame clock/IDs) + `kor-data` receipts | Deterministic replay-pinned clock/UUIDv7 sequence and retry restricted to repeatable DB work; replaceable with explicit idempotency keys and durable operation receipts. | Serialization retries produce stable IDs without duplicating external side effects, and lost acks recover committed receipts accurately. | Automatic retry double-charges an external payment/LLM call, or duplicate-key errors misattribute another writer's commit as caller success. |
| `KOR-ADR-013` | Retain | `kor-data` (`TransactionRoute` check) | Single default store route per atomic unit; replaceable by routing entities/partitions across stores using explicit outbox reactions or workflows. | Indivisible `#[command]` operations commit under one transaction owner or refuse before effects. | Two SQLite files sharing `kor-sqlite` partially commit half of an assignment and permanently leak agent capacity. |
| `KOR-ADR-014` | Clarify | `kor-data` (net ledger) + `kor-stream` (`KeyedView`) | Net `(original, final)` transition outbox diffing and per-subscriber settled-answer diffing; replaceable with `events().raise(...)` for uncoalesced occurrences and explicit collaborator inputs on `map_answer`. | Self-canceling in-transaction edits (`3 -> 10 -> 3`) emit neither jobs nor SSE churn; last-four masks update on suffix changes and stay silent on hidden prefix edits. | Temporary in-transaction states trigger phantom AI drafts, or an undeclared external capture (`branch.reception`) leaves live views stale when `Branch` changes. |
| `KOR-ADR-015` | Retain | `kor-jobs` (3-phase outbox runner) | Lock-free external execution, full source-revision recheck on commit, and `OnDeploy::NewTransitionsOnly`; replaceable with explicit `BackfillMatching` or custom merge commands. | Slow external calls never stall DB writers, rule edits never enqueue surprise historical storms, and stale AI drafts cannot overwrite newer customer text. | Holding `BEGIN IMMEDIATE` across an LLM call freezes SQLite writes, or skipping revision recheck overwrites a customer's corrected description. |
| `KOR-ADR-016` | Clarify | `kor-web` / `kor-mcp` (`Answer` builder) | Pre-hook leaf defaults on unpermitted fields, representation-hashed validators, and `Conflict::Unavailable` for undisclosable rows; replaceable per field/audience via `map_answer` or `#[view]`. | Authored field values survive serialization untouched; limited views and `409`/`304` responses leak neither `__kor_rev` nor hidden edits. | Downstream encoders re-mask `answer.phone = customer.phone.clone()`, or `ETag` / conflict diffs expose private edits to unpermitted callers. |
| `KOR-ADR-017` | **Amend** | `kor-core` (`app.build()`), `kor-data`, `linqr-store` | **Elevate non-uniform adapter capabilities to budgeted local bridges (`StorePrefix + LocalResidual`, local AEAD transforms) with `Posture`-gated bootstrap warnings;** replaceable via `.examination_cap(N)`, adapter swap, or explicit `Production` consent. Keep index advice strictly read-only. | Portable business rules and locally encrypted fields keep exact `LinqR` semantics across adapters with visible costs in bootstrap logs and `kor explain`; only unbridgeable physical lies (lossy storage without codec, fake cross-store ACID) hard-refuse. | Blanket refusal breaks adapter swaps and encrypted-field lookups (forcing unbatched `all()` scans in app code), whereas silent uncapped fallback OOMs production hosts. |
| `KOR-ADR-018` | Simplify | Upstream `linqr-sqlite` + `kor-sqlite` | Single `driver.immediate` worker closure running `BEGIN IMMEDIATE` and single-SQL entity+stamp fetch; replaceable with `StorageLifecycle::External` (M2) or another store adapter. | No deferred-lock `SQLITE_BUSY_SNAPSHOT` deadlocks and no split-read stamp races, with direct `Queryable` hydration now that `Pii<T>` is gone. | Deferred transactions deadlock under assignment races, or a separate revision lookup pairs stale row data with a newer stamp. |

### Requirements with no defensible owner (cut or bound)

1. **A standalone `kor-classification` contributor crate ([AGENTS.md](../../../AGENTS.md#where-work-belongs), [delivery.md](../../plans/delivery.md#possible-later-boundaries)).** Once `KOR-ADR-003` is retired and [developer-sovereignty.md](../../architecture/developer-sovereignty.md?plain=1#L67) bans a central classification or masking policy engine, "classification" has no runtime logic left to own. The `#[protected]` attribute lowers to a zero-dependency `Note` in `kor-core` read directly by delivery leaves (`kor-web`, `kor-mcp`, `kor-ai`, `kor-tracing`), while AEAD encryption, KMS custody, and blind indexing belong to a purpose-scoped cryptographic adapter family (`kor-crypto` + `kor-crypto-*`). Rename `kor-classification` to `kor-crypto` so no contributor resurrects a central clearance registry inside it.
2. **Live stream and validator reactivity to undeclared external state inside opaque `map_answer` closures (`README.md` / `KOR-ADR-014`).** In `answer.phone = branch.reception.clone()`, if `branch` is fetched ad hoc or captured from ambient memory inside an opaque `Fn(&Customer, &mut CustomerAnswer)` closure, neither `LinqR`, `kor-data`, nor `kor-stream` owns waking `Customer` subscribers or rotating `Customer` `ETag`s when `Branch.reception` changes. Require external collaborators used in answer shaping to be declared in the signature or joined view (so `kor-stream` subscribes to `Branch` invalidations and `Cache-Control` / `ETag` hashes both inputs), and mark opaque single-entity closures as refreshing on `Customer` commits only (`Cache-Control: no-store`).
3. **Core-level PII policy language in Founding Law 2 and `SECURITY.md`.** [VISION.md](../../../VISION.md#nine-founding-laws) and [decisions.md](../../architecture/decisions.md#2-nine-founding-laws) list `"PII locality"` among core guarantees, and [SECURITY.md](../../../SECURITY.md#responsibilities-in-the-proposed-design) mixes core scope/concurrency invariants with leaf-specific REST masking and KMS rules. `kor-core` owns **route and execution locality** (binding work to developer-approved storage, crypto, and model routes) and **note realization checks**; individual leaf contributors own their domain rules.

### Residual `KOR-ADR-003` dependencies to remove

1. **`#[linqr(skip)]` shadow-mapping warnings for `draft` and `description`** ([delivery.md](../../plans/delivery.md#m0-contracts), [AGENTS.md](../../../AGENTS.md#data-and-application-contracts), [decisions.md](../../architecture/decisions.md#persisted-queryable-and-permitted-state)): `description: String` and `draft: Option<DraftReply>` were only skipped by `Queryable` when wrapped in `Pii<T>`. Both are now ordinary `Queryable` types; only framework envelope metadata (`__kor_rev`, scope/lifecycle columns) lives outside the domain struct.
2. **`"#[protected] on a String"` wording mismatch** ([AGENTS.md](../../../AGENTS.md#data-and-application-contracts), [SECURITY.md](../../../SECURITY.md#who-decides-what-is-allowed), [kor-capability-study.md](kor-capability-study.md?plain=1#L72) vs. `#[protected] pub draft: Option<DraftReply>` in [decisions.md](../../architecture/decisions.md#sensitive-inputs-and-outputs)): allow contributor notes on any field type, and specify that default leaf masking applies text masks to `String`, `None` to `Option<T>`, and refuses unprojected exposure of non-nullable non-text scalars (`i64`, `Decimal`, `Date`) unless the author supplies a view or type-valid value.
3. **`"PII locality"` in Law 2** ([VISION.md](../../../VISION.md#nine-founding-laws), [decisions.md](../../architecture/decisions.md#2-nine-founding-laws)): generalize to *data and execution locality*.
4. **`kor-classification` crate entries** ([AGENTS.md](../../../AGENTS.md#where-work-belongs), [delivery.md](../../plans/delivery.md#possible-later-boundaries)): replace with `kor-crypto` (adapter-backed field sealing, key wrapping, and wire token signing/sealing).
5. **Unannotated historical summaries in [study index](README.md#developer-sovereignty--sixth-law-amendment)** (`PublicResource` on line 29 and `QueryShape` for `Pii<T>` on line 44): mark both as retired with `KOR-ADR-003`.

## Strategic opportunities unlocked by law six and meta-framework elevation

| Opportunity | Developer change | Contributor burden | Runtime agent outcome | Case that would disprove the claim |
| --- | --- | --- | --- | --- |
| **1. Scoped cryptographic adapters (`kor-crypto`) & streaming rekey cutover** | Annotate `#[encrypted]`, bind default or scoped crypto adapters in host config (`AtRest`, per-tenant BYOK, cold `Parquet` PQ-hybrid envelope, REST cursor/partner HPKE sealing). | Medium: `kor-data` binds `(scope, entity, field)` AAD and `(adapter_id, key_ver)` headers; `kor-cutover` adds rekey pass; thin adapter crates wrap RustCrypto, `aws-lc-rs`, or KMS. | Agents query and mutate entities normally while storage dumps, cold archives, cursors, and B2B exports stay cryptographically isolated per tenant and purpose. | Envelope header parsing or DEK cache misses add unacceptable latency on SQLite batch reads, or rotating adapters strands unreadable historical rows during live traffic. |
| **2. Shared capability elevation (`StorePrefix + LocalResidual`)** | Zero domain edits when swapping SQLite, SQLx, Postgres, or MongoDB or filtering over locally decrypted `#[encrypted]` columns; optional `.examination_cap(N)` override. | Medium in `linqr-store` ([prompt](linqr-capability-elevation-and-note-lineage-prompt.md)): conjunct splitter, pinned `Scoped` guard, streamed `Rows` evaluation under `max_candidates`, `ExecutionPlan` + bootstrap reporting. | Agent MCP tools keep consistent query capabilities across deployments instead of failing mid-workflow on dialect gaps (`CaseFold`, `TextPattern`, encrypted fields). | Real multi-tenant queries frequently exceed safe `ExaminationCap` budgets without an index, turning local bridges into noisy `BudgetExceeded` failures anyway. |
| **3. Lossless `Note` lineage into `#[view]` and `#[prompt]`** | Remove repeated `#[protected]` attributes from `#[view(T)]`; bind `#[prompt]` inputs to `&T` or `#[view(T)]` instead of ad-hoc `format!` strings. | Small: propagate `(Schema, FieldId)` lineage in `linqr-macros` / `kor-macros`; `kor-ai` checks projected field notes against route policy at `app.build()`. | Smaller prompt context (only projected view fields sent) and zero runtime `EgressDenied` surprises because route mismatches fail at `app.build()` and show up in `kor explain`. | Most production prompts require free-form procedural string assembly across external APIs, forcing `kor explain` to mark the majority of prompts `opaque Rust input`. |
| **4. Sovereign blind-lookup rules & `Permit`-governed witnesses/refusals** | Add a 3-line rule (`Customer::by_phone`) and `.filter("by_phone", Customer::by_phone)` while keeping `phone` masked in answers and closed to general wire filters. | Small: `kor-web`/`kor-mcp` bind parameterized `Rule<T>` refinements on `NarrowScope`; `kor-cli` and MCP error formatters run `Witness<T>` and failing `Policy` clauses through `Permit`. | Support agents resolve an inbound caller to `CustomerId` in one tool call without bulk PII read grants, and receive actionable 1-turn self-correction details on permitted rule failures without leaking protected values. | Low-entropy lookup domains (such as 4-digit PINs or small tenant phone pools) permit practical enumeration without host rate limiting, or `linqr::verify` returns `Unknown` on too many string rules to yield witnesses. |

### Why scoped cryptographic adapters outperform `.NET Koan`'s `Koan.Classification`

In `.NET Koan`, [ClassificationModule.cs](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Classification/Initialization/ClassificationModule.cs#L19-L29) hardcodes `AesGcmFieldCipher` and a single global `IClassificationKeyProvider` for writable strings at rest. Elevating cryptography into an adapter pillar (`kor-crypto`) parallel to `Data` and `Ai` solves a Rust build tension (pure-Rust `aes-gcm`/`ml-kem` local floor with zero C toolchain versus FIPS and post-quantum `aws-lc-rs` already used by Koi in [Cargo.toml](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/Cargo.toml#L50) or cloud HSM/KMS adapters) while adhering to four strict cryptographic boundaries:

1. **Scope REST crypto to wire tokens and recipient-addressed payloads, never transport TLS.** Transport encryption belongs to TLS 1.3 (`X25519MLKEM768`) or the `Koi` mesh. At the REST leaf, a scoped crypto adapter earns its keep by sealing stateless pagination cursors and preview tokens with fast-rotating edge keys separate from database keys, and by sealing B2B responses or webhook payloads to a partner's public key (HPKE / `ML-KEM`) when the author chooses encrypted partner delivery over masking.
2. **Use post-quantum KEM (`X25519 + ML-KEM-768`) for envelope DEK wrapping, never per cell.** Symmetric 256-bit AEAD is already quantum-resistant, whereas per-cell `ML-KEM-768` would add 1,088 bytes to every phone number. Wrapping cached scope-bound Data Encryption Keys protects database dumps and cold `Parquet` archives against harvest-now-decrypt-later attacks at roughly 30 to 40 bytes per field.
3. **Make envelopes self-describing with mandatory contextual AAD.** Because ciphertext persists across deploys, changing `"use PQ adapter B"` bricks existing data unless every cell header carries `(adapter_id, key_version)`, binds `(scope_id, entity, field_path)` as AEAD associated data (blocking cross-row cell-swap attacks), and retains previous openers while `kor-cutover` rekeys rows in constant memory.
4. **Keep `EnvelopeSeal`, `BlindIndex`, and `Sign` as separate adapter capabilities.** Deterministic blind-index tokens (`HMAC`/`BLAKE3` keyed PRF for O(1) `Customer::by_phone` over ciphertext) leak equality frequency and must remain an explicit per-field opt-in with separated keys.

## Ranked cuts and corrections by effect on application authors

1. **Amend `KOR-ADR-017` to elevate non-uniform adapter capabilities into budgeted, bootstrap-diagnosed local bridges (`StorePrefix + LocalResidual` and local field transforms).** Highest author impact: keeps business rules and `#[encrypted]` fields working identically across SQLite, SQLx, Postgres, and MongoDB without forcing developers to write unbatched client-side filter loops, while `Posture` gates and `ExaminationCap` prevent silent production table scans.
2. **Thread `Note` lineage automatically across `#[view(T)]`, container elements, and `#[prompt]` inputs.** Eliminates repeating `#[protected]` and contributor attributes across views, prevents silent metadata loss in downstream REST/MCP/CSV leaves, and restores static `app.build()` AI route checks on plain `String` fields without `Pii<T>`.
3. **Keep `GuardContributor` default-deny on external caller `Filter`, `Sort`, `Aggregate`, and `Cursor` for unpermitted `#[protected]` columns while supporting explicit `.filter("name", Rule)` refinements (`KOR-ADR-006`).** Prevents a 35-query prefix-probing leak on one-line `.rest()` / `.mcp()` publications while letting authors expose safe exact-match lookups in four lines.
4. **Enforce phase-separated `(&T, &Permit) -> Answer` initialization before author shaping, with zero post-hook masking passes and explicit non-`String` rules (`KOR-ADR-016`).** Guarantees `answer.phone = customer.phone.clone()` and `answer.phone = branch.reception.clone()` survive every downstream codec, drops hidden `omitted` bitsets in favor of `#[view]` and `Option<T>`, and prevents untyped `"[REDACTED]"` strings from corrupting numeric or date OpenAPI schemas.
5. **Redact `#[protected]` fields in macro-generated `fmt::Debug` by default (`KOR-ADR-001` / `M0` Case 16).** Stops accidental span and panic-log leaks with zero effect on ordinary Rust string manipulation or intentional `%customer.phone` logging.
6. **Replace `kor-classification` with purpose-scoped `kor-crypto` adapters and purge the remaining `KOR-ADR-003` artifacts (`#[linqr(skip)]` shadow warnings, `"PII locality"`, `"on a String"` narrowing).** Removes the last incentives to rebuild a central classification engine or shadow entity structs.
7. **Require external collaborators used in `map_answer` (`branch: &Branch`) to be declared rather than captured invisibly (`KOR-ADR-014`).** Gives `kor-stream` and HTTP validators an explicit owner for cross-entity invalidation, or forces honest `Cache-Control: no-store` semantics when an opaque single-entity closure is used.

## Single product decision to settle next

**Settle the three-tier capability resolution contract at `app.build()` (`NativeLeaf` -> `LocalBridge(cap)` -> `PostureGate`) across `KoR` and `linqr-store`.**

Deciding that every contributor note and query operator resolves through those three visible states (native pushdown when available, budgeted local meta-framework realization with bootstrap and `kor explain` facts when semantically equivalent, and `Posture`-gated warnings in `Development` or consent-able refusals in `Production` when unrealized) unifies how KoR handles missing database operators, encrypted-field queries, local dev keyrings, and late-arriving contributors under Laws 1, 2, 5, and 6.
