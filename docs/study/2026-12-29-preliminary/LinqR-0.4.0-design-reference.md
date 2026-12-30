# LinqR · Design reference for future discussions

**Baseline** — LinqR 0.4.0, `dev`, commit `50987378027fc9f9a2c9c3369c6a391656bdfc83`, reviewed 29 December 2026. [Checkout](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/README.md) · [Vision](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/VISION.md) · [Architecture](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/ARCHITECTURE.md) · [API quicksheet](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/QUICKSHEET.md)

## Start here when we return

LinqR is a Rust query engine that makes application logic available as **typed, inspectable data**. A developer can express a condition once, test one object, combine it with another condition, select a population, ask a database, authorize an external question, route changes to subscribers or examine what would happen if the rule changed. Those uses share the same definition of what qualifies.

Three questions keep the design straight.

1. **What is being asked?** The entity describes the available facts. A rule classifies one row. A plan describes an ordered transformation of rows. A question adds the terminal that determines the kind of answer.
2. **Who may ask, and against what?** A binding brings together a compatible source, caller restrictions, available operations and limits. A host knows what its observations mean, whether acquisition is allowed and which populations are complete.
3. **When should the answer change?** A run produces an answer. A traversal owns its cursor. A subscription owns its comparison state. A source edit, a change to an authorized answer and an event occurrence are three different things.

The most useful analogy in the project's [vision](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/VISION.md#following-serdes-split) is Serde. A type can describe what it means independently of its encoding. LinqR lets an application describe a query independently of the mechanism that answers it. The stronger obligation for a query is that execution preserves order, errors, permissions and observable work wherever those matter.

**Where our discussion stopped.** Koi and S² demonstrate how much of an application can reuse this model. The next meta-framework idea had not yet been described. No architecture, API or repository change for that idea was agreed. The conclusions in the final section are working interpretations.

## 1. One example that exposes the distinctions

A team wants to know how many open tickets need an owner, which IDs they are and whether a proposed rule changes membership. The following example runs against the core crate.

```rust
use linqr::prelude::*;

#[derive(Queryable)]
struct Ticket {
    id: i64,
    open: bool,
    owner: Option<String>,
    points: i64,
}

fn main() -> Result<(), linqr::EvalError> {
    let mut tickets = vec![
        Ticket { id: 41, open: true, owner: None, points: 3 },
        Ticket { id: 42, open: true, owner: Some("Jo".into()), points: 8 },
        Ticket { id: 43, open: true, owner: None, points: 13 },
    ];

    let waiting = Ticket::rule(|t| t.open && t.owner.is_none());
    let count = waiting.count();
    let ids = waiting.order_by(|t| (t.points, t.id)).select(|t| t.id).all();
    let totals = waiting.aggregate(|t| (t.count(), t.points.sum()));

    assert!(waiting.matches(&tickets[0])?);
    assert_eq!(tickets.ask(&count)?, 2);
    assert_eq!(tickets.ask(&ids)?, [41, 43]);
    assert_eq!(tickets.ask(&totals)?, (2, 16));

    let proposed = Ticket::rule(|t| t.open && t.points >= 8);
    assert_eq!(tickets.ask(&proposed.count())?, 2);
    assert_eq!(proposed.except(&waiting).on(&tickets).select(|t| t.id).all()?, [42]);
    assert_eq!(waiting.except(&proposed).on(&tickets).select(|t| t.id).all()?, [41]);

    tickets[0].owner = Some("Jo".into());
    tickets[1].owner = None;
    assert_eq!(tickets.ask(&count)?, 2);
    assert_eq!(tickets.ask(&ids)?, [42, 43]);
    assert_eq!(tickets.ask(&totals)?, (2, 21));
    Ok(())
}
```

Two separate experiments produce the same membership swap. First the rule changes against fixed data. Then the data changes under a fixed rule. A dashboard watching only the count can remain silent in both cases. A reviewer watching membership needs the exit of 41 and entry of 42. Someone following workload needs the change from 16 to 21. A rule comparison can also ask whether a difference is *possible* without waiting for that data to exist.

A saved question carries meaning across executions. It caches no previous answer. [Rules, plans and questions](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/QUERY.md#rules-plans-and-questions) · [Rule comparison](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/verify/mod.rs#L260)

## 2. The model underneath the syntax

| Concept | Responsibility | Boundary worth remembering |
| --- | --- | --- |
| [`Queryable`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/entity/row.rs#L138) | Supplies the typed query surface, schema, column access and decoding machinery. | The application decides which real observations populate this type. |
| [`Rule<T>`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/ir/plan.rs#L146) | A `Plan<T, T, Predicate>` that can classify a single row. | A top ten depends on the other rows. It cannot classify one object in isolation. |
| [`Plan` and `LogicalPlan`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/ir/plan.rs#L731) | Retain the expression arena, stages, output expressions, cursor requirements and reduction. | Plans can share immutable structure. Extending one preserves the previous meaning. |
| [`Question<T, K>`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/question.rs#L13) | Combines logical input with a terminal such as count, aggregate or materialization. | The answer shape determines required work even when two questions use the same predicate. |
| [`LinqSource`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/query/source.rs#L99) and executors | Bind to a population and supply execution and delivery behavior. | The source determines immediate or deferred execution and supported operations. |
| [`Permit`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/permit.rs#L201) | Carries a mandatory row condition and rules for using and presenting columns. | Only the host can decide which authority applies. |
| [`Rows`, pages and monitors](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/QUERY.md#reading-rows-and-pages) | Deliver one run incrementally and describe its progress. | The pending operation, position and undelivered batch belong to the traversal. |
| [`KeyedView`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-stream/src/keyed.rs#L296) | Retains one subscription's visible state, identity and revision history needed for comparisons. | Two listeners over the same input can legitimately see different changes. |

### From Rust to an inspectable expression

- `#[derive(Queryable)]` generates a typed proxy. Rust checks field access and supported operators. Nested values contribute leaf paths. Optional parents produce nullable leaves. A suitable `id` supplies a default key. One to eight explicit `#[linqr(key)]` fields override it. Key declaration, actual uniqueness in a dataset and permission to reveal a key are separate facts.
- A [plain closure](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/capture/mod.rs#L1) runs against proxy values. LinqR can replay it to explore decisions and reduce the paths to expressions. Captures must be pure and terminating. Independent branches can make capture expensive. [`q!`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/QUERY.md#capture-a-predicate) lowers supported syntax in one pass. Both frontends target the same expression model, with different syntax and capture limits.
- A saved `Rule` freezes captured inputs. `T::value` names a calculation that is captured when used. Reuse a saved rule through `.test()` at the desired stage. A proxy or aggregate slot belongs to its original capture. A reusable plan can be composed, with field and parameter references remapped into its new context.
- [`PlanArena`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/ir/arena.rs) interns expressions. Bound parameter values remain distinct from the structure used for compilation. A caller can inspect field usage, compare predicates or derive a provider request without evaluating arbitrary Rust on a remote system.

The supported vocabulary includes primitive scalars, exact decimals, text, bytes, unit enums, UUIDs, dates, UTC timestamps, durations, fixed-size vectors, homogeneous arrays and transparent newtypes. `#[linqr(ignore)]` and `#[linqr(skip)]` exclude a field from the query model. A whole packet can still carry that field through a feed. Decoding from columns reconstructs its default. [Entity and value contracts](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/QUERY.md#declaring-entities)

## 3. What must survive execution

The portable contract covers which values come back, their order, which failures surface and when work can stop. A provider can reject a query that it cannot implement faithfully. That refusal is an observable result.

| Case | Meaning in LinqR | Why it matters |
| --- | --- | --- |
| `take(10)` followed by a filter | Inspect those ten and keep the matches. | Moving the filter earlier instead fills the page from a larger population. |
| `order_by(a).order_by(b)` | The later sort is primary, with the earlier order breaking ties. | Include a unique final tie-breaker for reproducible cross-provider pages. SQL can leave remaining ties unspecified. |
| Missing values | Two missing values compare equal. Ordered comparisons involving either missing operand are false. Missing values sort first ascending. | For an absent price, `!(price < 5)` is true and `price >= 5` is false. An optimizer must preserve the distinction. |
| `id > 0 && 10 / id > 1` | The first test can exclude zero before division. | Reverse the expressions and a zero row must raise an evaluation error. Predicate pushdown cannot erase that error. |
| Enum, text and time | Enums compare by declaration order. Text uses Unicode scalar order. `len()` counts UTF-8 bytes. `chars().count()` counts scalars. Timestamps represent UTC microseconds. | Display names, database collations and rounded timestamps can change the answer. |
| Arithmetic | Per-row operations are checked. Integer sums use widened accumulators and check the final range. Decimal division must be exact. Nonfinite floats are rejected. | `[i64::MAX, 1, -1]` sums to `i64::MAX`. Decimal `10 / 3` fails. Decimal and float sums retain stepwise checks. |
| Empty input | Count and sum give zero. Min, max and average give `None`. Both `every` and `none` are true on empty input. | A host must distinguish a successful empty read from failure to observe the population. |

[Query semantics](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/QUERY.md#missing-values-and-arithmetic) · [Predicate consumers](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/ARCHITECTURE.md#what-a-predicate-tells-its-consumers) · [Order tests](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/tests/semantic_order.rs) · [Project invariants](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/AGENTS.md)

### Terminal demand and cost

`exists` can stop at a qualifying row. `at_least(n)` can stop once it has enough evidence. A count usually needs every qualifying row. A projection may require ownership of selected values. A sort, group or earlier window can change when work can stop. A checked expression in the consumed projection can still fail under a count. Dropping unused output fields must preserve those checks.

A useful [native reader test](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/storage/linqr-store/tests/native_input.rs#L111) makes this measurable. Its five records include malformed title bytes. Under the first tenant's scope, the query checks for an open ticket with a trimmed title starting with “urgent.” Inspection opens no reader. Existence reads two candidate records. Counting reads five and finds two matches. Under another tenant's scope, the first malformed title becomes observable and evaluation fails. One portable rule produces different valid work under different terminals and scopes.

### Operations that are easy to conflate

- **Grouping and analytics.** `group_by` with a summary reduces partitions. Per-group order and windows select members within each group. `window_by` can keep rows and attach rank, lag, lead or an aggregate over a frame. Explicit-time stream windows have different inputs and state.
- **Relationships.** `Rel<A, B>` describes a relationship independently of the sources. Inner and left joins produce pairs. `with` and `without` test child existence and preserve qualifying parent occurrences. Each input has its own scope. `locally((left, right), max_rows)` explicitly permits bounded transfer for a cross-source join. The transfer budget counts input rows before pair expansion.
- **Traversal and pagination.** `.rows()`, `.pull(n)` and `.pages(n)` retain one traversal. `.seek_after(cursor, n)` creates a resumable question over a total order. It can need keys absent from the display. A cursor is reversible, and a new page is a new read. Stable keys alone do not freeze a changing source.
- **Run and observation.** A detached terminal builds a question. A synchronous bound terminal returns a result. Async work starts on first poll. Dropping a pending wait leaves the traversal able to resume. Dropping the active traversal ends local delivery and reports cancellation. Remote cleanup depends on the adapter. `Monitor`, `Observe` and `linqr-tracing` describe one run. Requesting an exact total with `.with_total()` can add work before the first item.

[Composition and terminal demand](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/adr/0050-terminal-demand.md) · [Analytic windows and joins](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/QUERY.md#row-preserving-analytic-windows) · [Cross-source joins](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/ARCHITECTURE.md#federated-joins) · [Cursor and traversal semantics](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/QUERY.md#order-windows-and-keyset-pagination)

## 4. Business decisions, authority and proof

**Policy asks whether a row meets domain requirements.** `#[rules]` can collect named `#[must]` and `#[should]` checks, their documentation and severity into `Policy<T>`. `passing()` and `failing()` use required checks. A warning can appear in an audit without making the row fail validation. Validation, batch validation, triage and explanations have different outputs. A saved audit selects possible violations at the source, then explains individual checks. Evaluation errors remain distinguishable from an ordinary violation.

**A permit asks what this caller may do.** `source.query(rule.test())` is a caller stage. `source.under(&rule)` seals a mandatory scope ahead of the caller's stages. The host keeps the unrestricted handle private. `Permit::from(rule)` imposes rows only. A guard adds column checks. Repeated grants intersect and an additional source restriction continues to apply at execution.

- [Column uses](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/ir/plan.rs#L18) distinguish filter, sort including grouping and partition keys, projection including measure output, cursor and explanation. A field omitted from the result can still affect the answer.
- Default `Guard::new()` requires grants. `Guard::allow_unclassified()` deliberately relaxes the treatment of unclassified fields. A `Veil` formats presented values. The original typed Rust value remains intact. The host must use the guarded presentation path for external results.
- A caller who sees a mask might infer the underlying value through a predicate, sorting, grouping, a cursor or a diagnosis. Check each use. Masked cursor keys are refused. Audit explanations can require fields even when an earlier rule already establishes failure.
- A reviewed question can carry its permit into a later binding. Authentication, revocation, selection of the current grant and cancellation of outstanding work still require host decisions.

**Verification asks what can be true of a predicate.** Use implication, disjointness, equivalence, satisfiability and rule-set audits. A witness can be materialized into an example row. This analysis can run before any data source opens. It covers a bounded fragment including Boolean logic, comparisons, set membership, supported text prefixes and suffixes, null checks and relationships between fields. Arithmetic, unsupported text operations or exhausted budgets can yield `Unknown`. Even the absence of a materialized witness cannot distinguish `Unknown` from an unsatisfiable condition. Check the verdict.

[Policy and grants](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/QUERY.md#domain-rules-permit-guards-and-standing-query-routing) · [Result boundaries](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/adr/0053-expression-and-result-boundaries.md) · [Verifier scope](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/verify/mod.rs#L1)

## 5. How a host accepts an external question

```text
Rust proxies or q!  →  typed rule, plan or question
Text                →  codec + entity catalog  →  WireQuery + host clauses
Structured input    →  wire validation         →  WireQuery
                                                   ↓
                           host-selected permit and delivery budget
                                                   ↓
                          checked question + actual source restrictions
                                                   ↓
                             execute → present → encode → deliver
```

A host can use the permitted question family to describe fields, usages and tool schemas for discovery and to compile what the caller actually submits. JSON and text can share that compiler. The wire grammar covers a supported subset of the typed API. The host chooses available entities and explicitly handles custom clauses or rejects them with `ClauseBag::reject_unhandled`.

| Family | Compiled meaning | Example |
| --- | --- | --- |
| `permit.compile(&request)` | `AuthorizedRule` for a predicate-only request | Test one observed packet or recheck a selected entity. |
| `permit.answers(limits).compile(&request)` | `PreparedAnswer` with a host-chosen budget | Rows, page, count, existence, summary or groups. |
| `permit.answers(AllOrError { max_rows }).compile(&request)` | `KeyedSelection` for complete authorized membership | Establish a subscription baseline. Excess matches fail the entire read. |

The keyed family has stricter shape and identity requirements. Ordering is an explicit opt-in. Host-specified key columns can keep identity separate from displayed fields. A page is insufficient evidence for complete membership. A successful complete selection covers the population the source supplied. The host must still establish whether a sensor, collector or fleet was available and complete.

`HotCodecCache` caches decoded syntax. Rebuild permission-dependent catalogs and rotate their epoch as grants change. Compile cached commands under current authority. Presented answers can be encoded as JSON, NDJSON, CBOR, SSE or schema-backed Protobuf rows where supported. A transport protocol, an authenticated session and an application command remain host responsibilities.

[Compiler and discovery](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/src/exec.rs#L15) · [Wire shapes and limits](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/README.md#pick-the-answer-the-caller-needs) · [Text and formats](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-codec/README.md)

## 6. What it means to follow an answer

For the ticket swap in section 1, counting matching arrivals, counting currently waiting tickets and counting distinct tickets ever seen are different questions. Even if they happen to return the same number at startup, they need different evidence and state.

| Observation | Mechanism | Meaning of a new input |
| --- | --- | --- |
| Progress | `Monitor` / `Observe` | Work in one run advanced, finished, failed or was cancelled. |
| Arrivals | `Feed::new` / `Feed::replay` | Each accepted delivery is an occurrence. Identical payloads can be distinct arrivals. |
| Running answer | `feed.running().ask(&question)` | Update a fold over the accepted prefix. A later closure does not retract an earlier arrival automatically. |
| Current answer | `source.follow(signals).ask(&question)` | Read initially, then refresh on signals. Suppress consecutive equal answers. Ordering can affect list equality. |
| Membership | `changes(capacity)` / `KeyedView` | Retain visible values by key. Emit a baseline and then net exits, entries and modifications. |
| One edit | `Delta::matching` or `selection.change` | Compare the whole matching row or the permitted key and presented values, respectively. |
| Many standing rules | `Router<T>` | Route one arrival or before/after pair to interested subscriptions. The caller still decides what to present. |
| Event-time count | `feed.window(duration, capacity)` | Count matching arrivals in `(tick − duration, tick]`. A tick can expire old events without a new arrival. |
| Sustained condition | `SustainedTracker` | Fire once at the first qualifying tick per episode. A nonmatch resets it. Silence alone leaves it active. Explicit absence can reset it. |
| Latest state | `with_signal`, `with_latest`, `SignalLatch` | Attach the most recent available control value to a primary item. The primary need not wait for a fresh signal. |
| Incident history | `PreRoll` / `PreRollTracker` | Buffer a bounded lead-in, emit it with a trigger and retain a post-trigger interval. Repeated triggers can extend the episode. |
| Retained samples | SQLite history | Repeated observations remain separate rows. Retention counts rows in insertion order, including across batches. |

An arrival feed supports sequential filtering, projection, row windows and reductions. It refuses unsupported global sorting, grouping, distinct and joins before polling upstream. A scalar follow reads on each signal. A keyed follow can coalesce invalidations while a read is pending. Neither behavior reconstructs every event that happened between reads. Time-based operations use explicit input times and ticks for replay, with limits and errors for invalid input sequences.

### The protocol for a changing collection

1. Compile one authorized selection. Pair it with a stable logical source ID and a host-controlled policy epoch. Recompiling identical text gives a new selection identity.
2. Establish a complete, consistent baseline within capacity. A wire `KeyedAnswer` carries selection identity into `.snapshot(source, epoch, revision)`. A host constructing a snapshot manually takes responsibility for the assertion of completeness.
3. Supply another complete answer through `refresh`, or advance with the **next** ordered change-data-capture (CDC) revision. A full answer establishes that absent keys have left. An edit batch says nothing about untouched keys. Group edits by revision. A known empty revision can advance silently.
4. Compare permitted, presented values. Hidden edits can advance internal state without a delivery. Within a batch, cancelling edits disappear and key moves yield exits and entries. Exact output order is defined separately for the baseline and the incremental batches.
5. Reject duplicate keys and capacity violations. A log gap causes `HistoryLost`. Recover from an adequate complete baseline for the same binding, respecting the revision floor. An identity mismatch requires discarding the old view and its consumer map. Revocation also requires the host to stop stale work from reaching a recipient.

[Router](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/router.rs#L1) uses eligible equality, range, set, nullness and prefix conditions to narrow candidates before exact checks. Fallible or unindexable rules may need broader evaluation. `route_cdc` classifies whole-row changes. `route_pair` lets a projected listener decide its own visible equality. The router supplies no durable event log.

The project explicitly investigated whether the library should choose snapshots or CDC automatically. Its [host policy study](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/VERIFICATION.md#host-policy-m64) found that simple size heuristics missed acquisition costs. The host chooses the read before acquiring it. Both paths can share a single reconciliation state per subscription.

[Stream contracts](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-stream/README.md) · [Keyed continuation](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-stream/README.md#continuing-a-change-log-with-a-complete-answer) · [Revocation and restart example](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/examples/review_queue/src/delivery.rs#L90)

## 7. Execution architecture and provider boundaries

| Layer | Owns | Concrete examples |
| --- | --- | --- |
| `core/` | Typed schema and expressions, capture, logical plans, reference evaluation, execution contracts, rules, permits, proof and routing. | `linqr`, `linqr-macros`, test entities in `linqr-fixture`. |
| `storage/` | Lowering, demand, binding, driver shells, compilation, caching and conformance. | `linqr-store`, `linqr-store-macros`, `linqr-conformance`. |
| `adapters/` | Native representation, capabilities, refusal reasons and integration with external systems. | Databases, feeds, files, codecs, wire input, policy bridges and tracing. |
| `integration/` | Tests and benchmarks spanning layers. | Cross-provider randomized pipelines and deliberate disagreement cases. |

The [core manifest](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/Cargo.toml#L25) defaults to `policy` and `guard`. `verify` and `router` are opt-in. `full` combines all four. Optional external type bridges are separate. The default core's only normal dependency is its procedural macro crate. It needs no database, serialization framework or async runtime. A stream or boundary adapter can use core directly.

### Data movement is part of the design

A logical plan carries typed meaning. Storage [lowers it](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/storage/linqr-store/src/plan/mod.rs#L458) into a `PhysicalTemplate` containing structure and parameter kinds. Runtime values and relation names are supplied separately. [`ArtifactCache`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/storage/linqr-store/src/cache.rs#L78) can reuse compiled shape across bindings. The cache contains no authority to reuse another caller's values or results.

A database can execute a whole supported request. A native reader can instead expose candidates and lend only the fields the shared evaluator needs while a buffer or read guard is alive. The latter is a deliberate execution contract, with local work and access paths that can be explained. A logical limit concerns qualifying rows at that stage. Stopping a raw scan after the same number of candidates would often be wrong.

| Family | Providers and practical differences |
| --- | --- |
| SQL | Managed SQLite supports worker and blocking handles. SQLx can use SQLite and PostgreSQL pools or transactions, with optional PostgreSQL vector support. Registered functions and available operators differ by connection mode. |
| Documents | JsonDoc evaluates document pipelines in process. MongoDB has separate sync and async drivers. The stored representations and refusal cases matter. |
| Columnar | Arrow and Parquet can prune columns. Parquet can skip row groups when statistics prove exclusion under the logical comparison. |
| Key-value | redb can resolve bound keys to point, multi-point, range or full reads. |
| Vector | Qdrant uses explicit capability and filter checks. Exact search is the default. Approximate search is opt-in. Residual filters or tie-breakers can change the exact access strategy. |
| Other integrations | `linqr-fs` handles directory membership and signals. Cedar and Garde bridges connect supported authorization expressions and validation policies. Tracing observes runs. |

[Provider matrix](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/PROVIDERS.md#conformance-matrix) · [Native execution](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/ARCHITECTURE.md#native-access-and-local-work) · [Adapter guide](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/ADAPTERS.md)

A storage failure has four broad meanings. `Unsupported` means the provider cannot preserve an operation. `Value` means a requested value cannot be represented. `Eval` is failure evaluating the query. `Engine` includes driver problems or invalid stored data. The adapter supplies the specific cause. Explicit refusal keeps callers from silently accepting weaker semantics.

The [0.4.0 changes](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/CHANGELOG.md#040) tightened managed schema compatibility, key evidence, snapshot identity, ordering and capability verification. SQLite history can opt into additive trailing nullable fields. Repeated history keys do not establish a unique seek order. [Replacement helpers](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/PROVIDERS.md#replacing-a-dataset) prevalidate values but publication guarantees vary. MongoDB and Qdrant can expose partial replacement after a remote failure. Applications own entity lifecycle, recovery and transaction choices.

## 8. Two different operations called federation

**Joining sources** transfers bounded inputs to an explicitly local relationship operation. Each side enforces its own scope. Composite matches keep the actual key pairs together. Pushing a key filter into a windowed child read can change which children survive. [Join execution](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/ARCHITECTURE.md#federated-joins)

**Merging answers** combines independently executed parts of one distributed question. The host is responsible for expected peers, authenticated replies, grant freshness, selection identity, duplicate or missing shards, adequate candidates and deterministic source order. The merge operation alone cannot recover discarded candidates or prove that a remote result was authorized.

- [`PreparedAnswer::merge`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/src/exec.rs#L565) carries the entity schema and compiled global window. It can interpret enum ranks, decimal domains, numeric bounds and empty sums. Supply all required sort keys in the authorized inputs.
- [`federated::merge_responses`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/src/federated.rs#L34) knows the presented JSON and explicit window. It treats strings lexically and has no schema-derived order or default limit. Use it only when the representation preserves the intended comparison and reduction.
- Count, existence and supported additive or extremal measures can be combined under their contracts. A global average cannot be obtained from bare local averages. Local top groups can discard a global winner. The merger rejects incompatible shapes such as distinct, cursor pages and per-group windows.

A concrete counterexample came from S² 0.6.1. Typed peers ordered service status by declaration, placing `up` before `down`. The global JSON merge ordered the labels alphabetically. Four one-row pages omitted the only down service. This was a host integration defect at the reviewed revision. The [specialist handoff](S2-0.6.1-specialist-review.md) records the evidence. Recheck the host before assuming the defect remains open.

## 9. What the two applications teach us

These are observations from Koi 2.3.3 at `b1a47571` and S² 0.6.1 at `72686ff`, both using LinqR 0.4.0. The [cross-project study](LinqR-Koi-S2-architecture.md) contains the longer traces.

| Question | Koi | S² |
| --- | --- | --- |
| Where do rows come from? | The [intent ledger](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/intent.rs#L1021) interprets offers, owner coverage, generations and expiring evidence, then publishes revisioned facts. | Platform adapters supply observations, often on demand. A [resource catalog](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-spec/src/catalog.rs#L20) adds paths, operations, watch contracts, providers and policy. Only some resources have row schemas. |
| Who may ask? | [Caller grants](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/grant.rs#L285) translate role, origin, scope, owner and column use into permitted questions. | Command admission checks the verb and resource. [Ring grants](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-spec/src/permits.rs#L25) restrict fields for the caller. |
| What counts as change? | [Ordinary watches](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/query.rs#L1117) compare value and coverage. [Keyed watches](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/query.rs#L603) reconcile visible rows. A separate occurrence channel preserves events and reports lag. | [Shared inventory sampling](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/watch/inventory.rs#L705) routes edits to [per-client projections](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/watch/inventory.rs#L536). Semantic transition events are derived before filtering. |
| What does a match cause? | [Standing offer rules](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/query.rs#L533) determine probe and publication demand for internal workers. | [Selection](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/select_exec.rs#L111) supplies complete candidate keys. The [service executor](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/select_exec/services.rs#L135) checks fresh identity, authority and eligibility and records actual outcomes. |
| What can be proven? | [Grant tests](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/tests/verify_grants.rs#L13) prove containment and construct witnesses for scope differences. | [Rule tests](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/tests/verify_rules.rs#L7) prove placement conditions disjoint and supply examples at the stability boundary. |

Three observations are particularly worth carrying forward.

1. **Shared mechanics can cross very different domains.** Koi [tracks persistent probe failure](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/intent.rs#L62). S² [tracks sustained microphone levels](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-media/src/graph/passes/duck.rs#L13) before adjusting playback volume. Both use `SustainedTracker`. S² [keeps packet buffers outside the schema](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-media/src/graph/packets.rs#L4). LinqR needs the values the predicate reads, while the application retains the payload.
2. **A common query language leaves room for different truths.** An S² service can be running while a Koi endpoint does not respond. A second healthy endpoint can keep the logical Koi service ready. The domains observe different things. S² also [registers offers](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-fleet/src/koi/registration.rs#L181) and [reads Koi evidence](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-fleet/src/koi/mod.rs#L543) through `koi-wire`. Sharing LinqR creates no shared trust or automatic identity mapping.
3. **Selection alone cannot authorize or guarantee an effect.** A preview can go stale. A service start may intentionally change the predicate before the subsequent enable step. A complete set can still be processed sequentially and only partially succeed. The host owns policy changes, revalidation, native actions and receipts.

## 10. Evidence, limits and resumption notes

### How to check a claim

- Start with [the working syntax](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/QUICKSHEET.md) and [compatibility notes](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/COMPATIBILITY.md). Earlier roadmap entries and decisions preserve superseded terminology. The 0.3.2 tag did not reach the registry. Its hardening work was included in 0.4.0.
- For architectural intent, read [vision and non-goals](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/VISION.md#principles), [questions, bindings and runs](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/adr/0046-question-binding-run.md), [terminal demand](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/adr/0050-terminal-demand.md) and [composing questions](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/adr/0051-composing-questions.md). Check implementation and tests before treating an aspiration as a guarantee.
- For examples, use [tickets](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/examples/tickets/src/main.rs) for progressive adoption, [eligibility](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/examples/eligibility/README.md) for a policy across intake, feed and database, [artifact watch](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/examples/artifact_watch/README.md) for fan-out, [disk monitor](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/examples/disk_monitor/README.md) for live observations and [review queue](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/examples/review_queue/README.md) for authorization, revision and delivery.
- For a new provider, compare each claimed capability with the reference evaluator. [Conformance](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/storage/linqr-conformance/src/mutants.rs#L476) uses deliberately incorrect implementations to check the tests themselves. [Randomized cross-provider tests](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/integration/tests/algebra.rs) compare operations and error behavior. Distinct connection modes can have distinct capabilities.

**Verification record.** The initial study ran 99 focused LinqR tests across core behavior, wire validation and federation, keyed state, sustained conditions and the review queue. During this capture an additional 72 passed on the same revision, comprising 12 core documentation tests, 4 native input tests, 17 window, signal and pre-roll tests and 39 wire tests. The Rust example in this document also passed as a separate documentation test. These checks did not exercise every provider, live database or platform.

**Current limits.** The project calls the period before 1.0 Prelude. Pin the version when revisiting APIs. The [roadmap](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/ROADMAP.md#path-to-100) records work on richer proofs of unique order, early delivery, capture costs, large inputs and live-provider coverage. It also records reasons to keep adaptive acquisition with the host. Adapter support is a capability-by-capability claim.

### Working interpretation for the next discussion

LinqR's reusable contribution is an executable definition of the question, together with machinery for checking its use, observing an answer and comparing alternatives. It can give a small application a single typed filter. More machinery becomes relevant only as the application introduces another source, caller, time horizon or delivery requirement.

For a future design, I would first ask what the author wants to declare once. A domain rule, a queryable resource and an operation with consequences carry different obligations. Before proposing new types, try the following cases against the idea.

- An item leaves as another enters and the count stays constant.
- A field is hidden but a filter, sort or cursor could disclose it.
- A source goes silent. The last trustworthy state differs from a successful empty observation.
- A complete page of results is only part of the population.
- A new limit changes the first item even though the input is unchanged.
- Authorization or identity changes between planning and delivery.
- A successful first step invalidates the condition that selected its target.

These cases help locate which component has the facts to make each decision. They are discussion prompts. The user's next concept remains open.
