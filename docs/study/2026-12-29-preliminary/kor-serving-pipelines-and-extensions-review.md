# How far should a one-line publication take you?

[Study index](README.md) · [Review brief](kor-serving-pipelines-and-extensions-prompt.md) · [Colleague's analysis](kor-serving-business-capabilities-review.md#follow-up-notes-one-liner-roi-custom-method-extensions-and-accept-pipelines) · [Original proposal](../serving.md)

## Verdict

**Keep the one-line resource. Give it two independent ways to grow.** The application can offer another operation, or a consumer can ask for another representation of an existing answer. The test is whether the change lets someone learn or do something new. Downloading the current page as CSV may be another representation. Downloading every contact, learning an SLA deadline or submitting five thousand changes each requires a decision the choice of CSV cannot make.

Cut automatic import from a codec, inference of effects from method receivers, arbitrary replacement of result batches and automatic caching of personalized answers. Keep a published question, a permitted answer and explicit commands. Let Web and MCP consume those decisions independently.

**A protected field is still writable.** The [sixth-law amendment](../../architecture/developer-sovereignty.md#adr-003-is-deprecated) retires ADR-003. A hint guides automatic presentation. Reading the source, assigning a value, publishing an answer and letting an external caller submit a change are separate decisions. [The masking example](#a-protected-field-can-have-a-custom-value) illustrates the boundary.

### The smallest author experience I would defend

These are design sketches. The application has already registered its domain and selected a host. The shared task list has an established member grant. Without one, publishing it grants no access.

```rust
app.manage::<Todo>().rest();
```

I originally preferred `.web().restful()` because Web and MCP are peers. The follow-up gives me a better test. Removing `.web()` from the ordinary declaration loses no choice the author made. I would use `.rest()` there. **Web earns a place when it owns a local decision.** For example, this application offers a CSV representation on the web while its MCP tools keep their ordinary output.

```rust
app.publish("triage", Ticket::rule(|t| t.needs_attention()))
    .select::<AttentionItem>()
    .allow_read([Role::Supervisor, Role::Auditor])
    .action(assign::op, Role::Supervisor)
    .web(|web| web.restful().format(Csv))
    .mcp();
```

An auditor can consult the same queue. The supervisor can request assignment. Neither gets general ticket editing. Adding a followable queue would warrant a completeness choice such as `.follow(AllOrError { max_rows: 500 })`. A 20-row ranking promises something different. MCP alone needs no Web dependency.

A team that accepts contact submissions has made a separate business decision.

```rust
app.action(import_contacts::op)
    .allow(Role::Staff)
    .web(|web| web.restful().input(Csv));
```

The command owns create versus update, duplicate handling, preview and the unit of commitment. An application that only exports CSV never gets this operation. A blind intake can offer it without granting a single contact read. If a conventional, all-or-nothing creation command suffices, the framework can supply one. The author still chooses to offer it.

**Where the one-liner pays off.** Adding a business condition changes one rule. Adding a format changes one delivery choice. Adding a target-specific action leaves list, lookup and pagination intact. A developer should be able to remove Web entirely while retaining the rule, headless saves and authorized MCP operations. Lines of generated Rust, compile time and tokens saved remain unmeasured. Count the files, decisions and repairs needed for each change under equal guarantees.

## What Koan already teaches us

At Koan `c7dd101a8e`, [ArticlesController](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Mcp/Koan.Mcp.Verbs.Tests/Forum.cs#L356) adds words and retitle beside inherited operations. Its author still supplies lookup and missing-row behavior. A [route tool](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Mcp/CustomTools/RouteToolInvoker.cs#L112) runs the application pipeline. An [entity verb](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Mcp/Execution/EndpointToolExecutor.cs#L482) starts with admission and narrows it. The [ledger tests](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Mcp/Koan.Mcp.Verbs.Tests/DomainVerbEntityGateSpec.cs#L18) exercise each gate denying a caller the other would admit. Preserve that intersection. The [write classifier](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Endpoints/EntityWriteSurface.cs#L53) recognizes known inherited actions and transitions. An arbitrary custom method does not carry that knowledge.

Koan's [enricher](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Transformers/IEntityEnricher.cs#L5) and [transformer](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Transformers/IEntityTransformer.cs#L5) support convenient customization. The [output filter](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Transformers/EntityOutputTransformFilter.cs#L49) negotiates over an existing result. Earlier, [EmitDecision.Project](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Hooks/EmitDecision.cs#L17) can defer a mapping over verified source rows. [Read evidence](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Endpoints/EndpointReadProof.cs#L50) applies specifically to counterpart predicates. These checks answer which rows were selected. They cannot establish what an arbitrary mapper computes or make a late selection reduce database reads.

## Custom methods and the limits of inference

Two accepted signatures from the compiler check below illustrate the problem.

```rust
pub fn words(&self) -> usize { self.title.split_whitespace().count() }

pub fn counted(&self) -> usize {
    self.visits.set(self.visits.get() + 1);
    self.words()
}
```

Both coerce to `fn(&Article) -> usize`. The second changes a `Cell<u64>`. Even the first reveals information about a title. A caller allowed to see an ID might have no right to know the length of the hidden title. Rust specifies [interior mutability](https://doc.rust-lang.org/std/cell/index.html) and [function item identity](https://doc.rust-lang.org/reference/types/function-item.html). MCP describes [tool annotations as hints](https://modelcontextprotocol.io/specification/2025-11-25/schema#toolannotations).

| Author's addition | Smallest defensible interpretation |
| --- | --- |
| `.read_item("words", ArticleSummary::words)` | Opt into a read contract. Supply an admitted, releasable summary. If the calculation needs hidden input, authorize the derived answer independently or omit it. Do not infer purity from the borrow. |
| `async fn availability(&self) -> Result<Status>` | Fallibility and scheduling say nothing about external effects. A collaborator needs its own scoped access and failure behavior. Keep opaque work out of automatic preview, caching and safe GET classification until the operation's contract supports them. |
| `.filter("by-tag", Article::by_tag)` returning `Rule<Article>` | A named refinement can narrow membership. Check caller-controlled field uses and values. A sort is separate. An arbitrary function that constructs a rule still has an opaque body. |
| `fn retitle(&mut self, title: String)` | Exclusive access permits mutation. It proves neither a write nor persistence. A managed command supplies the write boundary. A plain method remains useful inside it. |
| `assign(ticket: &mut Ticket, agent: &Agent) -> Result<Receipt>` | Bind the target through the published population. Authorize the agent separately, stabilize decision reads and enforce final capacity in business scope. The command returns a permitted outcome even if the ticket leaves the queue. |
| `close_shift`, import or another population operation | Give it its own command and grant. An item ID, edit permission or permission to browse every affected row is unnecessary. The command must protect the whole affected set. |

For `assign`, the resource ceiling, action grant, current membership and target-specific restrictions all hold at execution. An additional gate can only narrow. Seeing a button means one may request an action. It cannot promise free capacity or disclose why another agent is unavailable. Preview is useful only when separately permitted and effects can be contained. Recheck on apply. A revocation after commit can limit the reply but cannot undo the commit.

**Read-only storage has three moments.** A statically read-only binding can exclude a managed write at compile time. A required command on a known incompatible route should fail composition with its name and missing guarantee. If a live route loses write capability, keep supported reads, deny affected calls at the authoritative write boundary and withdraw the operation from fresh REST descriptions, `/_kor/client.mjs` and MCP discovery. `kor explain` should distinguish configured, currently available and caller-permitted. A cached client may still call. A multi-store command depends on the actual roles of its stores. A read-only reference store might still satisfy a read if the required consistency is possible.

**Keep `assign::op` provisional.** It can name the same managed operation as `assign::call` without inventing a second dispatcher. Do not freeze a universal receipt type. A typed outcome, even a simple acknowledgement, can be enough. If the author already declares a suitable output, use it.

**Compiler evidence.** Small standalone snippets passed `rustc --edition=2024 --crate-type=lib --emit=metadata` on 1.89.0 and 1.100.1. They included both methods above, an async shared-borrow method, a mutable receiver, the two-entity function and a same-named sibling module exposing `assign::op`. Adding `Article::retitle::op` for an ordinary inherent method failed with E0223 on both. The sibling-module convention for a free function does not transfer automatically to a method. These checks used plain Rust. No KoR macro, runtime or managed effect was tested.

## Who should know what?

| Owner | Responsibility and limit |
| --- | --- |
| Application and `kor-core` | Bind the named question, answer contract, grant references and associated operations once. A binding is useful because the same ticket can appear in several queues with different actions. Keep protocol names, codec registries, status codes and an extensible pipeline interpreter out of core. |
| LinqR, Data and scope contributors | Seal scope, check uses, plan the question and enforce persistence, invariants and current authority with the relevant owner. A read permit never grants a write. |
| `kor-web` | Own routes, HTTP negotiation, validators, client and OpenAPI projection. Keep PDF responses, redirects and Axum handlers here. Give a bound handler only an admitted result. A free-form route must establish its own authority and has no automatic MCP, preview or parity claim. |
| `kor-mcp` | Choose tools, resources, hints and compact forms from the same admitted operations, with its own release restrictions. Recheck direct calls independently of discovery. |
| Format contributors | Encode released values or parse bounded input with source positions. CSV and Markdown handle escaping. Calendars require meaningful dates and identity. Parquet requires a schema and suitable delivery budget. None chooses grants, runs a query or implies an import. |

The [fifth law](../../../VISION.md#architectural-sufficiency-in-practice) justifies sharing the connection between a question and its actions. It gives little reason to add a second query engine, effect inference system or common HTTP-shaped execution service.

## A protected field can have a custom value

Suppose `Contact.phone` is protected. A partner's web contract includes a `phone` slot, and the application wants to put “Contact the office” there. An application author should be able to write ordinary Rust in their representation code.

```rust
answer.phone = "Contact the office".into();
```

KoR can tell the author that the source is protected and leave it unread. The application can populate the destination directly. The default mask must not run again and erase this choice. JSON, CSV and MCP can render that value wherever the application publishes the same answer. An audience whose contract omits the field need not learn that it exists.

| Developer intent | What KoR should do |
| --- | --- |
| Supply a fixed replacement or compute one from values the application already has | Accept it in the output field. Require no access to the original, mask registry, exemption attribute or special permission to supply a literal. |
| Show a custom mask such as the last four digits | The application can use its ordinary `String` directly and supply the result. If it deliberately returns the original for this audience, the serializer respects that choice too. |
| Deliberately replace the stored phone with another value, including a mask | Write `contact.phone = replacement;` followed by `contact.save().await?;`. Keep the application’s normal validation, scope and concurrency guarantees. |
| Accept a new phone from an external caller who cannot see the old one | The application may offer a write-only input or command. Its write grant controls submission. The receipt need not echo either value. A display mask must never become a storage update through automatic round-tripping. |

Drop the blanket `PublicResource` requirement. For automatic output, use the applicable field default. For an authored answer, keep the author’s value. Adding a hint should never invalidate a working application. A new `String` field alone gives KoR no reason to expand an existing named view.

The useful diagnostic is “Contact.phone is protected. Partner.phone uses your replacement. The stored value is unchanged.” A developer should be able to see who supplied the value without having to silence a policy engine.

## The representation boundary

Consider `Accept: application/vnd.acme.triage.v1+json` and `Accept: text/csv` on the same queue.

1. **Select among authorized offers.** Web ranks only representations allowed for this audience, purpose and operation. Honor specificity, wildcards and exclusions including `q=0`. Default to the documented representation when the request permits it. For this design, no acceptable offer yields 406 after admission. Unsupported request content yields 415. A rejected caller learns no catalog of privileged alternatives. `Content-Type` selects how to parse an already permitted input. [HTTP negotiation](https://www.rfc-editor.org/rfc/rfc9110.html#section-12.5.1) · [406](https://www.rfc-editor.org/rfc/rfc9110.html#section-15.5.7) · [415](https://www.rfc-editor.org/rfc/rfc9110.html#section-15.5.16)
2. **Choose the answer before planning.** A V1 contract may rename or omit allowed fields. If it requires an extra fact, treat it as an independently granted answer within the publication's ceiling. Recheck its exact requirements against the bound source. If the contract requires a number and the effective mask yields text, refuse that representation unless the contract explicitly supports the substitution. Never silently broaden, drop required fields or fall back to an entity serializer. Early projection can reduce returned columns. Filtering, joins and ordering may require others. Verify actual plans before promising disk savings. [Explicit versus implicit selections](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/src/exec.rs#L255)
3. **Keep trusted membership distinct from caller input.** The application can require hidden `stage == Triage`. Treating a caller's filter on that field as a mandatory rule would bypass the question being checked. [NarrowScope](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/scoped.rs#L85) intersects rules. It supplies no default sorting. [Guarded execution](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/guard/exec.rs#L10) checks caller uses separately. Preserve that distinction for refinements, sorts, counts, cursors and explanations. [Wire example](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/tests/wire.rs#L482)
4. **Give encoders the finished answer and their public schema.** LinqR [leaves typed values intact when veiling](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/docs/QUERY.md?plain=1#L662). Its [wire presenter](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/src/present.rs#L50) applies replacements to individual cells, including nested paths. A typed `&[View]` passed to a new CSV writer can still contain a raw value. Preserve permitted scalar types where safe and encode the final values. Never reach back into the source or run a second mask. Apply the same discipline to action hints, errors, filenames and schema descriptions. General Rust contributors remain trusted code. A type signature cannot contain a contributor that independently opens another store.
5. **Retain control of membership.** A batch callback returning a fresh vector can swap rows, omit rows or make one remote request per item. For an actual enrichment, authorize its inputs and derived output, load by the admitted keys within a budget, and let the host attach at most one result per key in original order. Define missing-value behavior. A fact that changes membership or sorting belongs in the question before paging. A per-view enrichment cannot apply to a different V1 shape by assumption.

The proposed SLA countdown is an excellent reason to simplify. It ages without a ticket write, changes a validator every second and may have no place in V1. If the audience can know the deadline, publish that stable fact and let the client render the countdown. If only “overdue” may be disclosed, publish that separately authorized answer and own the clock input, including live refresh at the boundary.

**Streaming is an end-to-end promise.** [Rows](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/rows.rs#L551) supports pull batches. A [wire answer](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/src/exec.rs#L1326) can already contain a vector, and [writing it to a sink](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-codec/src/wire.rs#L42) cannot recover the memory. The [Parquet store writer](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-parquet/src/lib.rs#L391) builds batches and bytes. It is no evidence for an HTTP streaming encoder. Bound source buffers, row bytes, enrichments and sink backlog. Stop on cancellation or revoked authority. Already sent bytes cannot be recalled. For a promised complete export, stage a completed artifact and reauthorize download if partial delivery would mislead.

### Two validators answer two different questions

| Question | Evidence |
| --- | --- |
| “Can I reuse this page?” | The currently authorized, selected representation. Changing a private note outside the answer must leave its body, observable metadata and validator unchanged. An explicitly published last-four mask may change when its visible digits change. |
| “Can I replace what I edited?” | A complete, authorized observation with lifetime and revision protection. A limited view cannot supply that evidence. An edit needs its own suitable strong precondition or an explicit command. [HTTP If-Match](https://www.rfc-editor.org/rfc/rfc9110.html#section-13.1.1) · [Revision 8](../../architecture/decisions.md#saving-a-value) |

Default sensitive, preview and opaque responses to `Cache-Control: no-store`. Where local storage is acceptable but every reuse must be checked, consider `private, no-cache`. Private alone permits reuse within a private cache. Keep shared caching for explicitly public, stable answers. Isolate any server-side cache by effective scope and representation, including tenant, principal or grant distinctions, query, version, language and coding. Skip it when those dependencies cannot be established. [HTTP caching directives](https://www.rfc-editor.org/rfc/rfc9111.html#section-5.2.2)

For conditional GET or HEAD, reauthorize and select the current answer before comparing `If-None-Match`. Revocation yields the normal denial or unavailable result. Emit 304 only for a match on that selected variant, including applicable `ETag`, `Vary` and cache metadata. Vary on actual selecting headers such as `Accept` and `Accept-Encoding`. `Vary` cannot encode a role change in a database. Give distinct strong tags to different encoded bytes. Never let a JSON tag validate CSV or a storage revision stand in for the visible answer. An opaque streaming response can omit a tag. Hashing the entire output may save bandwidth while doing every query and rendering step. [HTTP preconditions](https://www.rfc-editor.org/rfc/rfc9110.html#section-13.2.1) · [Vary](https://www.rfc-editor.org/rfc/rfc9110.html#section-12.5.5) · [Content codings](https://www.rfc-editor.org/rfc/rfc9110.html#section-8.8.3.3) · [304](https://www.rfc-editor.org/rfc/rfc9110.html#section-15.4.5)

## Five thousand contacts and one remaining slot

Assume the application explicitly offers a create-only, all-or-nothing contact import. Its web address may be `POST /contacts?preview=true` with `Content-Type: text/csv`. This example describes the intended behavior.

| Point in the request | What the operator should experience |
| --- | --- |
| Receive | Check permission and size before work. Bound compressed and expanded bytes, fields, record length, rows, duration, scratch space and diagnostics. Parse before acquiring the writer. Keep a logical record number and source span because [quoted CSV fields can span lines](https://www.rfc-editor.org/rfc/rfc4180.html#section-2). Reject unsupported headers, malformed input and server-owned fields. |
| Validate individual records | Normalize into the command's allowed inputs. Run the concrete bound policy in bounded chunks. Map slice indices back to original records. [Policy::triage](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/policy.rs#L433) partitions rows by required rules. [validate_batch](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/policy.rs#L416) shares that walk. Evaluation failure stops the assessment. Neither performs a relational commit check. Report permitted codes and counts with capped examples. [Violation clauses](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/policy.rs#L519) can contain actual values. |
| Check the entire proposal | Retain a bounded staging area and a scoped index using the store's key equality. Records 2 and 4,999 can name the same normalized key in different chunks. Reject the conflicting group and report both submitted positions. Recheck collisions with existing records under store guarantees, concealing unavailable rows. If staging exceeds its budget, refuse the batch. |
| Test the final state | On the duplicate-free resubmission, every row passes individually. Two records target a parent already at 99 of 100. Under one transaction owner, reauthorize, stabilize affected parents, check live references and evaluate the proposed final population including hidden rows and both additions. The result is 101. No arbitrary first winner. If the store cannot protect that decision, refuse before applying. |
| Preview and apply | Discard staged mutations, provisional stamps, events and outbox work on preview. Never run irreversible effects during rehearsal. On apply, bind the same intended input, repeat current checks and commit once or roll back all. A changed file is a new proposal. Retry after an uncertain commit needs explicit outcome recovery. |

A useful restricted receipt is **“5,000 rows passed individual checks. The batch cannot be applied. Zero committed.”** Name a parent or capacity only if disclosable. Partial success would require a separate policy for ordering, conflicts and dependencies. A CSV parser cannot choose that policy. See [commands and consequences](../../architecture/decisions.md#commands-and-consequences).

## Strategic judgment

| Rank | Opportunity | Judgment and test |
| --- | --- | --- |
| 1 | Cross-format `kor diff` | High leverage. Compare operation availability, required inputs, visible fields, media versions, order and completeness by audience. Show an example when a supported predicate changes. Mark opaque behavior unknown. A new CSV column order can break a partner without any change in JSON. |
| 2 | Import preview | Strong business return for a deliberately offered command. Test the last-slot case and duplicate keys across chunks. Cut automatic write activation. |
| 3 | Multiple consumers at one URL | Valuable when only representation changes. Separate grants and operations when purpose, cost, population or freshness changes. A page and a full lakehouse extract rarely have the same promise. |
| 4 | Compact agent answers | Worth testing. Compare JSON, Markdown and CSV under the actual tokenizer and tool envelope. Measure task accuracy, retries, escaping, missing values and total tokens. Neither a fixed percentage nor a compile-time saving follows from shorter source. |
| 5 | Automatic validators | Useful for stable, reusable representations. Defer personalized automation. Reject a general claim of leak-free caching from a hash or a list of headers. |

### Demonstrate what a change lets someone learn

A maintainer changes an internal field. Can KoR show that the change was invisible to the partner while the support worker correctly discarded its stale draft? This is a sharper acceptance test than a schema comparison.

Give the existing conformance kit two histories, a fixed clock and the same partner grant. Change only a protected description in one. For each enabled surface compare the partner's before and after observations separately, including membership, ordering, totals, output, errors, action hints, validators and live events. A useful report would say **“CSV unchanged. HTML lost Assign. MCP still advertises Assign.”** That is a concrete discrepancy for a maintainer to investigate. Change priority across the threshold as a positive control, then revoke access and check a conditional request and a pending delivery.

Repeat this with the developer's mask. A private phone change leaves a fixed replacement unchanged. For a last-four mask, compare two numbers with identical visible digits and a third with different visible digits. The third should change the answer. Also verify that rendering leaves storage alone and that an intentional replacement persists. These checks protect the developer's freedom to change the result as well as the caller's privacy.

[LinqR's selection test](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-wire/tests/wire.rs#L3707) illustrates one piece. The opportunity is to reuse the application's examples across contributors, including ones installed next year. This costs fixtures and proves only the observations exercised. If authors must write a parallel model of every endpoint to get the result, drop the automation.

## Scope recommendation

- **Milestone 1.** Prove the ordinary resource, a scoped question with one exact view, a deliberately bound command and receipt, peer REST and MCP, a bounded complete follow, honest client discovery and direct-call enforcement. Default to JSON and conservative cache behavior. Include a private-change comparison in the existing [conformance work](../../plans/delivery.md#milestone-1--serve-the-same-operations-over-web-and-mcp).
- **Later.** Add the first alternative format for a real consumer, explicit bulk commands, independently granted versions, governed batch lookups, stable validators and multi-format diffs as their business cases arrive.
- **Cut.** A central pipeline interpreter, effect inference from borrows, mutation rights from codecs, raw entity access for formatters and implicit success guarantees from action hints.

**Settle one question next.** Can an extension change which facts a caller learns or which effects they may request? If yes, make that choice visible in the authorized operation or answer. If no, the delivery contributor should be able to handle it alone.

*Evidence limits.* This review uses the linked Koan source and test expectations, LinqR `50987378`, primary protocol documentation and the two isolated Rust compiler checks. No application, adapter, HTTP cache, import or token benchmark was run. These recommendations leave the [adopted decisions](../../architecture/decisions.md#6-revision-8-decision-ledger) unchanged.
