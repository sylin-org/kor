# Serving a business capability in KoR

[Study index](2026-12-29-preliminary/README.md) · [Independent review brief](2026-12-29-preliminary/kor-serving-business-capabilities-review-prompt.md) · [Founding laws](../../VISION.md#eight-founding-laws)

**Design proposal.** [Revision 8](../architecture/decisions.md#6-revision-8-decision-ledger) remains the engineering baseline. The Rust below sketches the experience under review. The names, defaults and chaining are open questions. KoR has no running implementation of this surface.

## What an application author should experience

“Let our team maintain its shared task list through a REST API.”

```rust
#[entity]
pub struct Todo {
    pub title: String,
    pub done: bool,
}
```

Inside an application that already binds the domain, store and team access rules, the entire publication decision could be this small.

```rust
app.manage::<Todo>().web().restful();
```

The team can list tasks, find one, create it, correct it and remove it within its authority. A stale edit preserves the proposed change and reports a conflict. The author writes no controller, repository, request schema, pagination loop or concurrency handler. Removing this line leaves local saves and their invariants intact.

**Current API check.** [Data already uses `manage::<T>()`](../../pillars/kor-data/src/lib.rs#L95-L137) to assemble the model's rules. Both `store` and `read_from` call it. Treat the chain here as a first attempt at the author's sentence. The [M1 test](../plans/delivery.md#the-entitycontroller-test) asks for one publication decision on an already bound model. Installing a store alone opens no route.

The three words should earn their place independently.

| Expression | Decision | What remains independent |
| --- | --- | --- |
| `manage::<Todo>()` | Offer conventional operations on tasks. | Which callers can use them, which fields they can edit and which store can honor them. |
| `.web()` | Use the Web pillar. | A web application could also serve pages, forms, feeds or individual actions. |
| `.restful()` | Give this resource conventional addresses, verbs, representations, conditional requests and errors. | HTTP is also used for other contracts, including MCP. |

The earlier sketches were `app.manage::<Todo>().http()` and `app.manage::<Todo>().http().restful()`. We prefer `.web().restful()` for review because Web and MCP are peer capabilities. A host can carry both over HTTP. Selecting Web need not opt into a complete REST resource. If the Web choice adds no information in practice, the first and fifth laws give us a reason to remove it. The behavior of an unfinished `.web()` selection is still open.

```rust
app.read::<Product>().web().restful();
app.manage::<Todo>().mcp();
app.manage::<Todo>().web().restful().mcp();
```

These are alternatives. In the combined example, MCP consumes the same authorized operations directly. It does not depend on Web, acquire REST privileges or require a loopback request. A standalone MCP host should be ordinary. Installing either pillar publishes nothing on its own.

## The standard set by Koan

In [FirstUse](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/FirstUse/Web/ApprovalsController.cs#L7), a route and an empty controller serve [Approval](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/FirstUse/Domain/Approval.cs#L10). The [sample specification](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Samples/Koan.Samples.FirstUse.Tests/FirstUseGoldenPathSpec.cs#L18) checks generated identity, conditional updates and caller-specific MCP discovery. The developer's work stays small because the framework carries decisions through multiple layers.

One revealing change is to make a source read-only. Koan's [HTTP](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Web/Koan.Web.Extensions.Tests/ReadOnlyHttpSpec.cs#L52), [OpenAPI](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Web/Koan.Web.OpenApi.Tests/Specs/ReadOnlyOpenApiSpec.cs#L19) and [MCP](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Mcp/Koan.Mcp.Verbs.Tests/ReadOnlyMcpToolsSpec.cs#L27) specifications follow that change into execution, generated clients and discovery. A query expressed as HTTP POST remains a read. A direct call to an unavailable mutation still fails. This is the standard for **the cost of a change**, even when a caller has cached yesterday's contract.

Two limits matter. Koan's [ordinary authorization fallback](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Authorization/AuthorizeOptions.cs#L10) can allow access when every provider defers. Its [paging tests](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Data/Core/Koan.Tests.Data.Core/Specs/ReadWindow/PagedReadsAreBoundedSpec.cs#L61) also permit a small response after a store returns all candidates. These are source and test observations at `c7dd101a8e`. They establish neither measured performance nor a requirement for KoR to inherit those defaults.

## What the short declaration owes its author

| Concern | Proposed promise |
| --- | --- |
| Authority | Publication chooses the offering. A caller still needs a grant. Resolve action, row and field rights for the current caller, tenant and purpose, including filters, sorts, counts, relationship traversal and direct calls. A public audience is an explicit decision. |
| Reads | Supply typed identification, structured queries, deterministic bounded navigation, optional totals and bounded relationship expansion. Compose mandatory constraints before counts and pages. Use the provider's plan where supported. Explain or refuse unsupported work instead of silently scanning or changing meaning. |
| Writes | Preserve create, revision-checked edit and removal semantics. Define accepted inputs separately from returned fields. Never reconstruct a writable entity from a limited view. Explicit replacement, restore and mass removal are separate decisions. |
| Change | A newly persisted field must not silently enlarge an existing public contract. A required guarantee that becomes impossible must be reported. Where an operation becomes unavailable, its documentation, client, discovery and execution must agree. |
| Delivery | Web owns addresses, status codes, conditional requests, errors, OpenAPI and optional clients. MCP owns tool discovery, input descriptions, corrective feedback and agent-specific disclosure. Each can restrict what it delivers. Neither can expand authority. |

An important open question is how far a conventional writable resource can go before a named contract is necessary. Test a harmless Todo that later acquires a private note and a server-assigned owner. An attractive first line earns little if tomorrow's author must remember every place that might expose either field.

## Serve a question the business already asks

The support team already has a [rule it can test, query and watch](../guides/support.md#share-a-view-across-http-mcp-and-a-live-stream).

```rust
#[entity]
impl Ticket {
    pub fn needs_attention(&self) -> bool {
        self.stage == Stage::Triage && self.priority >= 8
    }
}

#[view(Ticket)]
pub struct AttentionItem {
    pub id: Id<Ticket>,
    pub subject: String,
    pub priority: u8,
}
```

“Give supervisors the triage queue. Let them assign a ticket without giving them general permission to edit tickets.”

```rust
app.for_role(Role::Supervisor)
    .publish("triage", Ticket::rule(|t| t.needs_attention()))
    .select::<AttentionItem>()
    .action(assign)
    .web().restful()
    .mcp()
    .live();
```

The proposal adds a named collection and a deliberate connection to a [managed command](../guides/support.md#coordinate-entities-in-one-indivisible-command). Here `.action(assign)` denotes that connection. Rust's ordinary function value alone does not establish a command's schema, its authority or how to bind a target. The concise spelling needs review. A command can also stand alone.

**The collection has its own meaning.** `GET /triage`, `GET /triage/43`, a tool lookup and the live subscription all respect membership and caller scope. Additional filters can narrow the collection. The [sample queue](../guides/support.md#enforce-a-rule-across-write-paths) includes ticket 43. Looking up ticket 42 through this collection must fail even when a supervisor knows the ID. The server may evaluate the hidden stage to determine membership without granting callers arbitrary queries over stage. The author must still decide whether membership itself reveals something sensitive.

**The action has a narrower grant than editing.** The web client might offer `POST /triage/43/assign`. An assistant could discover that ticket 43 supplies the target and an agent still needs to be chosen. Discovery promises an action the caller can request. Preview answers a specific proposal within current disclosure limits. Only commit settles the assignment. A separate invocation elsewhere must establish its own authority.

**A live answer needs a definition of completeness.** Here `.live()` stands for the desired experience. The [existing walkthrough](../guides/support.md#share-a-view-across-http-mcp-and-a-live-stream) explicitly promises a complete set up to 500 rows or an error. Keep that choice visible wherever a full queue, ranked window and paged result could be confused. Recheck authority on refresh and delivery. A change confined to protected text leaves this view quiet.

### Ticket 43 disappears on success

1. A supervisor sees ticket 43 in their branch’s triage queue. The assistant previews assignment to Sam, who has one slot left. The preview reserves nothing.
2. Another worker takes that slot. Applying the proposal must recheck current authority, queue membership and capacity. The capacity check counts assignments across the full business scope, including rows the supervisor cannot see. Refusal discloses only what the caller may learn.
3. With capacity available, assignment commits. Ticket 43 leaves triage. The caller can receive a permitted success receipt, the authorized live view loses one member and a later lookup through triage cannot return that ticket. No continuing right to read the assigned ticket is implied.
4. Contrast revocation while a response is pending. Discard the undeliverable result and stop the watch. Reporting that every ticket left would describe a business change that never happened.

This case separates permission to discover, preview, act and observe an outcome. It also shows why the collection predicate applies to the target **before** this action. Requiring the result to stay in triage would prohibit the very action the supervisor needs.

## Where the strategic value might be

| Opportunity | Test it against a real change |
| --- | --- |
| A rule can become a usable collection. | Lower the threshold to seven. Identify the affected list, lookup, tool, live feed and future reactions. Show why no historical drafts were requested. Keep the predicate in one place. |
| An agent can discover useful next actions with little context. | Compare finding and assigning one ticket with a generic entity catalog. Count what a runtime agent must inspect separately from the context a coding agent needs to change the rule. Check whether hints disclose hidden staffing information. |
| A contributor can arrive late. | Add a reporting capability a year later. Reuse the existing question, ask for grouping and audience, then remove the contributor. Neither the domain nor the Web pillar should need to learn reporting. |
| One change can keep every contract honest. | Make the store read-only or revoke a grant while a client holds an old tool description. Compare what clients discover, what a direct call can do and what the operator can explain. |

Under the [fifth law](../../VISION.md#architectural-sufficiency-in-practice), start with the existing rule, view, command, grants and explicit module bindings. LinqR knows the supported question. Data owns persistence and invariants. The host and contributors supply scope and authority. Each delivery pillar owns its consumer's experience. What new fact, if any, needs a shared home? Try removing the proposed publication vocabulary and show the first user-visible failure. A simpler expression of the same guarantees would be a successful outcome of the review.
