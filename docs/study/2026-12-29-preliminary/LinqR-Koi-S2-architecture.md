# What Koi and S² build on LinqR

*Architecture study · 29 December 2026 · [Reproduction and verification](#reproduction-and-verification)*

**LinqR gives a question an executable meaning. Koi and S² supply the facts that make its answer trustworthy.** They also decide what an answer is allowed to cause. I would start a meta-framework discussion at those two decisions.

Consider a service that is running but has stopped answering requests. S² can correctly report `status = up`. Koi can correctly report that its endpoint is `not_responding`. If another endpoint answers, Koi can simultaneously call the logical service ready. All three observations can be true. A shared framework that normalizes them into one `healthy` flag has thrown away the information needed to explain the incident.

There is a more promising thing to share. Both projects repeatedly connect a named source to a typed question, a caller, an observation mode and a promise about the result. The cost of getting that connection wrong is measurable. In the S² fixture fleet, asking for a second row changed which service came first.

## 1. What LinqR actually abstracts

LinqR takes a condition that would normally disappear into application control flow and gives it a representation. Rust still checks its types. The application can inspect, reuse, combine and sometimes prove things about the condition before opening a source.

```rust
// Illustrative Rust using Koi's EndpointRow, with LinqR's prelude in scope.
let available = EndpointRow::rule(|e| e.ready);
let how_many = available.count();
let now = endpoints.ask(&how_many)?;
```

There are three separate decisions here. The rule says which rows qualify. The question fixes what to return. Binding to a source determines how to get it. A count of ready endpoints and a count of distinct services with a ready endpoint are different questions even if today's data makes the numbers equal.

| Construct | What it fixes | Why the distinction matters |
| --- | --- | --- |
| [`Queryable`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/entity/row.rs#L138) | Field paths, types, keys and query access to a Rust value | A queryable value can be a borrowed observation or a packet carrying non-queryable bytes. |
| [`Rule<T>` and `Plan`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/ir/plan.rs#L146) | A rule is a predicate-mode plan. General plans retain stages in order. | A filter can test one object. Sorting and taking a page require a population. |
| [`Question<T, K>`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/question.rs#L13) | The detached logical input and terminal | Counting, testing existence and materializing rows impose different work on a source. |
| [`Permit`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/permit.rs#L201) | A mandatory row condition, permitted column uses and presentation rules | Removing a field from the output alone would still let a caller test it in a filter or sort. |
| [Source and execution](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/query/source.rs#L99) | How work starts and how results arrive | A slice can answer synchronously. An async source can wait for first poll. A live source needs explicit timing and state. |

Ordinary Rust closures run against field proxies and can be replayed during capture, so they need to be pure. The explicit `q!` macro offers another route into the logical model. The distinction between filter-before-take and take-before-filter survives capture. Enum ordering follows declaration order. Those details are observable behavior. [Architecture](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/ARCHITECTURE.md) · [Frontend parity](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/tests/frontend_parity.rs) · [Ordering tests](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/tests/semantic_order.rs#L19)

The layering explains why a network daemon and a media processor can use a query library without treating their work as database access. Core implements the logical model and reference evaluation. Storage lowers supported work to a [physical template](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/storage/linqr-store/src/plan/mod.rs#L458) with runtime bindings kept separate. Adapters implement engine-specific translation, streaming or input boundaries. The [conformance suite](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/storage/linqr-conformance/src/mutants.rs#L476) also checks that deliberately incorrect providers get caught.

### The most important API for a host

Text can pass through `linqr-codec` and structured input can arrive as a `WireQuery`. A decoded request still needs authority and a choice of answer. The [`Questions` trait](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/src/exec.rs#L15) makes that choice explicit.

| What the host compiles | What the caller gets | Example |
| --- | --- | --- |
| `permit.compile(&query)` | An authorized predicate | Should this packet pass? Does this service still qualify? |
| `permit.answers(limits).compile(&query)` | A bounded prepared answer | Show services, group them, or count them. |
| `permit.answers(AllOrError { max_rows }).compile(&query)` | A complete keyed selection within a budget, or an error | Establish a watch baseline or identify every proposed target. |

The same family can describe fields for a tool and check their actual uses during compilation. The execution path [applies the permit against the source](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/src/exec.rs#L942). The host authenticates, picks the source, decides which operations to offer and sets budgets. Cached syntax confers no permission.

**Complete means complete for the supplied, authorized population.** It cannot prove that an OS adapter observed every process or that every peer replied. A host can faithfully evaluate an incomplete observation. It must still describe that limitation.

### Rules have a second life in tests

Koi [proves](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/tests/verify_grants.rs#L13) that Pond service and endpoint visibility implies LAN scope and mDNS origin, then constructs a witness visible to an operator outside Pond. S² [proves](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/tests/verify_rules.rs#L7) that placement blockers and readiness are disjoint and materializes a boundary case for stability. Both use production predicates. LinqR's [verifier](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/verify/mod.rs#L1) returns `Unknown` outside the supported fragment or budget. These proofs cover relationships between predicates. They cannot certify the observations or the surrounding application.

## 2. Koi starts with published facts

Koi provides private service discovery, naming, routing and machine identity. Its queryable model is a running daemon's account of the network.

**How an offer becomes an answer**

1. An owner publishes offers. The [intent ledger](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/intent.rs#L295) maintains leases, generations, observations and derived rows. A passing check for a replaced generation cannot make the new endpoint ready.
2. [Readiness calculation](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/intent.rs#L1021) picks the latest unexpired evidence for the expected generation. No current evidence, a failed check and an unavailable owner mean different things. A service can be ready through one of several endpoints.
3. The [fact store](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/store.rs#L11) publishes immutable table snapshots with rows, coverage and revision. Twelve [typed tables](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi-wire/src/rows.rs) cover services, endpoints, evidence, offers, mDNS and DNS records, machines, links, knocks, UDP bindings, attention and saved views.
4. The [caller grant](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/grant.rs#L285) limits the source and rows by such facts as origin, network scope and owner. Pond can receive a redacted observer on an endpoint, cannot filter on it and does not see that operand in discovery. [Column decisions](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/grant.rs#L339)
5. [Query preparation](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/query.rs#L1052) runs LinqR over the snapshot and restores Koi's [value, coverage and revision](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi-wire/src/schema.rs#L94) envelope. Counting distinct services from endpoints explicitly gathers all authorized service identities before deduplication. Counting a page would undercount.

**The most revealing use is internal.** [Two standing rules](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/query.rs#L533) select HTTP/TCP probe targets and LAN-discoverable or mesh-HTTPS publication targets. An offer can enter either set, both or neither. The daemon routes edits to the interested workers. A separate [sustained failure tracker](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/intent.rs#L62) keeps an unrelated endpoint's arrival from confirming a failure. LinqR helps determine which work occurs even when nobody is typing a query.

Koi also gives three different meanings to “watch.”

- [Ordinary answer](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/query.rs#L1117) compares value and coverage. A new revision alone stays silent. Identical rows becoming stale deserve notification.
- [Keyed state](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/query.rs#L603) begins with a complete baseline. Subsequent edits compare permitted keys and presented values. A coverage change resets the baseline. The view has its own contiguous sequence because revisions also advance for other tables.
- [Operational occurrences](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/activity.rs#L15) have a separate bounded channel and explicit lag gaps. Two identical occurrences may both matter. Coalescing them would destroy evidence.

The [keyed watch test](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/tests/kernel_linqr.rs#L1390) makes this concrete. A workload scoped to `app` cannot see `apple`. It sees `app` and `app:child` together after coalescing. Changing only an unselected generation produces no visible change.

## 3. S² starts with a resource and a request

S² presents Windows, Linux and FreeBSD through a common vocabulary. An adapter supplies observations, often on demand. What the caller asks for can determine whether sampling starts at all.

I enumerated the compiled [catalog](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-spec/src/catalog.rs#L269) through its public API. Its **10 contexts contain 170 resource nodes**. Of those, 68 carry LinqR schemas, 44 declare watch contracts and 9 mark a keyed watch. There are 30 action bindings, 7 of which declare selection requirements. These counts overlap and describe declarations. A particular machine may lack the provider or permission.

That is an important limit on automatic generation. A [resource node](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-spec/src/catalog.rs#L20) can describe operations, effects, parameters, provider expectations, presentation and identity even without a row schema. Conversely, a type deriving `Queryable` says nothing about whether it should be remotely callable.

### Follow one service through the engine

| Request | What LinqR contributes | What S² adds |
| --- | --- | --- |
| `service.inventory where status=down` | A checked filter, ordering, projection or aggregate | Resolve a resource, authorize access, ask the OS, normalize the rows and attach evidence. |
| `watch service.inventory take 3` | A complete keyed selection, reconciliation and subscription routing | A sampler, cancellation and a limit of three delivered events. The baseline population can be larger. |
| `doctor` | Evaluate the named `SERVICE_NOT_CRASHED` rule as part of an audit | Decide what a crash means, report source gaps and explain how to inspect the affected service. |
| `service.inventory where status=down plan start` | Identify the complete authorized set of matching keys | Check verb, item policy, backend support and impact. Return previews for the selected identities. |
| The corresponding `do start` | Re-test the predicate on a fresh row at the item boundary | Recheck authority and identity, dispatch native operations and retain partial outcomes. |

The normal path goes through [command admission](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/lib.rs#L709), [runtime collection](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/context/runtime.rs#L30) and [permit-bound execution](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/context/mod.rs#L269). S² derives `crashed` from autostart, down status and an exit code that excludes both zero and the never-started case. [The rule](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-spec/src/context/runtime/model.rs#L160) can then be as small as `!self.crashed`. [Doctor](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/adapter/audit.rs#L385) gives the violation an operational explanation.

For shared inventories, [one sampler](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/watch/inventory.rs#L705) reconciles raw rows and routes candidate changes. Each [client](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/watch/inventory.rs#L524) compares its own presented values. The [watch parser](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/linq_parser/watch_parse.rs#L179) moves `take` out of the row query. A capability transition has a different order of operations. S² [derives a change first and filters the event afterward](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/transitions.rs#L416). Filtering out the old state too early can erase the transition the caller wanted.

The most consequential path is [selection for an action](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/select_exec.rs#L111). S² compiles a complete keyed selection and a separate authorized predicate from the same request. It validates identity and preflights the selection. For services it [rereads each target](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/select_exec/services.rs#L135), checks identity, executable path and elevation, and checks membership before the first step. A successful start can intentionally invalidate `status=down` before a following enable step. Reapplying that condition blindly would break the operation.

A complete selection **does not guarantee an atomic effect**. Service actions run sequentially. Some package operations use one transaction. [Bindings](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-spec/src/catalog/contracts.rs#L6) describe the strategy. [Failure tests](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/adapter/tests/selections.rs#L322) preserve earlier work and distinguish drift, revocation and unattempted items. A later execution selects again. A preview is no reservation of the targets.

### Two tests of how far the model travels

**Media.** [Audio and video packets](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-media/src/graph/packets.rs#L4) expose scalar metadata while carrying sample and pixel buffers outside the query schema. Koi tracks a failing probe over time. S² uses the same [`SustainedTracker`](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-media/src/graph/passes/duck.rs#L13) to recognize sustained microphone energy before reducing playback gain. The temporal rule transfers between domains. Audio processing, probe freshness and endpoint generations stay local.

**History.** With the optional history feature, S² uses [LinqR SQLite](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/history.rs#L300) to query retained samples under a fresh permit. A [parity test](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/history.rs#L493) compares selection, counts and grouping over the same fixture data in memory and SQLite. Repeated samples of a single process can contribute several rows. The population needs a name even when the query text stays identical.

## 4. How the projects actually connect

There are two separate relationships.

- Both hosts depend directly on LinqR. Koi uses the core, wire, codec, streams, filesystem and tracing integrations. S² also has optional SQLite history.
- S² additionally uses `koi-wire` as a client. Its [registration](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-fleet/src/koi/registration.rs#L181) publishes leased `s2-web` and `s2-mcp` offers and reports readiness tied to a generation. Its [Koi bridge](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-fleet/src/koi/mod.rs#L543) consumes Koi answers and checks coverage. An identity lookup asks for up to two matches so ambiguity remains detectable. Its [member transport](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-fleet/src/member.rs#L27) has separate relay permissions. A remote S² query still faces S² policy.

Importantly, the bridge constructs filters in [Koi's wire schema](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-fleet/src/koi/mod.rs#L8). Two applications can share a query engine without sharing the same schema release, authorization decision or in-memory plan. The provider does not need to know which application consumed a fact.

### Where their implementations converge and diverge

| Decision | Koi | S² |
| --- | --- | --- |
| How do tools learn what is possible? | [Register fact types](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/codec.rs#L13) against discovery permits and keep distinct shell catalogs. | [Bind a type to a resource](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-spec/src/catalog.rs#L143), then [narrow descriptions](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/codec.rs#L270) to the caller. |
| What restricts a read? | Table role, origin, network scope, owner and column use | Resource, verb, ring, read-only mode and [column use](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-spec/src/permits.rs#L25) |
| How large is a normal row page? | [64 default, 256 maximum](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/query.rs#L24) | [1,000 default, 5,000 maximum](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/lib.rs#L146) |
| What requires complete membership? | [Keyed watch, up to 2,048](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/query.rs#L608) | [Inventory watch, up to 5,000](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/watch/mod.rs#L41) and [action selection, up to 4,096](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-spec/src/catalog/contracts.rs#L6) |
| What can one machine say about the fleet? | [Mesh queries](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/surfaces/cli/federated.rs#L52) page each source at a stable revision and mark a partial answer stale. | [Fleet queries](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/fleet_exec.rs#L410) retain per-peer results, skips and failures. If every attempted source fails there is no global count. |

These numbers are host decisions. A library default for all five forms of delivery would hide different promises. Even the point where validation happens varies. The ordinary service read gets native rows before final field compilation. The service action path checks the predicate before collecting its inventory. That distinction affects cost and exposure to native work even if both reject the same forbidden filter.

## 5. An ordering bug across the fleet boundary

I ran this through `S2Engine::isolated_with_fleet` with the project's [fixture fleet](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/adapter/fixture_fleet.rs#L270). The peers returned three instances of `s2d` in state `up` and one `backupd` in state `down` before pagination. All peers replied. No live machine was queried.

```text
fleet/* global system.service.inventory orderby status take 1 select id,status
fleet/* global system.service.inventory orderby status take 2 select id,status
```

With a stable population and order, asking for two rows should preserve the first. **S² returned `s2d` for the first query and `backupd` first for the second.** I then took the peer replies for each run, preserved S²'s host tie-break and merged them with a prepared LinqR question for `ServiceRecord`. The typed merge returned `s2d` first in both cases.

| Ascending status | Peer candidates | Current global answer | Typed merge of those candidates |
| --- | --- | --- | --- |
| Take 1 | 3 up | up | up |
| Take 2 | 3 up, 1 down | down, up | up, up |
| No explicit take | 3 up, 1 down | down, up, up, up | up, up, up, down |

1. [`ServiceStatus`](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-spec/src/context/runtime/model.rs#L10) declares `up` before `down`. The typed peers order by that rank.
2. S² [requests a bounded prefix from each peer](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/fleet_exec.rs#L102). With `take 1`, the only peer with both statuses returns its up row. With `take 2`, down enters the candidate set.
3. The [coordinator](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-engine/src/fleet_exec.rs#L519) uses [`merge_responses`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/src/federated.rs#L34). It sees strings and sorts `down` before `up`. LinqR documents that this function lacks the schema to recover enum order.
4. [`PreparedAnswer::merge`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/src/exec.rs#L568) retains the type domain. Across ascending status, descending status and ascending ID, with limits 1, 2 and no explicit limit, five of nine answers differed. All three string-ID controls agreed.

This is an S² integration defect. Koi [also uses the schema-free merger](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/surfaces/cli/federated.rs#L116), but I did not reproduce a mismatched Koi field. Its service condition, for example, is a string. The choice is sound when presented order preserves the required order.

**Design implication.** Keep the type information needed by a later decision until that decision is finished. For fleet ordering, preserve the bound comparator or refuse an incompatible global sort. Test that a smaller ordered result is a prefix of a larger one on fixed data. The typed replay isolates this case. It does not settle mixed schema versions, missing peers, response budgets or identity checks. LinqR's [review queue example](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/examples/review_queue/src/federation.rs#L46) illustrates how a host checks the source, selection identity, epoch and completeness around a typed merge.

## 6. What I would take into the meta-framework discussion

The following is a design hypothesis. The projects already share the query engine. The next useful thing to share may be **how an application declares what someone can do with its facts**.

Take a new type named `Worker`. Deriving `Queryable` would already make `where busy` possible. It would leave several questions unanswered.

- **Source.** Are these registered workers, observed running processes or retained samples? What does an empty answer prove? Who supplies stable identity?
- **Authority.** Which caller may acquire that source, use a field in a predicate, see its value, keep watching or issue a command?
- **Time.** Does “watch busy workers” mean changes in the current count, workers entering or leaving, or every busy observation? Suppose A leaves as B enters. The count stays one, membership changes twice and the observation log may have many entries.
- **Effects.** If a caller asks to drain the selected workers, must every target be identified first? What invalidates a preview? What can a receipt honestly claim after the second target fails?

A framework could derive help, request schemas, adapters for CLI and tools, validation and consistency tests from those declarations. It would still need domain code to decide what “busy” means, how to observe it, how to drain a worker and how to verify the result. The [S² catalog](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/crates/s2-spec/src/catalog.rs#L143) is the stronger example of explicit declarations. Koi's [fact registrations](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/grant.rs#L326), [codec catalog](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/codec.rs#L32) and [dispatch list](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/crates/koi/src/kernel/query.rs#L51) show the same type-to-source association maintained in several places.

**A useful first design test** would be to describe one Koi fact table and one S² inventory using the same small set of declarations. Check whether a new caller surface can inherit permitted discovery, execution and visible changes without inheriting a daemon, a background poller or a mutation API. If the design forces either application to fake coverage, identity or availability, the abstraction is too broad.

The distinction I would keep open is what the author wants to define once. A rule, an addressable resource and a multi-step operation each invite a different framework.

## Reproduction and verification

The analysis used the local Git checkouts and offline Cargo builds. It did not use the older reviews in the conversation folder as a description of current execution.

| Checkout | Revision | Focused tests passed |
| --- | --- | ---: |
| [LinqR 0.4.0](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/Cargo.toml#L31) | `dev` · `5098737` | 99 |
| [Koi 2.3.3](https://github.com/sylin-org/koi/blob/b1a4757115b0161eaacf0bc5fcf7dba1b33eec0b/Cargo.toml#L11) | `dev` · `b1a47571` | 21 |
| [S² 0.6.1](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/Cargo.toml#L16) | `main` · `72686ff` | 66 |

Both host lockfiles resolve LinqR 0.4.0 from the registry. The S² default dependency set's cached LinqR package metadata points to the inspected LinqR commit. S² resolves [`koi-wire` 2.3.1](https://github.com/sylin-org/s2/blob/72686ff8efe197394e4e2ba540c43e4643598c10/Cargo.lock#L347) while the Koi workspace is 2.3.3. I found no changes under `crates/koi-wire/src` between those revisions.

**186 tests passed.** LinqR covered composition, frontend parity, reusable handles, order, wire validation, federation, keyed streams, baselines, sustained conditions and the review queue. Koi covered 15 kernel tests, 5 grant tests and one two-server loopback test. S² covered 43 selected engine tests, 5 rule proofs and examples, 5 fleet tests, 7 SQLite history tests and 6 media passes. The nine additional comparisons above are a separate experiment. I did not run complete workspaces, contact the lab or modify product code.

### Reproduce the comparison

The temporary crate ran from a child folder of the S² checkout's `target` directory with a copy of the S² lockfile, using the workspace build cache. The source below uses only fixtures. The field `equal` compares the actual projected rows, including IDs.

```toml
[workspace]
[package]
name = "linqr-s2-meaning"
version = "0.0.0"
edition = "2024"

[[bin]]
name = "meaning"
path = "main.rs"

[dependencies]
s2-engine = { path = "../../crates/s2-engine" }
s2-spec = { path = "../../crates/s2-spec" }
linqr = { version = "=0.4.0", features = ["verify"] }
linqr-wire = "=0.4.0"
serde_json = "1"
```

```rust
use linqr_wire::{Questions, WireResponse};
use s2_engine::{
    DEFAULT_WIRE_LIMITS, FixtureAdapter, FixtureFleetProvider, S2Engine, S2Response,
    parse_domain_query_str,
};
use s2_spec::{Catalog, ResourcePath, ServiceRecord, TrustRing, permits::permit_for_ring};
use std::sync::Arc;

fn main() {
    let engine =
        S2Engine::isolated_with_fleet(Arc::new(FixtureAdapter), Arc::new(FixtureFleetProvider));
    let domain = ResourcePath::SERVICE_INVENTORY;
    println!(
        "contexts={} resources={} schemas={} watches={} keyed={} bindings={} selection_bindings={}",
        Catalog::MODULES.len(),
        Catalog::nodes().count(),
        Catalog::nodes().filter(|n| n.schema.is_some()).count(),
        Catalog::nodes().filter(|n| n.watch.is_some()).count(),
        Catalog::nodes().filter(|n| n.keyed_watch()).count(),
        Catalog::bindings().count(),
        Catalog::bindings()
            .filter(|b| b.selection.is_some())
            .count()
    );
    let permit = permit_for_ring::<ServiceRecord>(domain, TrustRing::Local, &engine.policy());
    for order in ["status", "status desc", "id"] {
        for limit in ["", " take 1", " take 2"] {
            let clauses = format!("orderby {order}{limit} select id,status");
            let q = parse_domain_query_str(domain, &clauses).unwrap().wire_query;
            let prepared = permit.answers(DEFAULT_WIRE_LIMITS).compile(&q).unwrap();
            let cmd = format!("fleet/* global system.service.inventory {clauses}");
            let S2Response::FleetResult {
                mut results,
                failures,
                aggregation: Some(agg),
                ..
            } = engine.execute_str(&cmd).unwrap()
            else {
                panic!("no aggregate")
            };
            assert!(failures.is_empty());
            assert_eq!(results.len(), 3);
            results.sort_by(|a, b| a.host.cmp(&b.host));
            let mut replies = Vec::new();
            for r in results {
                let S2Response::QueryResult { rows, .. } = r.response else {
                    panic!("no rows")
                };
                replies.push(WireResponse::Rows(rows));
            }
            let WireResponse::Rows(typed) = prepared.merge(replies).unwrap() else {
                panic!("no merge")
            };
            println!(
                "{clauses}: global={} typed={} equal={}",
                serde_json::to_string(&agg.rows).unwrap(),
                serde_json::to_string(&typed).unwrap(),
                agg.rows == typed
            );
        }
    }
}
```
