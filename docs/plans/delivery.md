# KoR workspace and delivery plan

[Current architecture review](../study/2027-01-01-architecture-review/README.md) · [Founding laws](../../VISION.md#founding-laws) · [Capability graph](../architecture/capability-graph.md) · [Foundation](foundation.md) · [Prototype](prototype.md) · [Checks](../../CONTRIBUTING.md#rust-checks)

**Current sequence** · The [R0–R3 reviews](realignment.md) supersede the earlier milestones below. [Configuration](../architecture/configuration.md) lets control-plane contributors reuse existing settings. Compare the [specialist counterexamples](../study/rust-specialist/review.md) with the evidence in each review.

## Phase A. Use the database the application already has

[One query](../study/one-query.md) starts with an onboarding requirement. Adding a provider should let ordinary entities use it without naming each model at startup. A contributor can own its model and work while the host supplies the database.

The [checklist](../../poc/0/checklist/src/lib.rs) now uses `kor::app!()`. A declaration on an entity travels with that type. Additional policy, retention, container and reaction declarations need a model owner at assembly. An [unclaimed reaction](../../poc/0/databases/tests/reactions.rs) makes first use fail before storage creation. The application cannot silently lose the work.

- **Core** discovers each dependency once. A library can decline installation. An exported module can set up contributions involving private types. Core has no model or provider vocabulary.
- **Data** uses the existing declaration catalog to distinguish ordinary use from unclaimed contributions. Each application keeps its own defaults. Operation choices, names, restrictions and writer rules travel through the same provider contracts for declared and conventional models.
- **Families** consume a checked [descriptor and selection](../../pillars/kor-data/src/provider.rs). The relational family requests an optional SQL compiler entry for typed reaction predicates. LinqR takes a typed rule at that entry. A compiler accepting a lowered predicate would let the family own that last call directly. Ordinary Data and document builds leave the SQL feature off.
- **Adapters** forward watch, blob and storage features. Native support remains specific to the family. The [outside consumer](../../scripts/check_conventions.py) starts with SQLite alone, adds a watch and a separate dispatch crate, then removes them. The dispatch model stays private and its crate never imports SQLite.

The review caught two ordering mistakes. Reject incompatible reaction layouts before creating a partitioned outbox. Report a [missing store](../../poc/0/studio/tests/hosts/choice.rs) when preparing artwork without a catalog, and return the proposal so the author can render it again.

The root test runs passed with all features and with defaults disabled. The full prototype passed against SQLite, PostgreSQL, MongoDB and pgvector. The two launch configurations, standalone consumer, bootstrap and subtraction checks also passed. The prototype run skipped the optional local measurements, Ollama and a partial documentation example.

## Phase B. Keep the question when delivery changes

[One query](../study/one-query.md#phase-b-after-the-linqr-release) uses published LinqR 0.4.3. [Data](../../pillars/kor-data/README.md#read-a-set) binds the source, contributes visibility and checks delivery. LinqR supplies the query, cursor, page layout and lookup. The document family accepts native counts. MongoDB decodes the BSON count and supplies zero when there is no count document.

**Review.** The developer can change `Todo::query(predicate)` to `Todo::all()` without rewriting the rest of the operation. The same choice before a write still addresses the source. The choice after a write addresses the destination. Ordinary batches return found records once in request order. A caller opts into required records or a queryable map of missing and present keys. Search uses that map to preserve winner alignment. Removing a watch leaves the same retrieval path.

[Independent startup](../../scripts/check_conventions.py), [cross-provider pages](../../poc/0/streaming/tests/streaming.rs), [interrupted delivery](../../poc/0/databases/tests/flow.rs) and [restricted reads](../../poc/0/relational/tests/permit.rs) exercise these boundaries. A page needs an explicit order. A total requests a second read. A stream holds one reader and checks scope on delivery.

### Phase B evidence

The working tree after `c5c90e8` uses the registry release in all five affected lockfiles. The standalone developer check calls the same title projection after either branch of a checklist switch. It runs with SQLite, adds a private contributor and a watch, then removes them. A caller can use either starting point without learning a collection wrapper. A rejected page needs an explicit order and a query without a prior window. Plain queries still allow ties. MongoDB returned ties in a different order from SQLite in this trial. Only the resumable page relies on the automatic key tie-breaker.

- `cargo test --locked --workspace` passed 371 tests with `--all-features` and 255 with `--no-default-features`. The launch, extension and region workspaces passed 32 more. Rust 1.89.0 checked Data with all features.
- `python -B scripts/check_postgres.py --vector python -B scripts/check_mongodb.py cargo test --locked --manifest-path poc/0/Cargo.toml --workspace --all-features --no-fail-fast` passed 411 tests. Seven were ignored, covering local measurements, the optional Ollama model and a partial example. Focused reruns covered the final shared total reader, guarded pages and buffered delivery.
- `scripts/check_conventions.py` and `scripts/check_prototype.py` passed. Two deliberate changes in the reduced test workspace confirmed the checks. Keeping poll-time validation while removing delivery validation let the wrong host receive a buffered row. Changing only projection routing sent a read to the wrong store. Both tests failed for the intended reason. The full mutation set was not rerun.

## Working goal

**Observation** · [ADR-023](../architecture/observation.md) and the [implementation mandates](observation.md) cover independent interest in Data and Media, startup and session implications, and explicit atomicity.

**Current direction** · [KOR-ADR-019](../architecture/contribution.md) governs the [contributor epic](contributors.md). Media takes a bound renderer. Data uses the selected assembly as a root fact for receiver-only operations.

**Scoped operations** · [KOR-ADR-020](../architecture/operations.md) and the [implementation mandates](operations.md) led to [independent reads and writes, retained layouts and prepared previews](../study/scoped-operations/README.md). [ADR-021](../architecture/execution.md) and the [provider execution review](../study/provider-execution/README.md) revisit which confirmations a caller actually requested.

KoR is a general-purpose Rust meta-framework. Each milestone asks what an independent author can build, offer to another author and remove again. A ticketing system exercises several capabilities together. A standalone calculation, a document converter and an embedded module can each use a much smaller part of KoR.

The [operation contracts](#m0-contracts) describe the intended behavior. The evidence sections record earlier experiments. The [realignment gates](realignment.md) identify the scope of current verification. For a fresh assessment, start with the independent review linked above. Record your own predictions before examining the [remaining discrepancies](#review-before-m04). The milestones identify questions and earlier work. Implementation and release decisions remain with the maintainer.

**Semantic search** · [ADR-024](../architecture/semantic-search.md) and the [implementation mandates](semantic-search.md) test independent ranking, scoped reuse, vector placement and renewed eligibility.

## Recurring architectural review

[ADR-022](../architecture/understanding.md) applies this review to [three author tasks](understanding.md) covering explanation, independent extension and application evolution.

At each milestone, follow a real request from the first call through each contributor to the final effect. Repeat the review inside each contributor, family and adapter. Record the answers beside the result.

1. **Who chose the behavior?** Show the request, declaration or provider constraint that requires it. Who can change it? Which promise fails if it disappears? Apply the same question to tests. What mistake could pass unnoticed if this test went away? Keep the strongest evidence and remove obsolete expectations, including any corresponding fault probes.
2. **What would a newcomer write?** Give an author the task without the implementation. Keep their first Rust attempt, predicted effects, first useful diagnostic and repair. Include setup, failure and cleanup. Ask a second author to explain what a default did and how to replace it. Apply [law eleven](../../VISION.md#low-cognitive-load-in-practice) by counting the independent concepts, decisions and exceptions they had to learn. Identify one guarantee worth its cost and one you would question.
3. **What composes?** Start with ordinary Rust and LinqR. Have an independent crate supply a useful default. Let another framework consume it through public operations and offer its result to a third author. Change one choice in a nested use. Check which choices are inherited and which belong to its caller.
4. **What can be substituted?** Replace a contributor or provider, then reverse the order of equally eligible contributions. Identify who decides eligibility, precedence and genuine conflicts. Compare actual results, refusals, resource use and recovery on the real providers.
5. **What can be removed?** Remove the example, one contribution, then any machinery left without a purpose. Compare fresh application dependencies, declarations, fields and work with the starting point. Separately exercise existing data that depended on the contribution. Keep a mechanism only if its owner can explain the failure it prevents.
6. **Where does the evidence end?** Record the source state, commands, providers and results. Change the implementation deliberately in a disposable copy to check that a test detects a broken promise. Correct a test that only detects a removed implementation detail. Distinguish a known failure, an uncertain outcome and an untested case.

Use the [foundation](foundation.md#revisit-the-foundation-from-the-call-site) and [prototype review](prototype.md#p8-architectural-review) as starting points. Revise the order of work when a smaller public operation solves the problem.

## 1. Engineering invariants and repository boundaries

Keep Core portable and forbid unsafe code. The [engineering guidance](../../CONTRIBUTING.md#engineering-boundaries) covers dependencies, ownership and provider verification. [LinqR](../../Cargo.toml) supplies questions, captures and policies. Applications and contributors choose rules. KoR executes the requested operation with the applicable declarations and reports failure honestly.

For a declaration, check what can be settled during assembly. For a call, check the facts that depend on its scope before the affected operation. A caller asking for one commit should be able to rely on it. A caller asking for a single save should have no extra transaction vocabulary to learn.

## 2. Cargo workspace topology

The [root manifest](../../Cargo.toml) sets edition 2024, Rust 1.89, resolver 3, the shared LinqR pin, licensing and publication defaults. The [prototype workspace](../../poc/0/Cargo.toml) keeps independent consumers outside the libraries.

| Location | What an author can reuse |
| --- | --- |
| [Core](../../core/kor/Cargo.toml) and [macros](../../core/kor-macros/Cargo.toml) | Host composition, settings, scope, demand and optional authoring features. Core's default dependency is LinqR with defaults off. |
| [Data](../../pillars/kor-data/README.md), [Media](../../pillars/kor-media/README.md), [Storage](../../pillars/kor-storage/README.md), [AI](../../pillars/kor-ai/README.md) | Operations and public contracts that other contributors can use independently. |
| [Relational](../../families/kor-data-relational/README.md), [document](../../families/kor-data-document/README.md) and [vector](../../families/kor-data-vector/README.md) families | Shared representations and execution for related stores. Each family should inherit applicable Data choices. |
| [SQLite](../../adapters/kor-data-sqlite/README.md), [PostgreSQL](../../adapters/kor-data-postgres/README.md), [MongoDB](../../adapters/kor-data-mongodb/README.md), [pgvector](../../adapters/kor-data-pgvector/README.md), [files](../../adapters/kor-storage-file/README.md) and [Ollama](../../adapters/kor-ai-ollama/README.md) | Native integration with the selected provider. |

### Possible later boundaries

An outside contributor can offer Archive using public Data operations. Web and MCP could consume the same published operation independently. A distinct crate earns its place when a consumer can add, replace or leave it out for a reason. Compare dependency trees and startup work before splitting a crate or adding a common layer.

## 3. Query compilation and database execution

Use the [ticket query](#m02-expression-evidence) to trace a request. LinqR supplies the expression. Data combines the selected source, applicable permissions, membership and declarations. The family maps the operation to the provider's capabilities. Inspect the actual command, bound values, output shape and result on the provider. Exercise complete values, projections, counts, ordered windows and a restricted answer. A provider that lacks a requested guarantee should explain the limitation before doing the affected work.

All logical table, collection and index names, including pgvector names, belong to the same contributor pipeline. Families can propose conventions. Explicit choices and applicable contributions determine the effective name. Follow the same result through creation, verification, migration, reads, writes, deletion, search and maintenance. Adapters handle native limits, escaping, execution and native errors. They have no authority to invent naming policy, choose an application conflict rule or compare entity revisions.

[Earlier SQL trials](prototype.md#p1b--swap-sqlite-and-postgresql) used both SQLite and PostgreSQL. A shared test can catch provider differences. Compare with direct observations too, since both adapters can inherit the same family mistake.

## 4. Delivery milestones

### What each author should be able to say

| Request | Decision to follow |
| --- | --- |
| “Assign this ticket and show the team its queue.” | Follow one domain method, one predicate and a host's optional checks from a local value to a persisted result. |
| “Give my team a recycle bin.” | Install the contribution in one host. Check that a second host can use the same model without it. |
| “Put this catalog in another database.” | Determine whether the request selects a destination for new work or transfers existing data. |
| “Release a slot and lower capacity together.” | Check one transaction and the staffing rule the application selected. |
| “Offer this queue on the web and to a tool.” | Identify the published operation, the audience and the presentation each consumer chose. |
| “Make a proof, keep the original and explain the cost.” | Follow the [prototype](prototype.md#p73-results) through a second framework. Remove inference and try an existing image. |

### When a chain can replace several statements

Try the [P7.1 comparison](prototype.md#p71-results). Keep a local value when the next step needs a mutable borrow or the caller may want to correct a proposal. The [ticket example](../../poc/0/relational/tests/tickets.rs) uses ordinary Rust inside a scope that supplies the store.

```rust
let mut ticket = Ticket::get(id).require().await?;
ticket.assign(&sam);
ticket.save().await?;
```

The [record operations](../../pillars/kor-data/src/record.rs) borrow the value for save and insert. Ask an author to predict where the write goes and what remains available on refusal. A shorter expression is useful when it preserves those choices.

### Milestone 0 · Save a ticket and protect the last slot (`M0.1` to `M0.7`)

Start with one Todo. Add the ticket's own invariant, then a host requirement, then an outside staffing contributor. Only the last application asked to protect capacity. The [related write trial](prototype.md#p1-related-write-evidence) explores that requirement on real stores. A second consumer should be able to install a different rule without editing the model or the adapter.

#### M0.1 domain evidence

The [support model](../../poc/0/domain/src/support.rs) can assign a ticket before either entity is saved. The [outside caller](../../poc/0/domain/tests/support.rs) uses the same stage in an ordinary method and a LinqR query. The [field path cases](../../poc/0/domain/tests/embedded.rs) distinguish a known leaf from a missing path. An optional `#[protected]` hint leaves the value available to ordinary Rust. An application chooses what a serving contributor may disclose.

The original domain and SQL checks ran on Rust 1.89.0 and 1.100.1. The embedded MongoDB cases ran on 1.100.1. Those checks covered supported shapes separately. They did not establish that every family could store every shape.

#### M0.2 expression evidence

The ticket author named `needs_attention` and marked `assigned_has_owner` as required. The [queue author](../../poc/0/relational/tests/tickets.rs) declared a view in another crate.

```rust
let queue = Ticket::query(|t| t.needs_attention())
    .select(AttentionItem::project)
    .all().await?;
```

Omitting the projection requests complete tickets. The application can use `needs_attention()` on an ordinary value. The required rule also applies to an edit made by assigning fields directly. Queryable predicates alone create no requirement.

The initial LinqR 0.4.1 experiment exposed a difference between concrete and generic policy lookup. A generic call silently missed a private requirement. The reduced experiment ran 18 commands and caught 19 deliberate faults, including a hidden capture error. [M0.3d](#m03d-evidence) records the upstream change that removed the workaround.

#### Composition in M0.3

[Scope](../architecture/scope-and-destinations.md) carries the current environment. The application may use a fact in a business rule. A contributor may independently use it to choose storage. Follow both uses without introducing a global key registry or requiring each model to declare how every fact is used.

##### M0.3a scope evidence

In the [business example](../../poc/0/relational/tests/branches.rs), East and West are values of `Ticket.branch`. The signed-in user filters on that field. A supervisor transfers one ticket by changing the field and saving the same entity. Omitting the filter widens the question within the caller's authority.

An earlier [partition experiment](../../poc/0/partitions/tests/branches.rs) gave the [Branches contributor](../../poc/0/branches/src/lib.rs) responsibility for account and branch isolation. [Attachment lookup](../../poc/0/partitions/tests/files.rs) used those facts independently. That design is superseded for this application. Keep branch as a business filter. The [allocation example](../../poc/0/allocation/README.md) gives tenancy the placement decisions and leaves the save independent of them.

In an earlier reduced run, 13 dependency trees and 23 commands exposed 25 deliberate faults. Two further changes weakened a uniqueness requirement and opened a source before a refused copy. Repeating the branch exercise without Storage helped isolate the Data dependency.

##### M0.3b routing evidence

The [configured host](../../poc/0/partitions/tests/choices.rs) supplies named stores. [Selection](../../pillars/kor-data/src/route.rs) considers the current request, the effective setting, the model preference and the host default. A missing location or read-only destination refuses the write. The solution controls admission.

Keep source selection with the operation. A watch that can no longer follow its authorized source needs its own response. The [queue experiment](../../poc/0/live/tests/queue.rs) stopped a paused subscription after a change of store without sending departures from the old queue. This is evidence about that subscription. It supplies no rule for a later save.

##### M0.3c pipeline evidence

[Archive](../../poc/0/archive/src/lib.rs) selects retention. It offers inspection and restoration independently. The host chooses who receives each grant. [Data](../../pillars/kor-data/src/retention.rs) combines membership with the other applicable conditions. The model has no bin field or archive methods of its own.

The [capacity example](../../poc/0/partitions/tests/archive_capacity.rs) distinguishes visibility from use of a slot. A live assignment hidden from the viewer can still count. The example excludes retained assignments and checks capacity when restoring one. The host chose those rules. The earlier archive, capacity and watch checks ran on SQLite and PostgreSQL. Two reduced runs caught 35 distinct faults, including a writer that missed one end of a relationship.

#### Review before M0.4

The [review of open decisions](../architecture/open-decisions.md) asks which choices can be inherited, replaced and removed. The current source still disagrees with the intended operation in several places. The examples below are evidence of unfinished work.

| Area | What a fresh review should examine |
| --- | --- |
| Shared naming | [Data](../../pillars/kor-data/src/container.rs) supplies effective names. [Vector](../../families/kor-data-vector/src/lib.rs) supplies a physical index name to [pgvector](../../adapters/kor-data-pgvector/src/lib.rs). Require a coordinate proof before supporting additional mappings. |
| Write semantics | [R0.1](realignment.md#r01--prove-what-disappears) separates ordinary key-based writes from retention and durable work. The [save contract](#m0-contracts) requires no entity version, revision floor, prior image or remembered source. |
| Document storage | [MongoDB](../../adapters/kor-data-mongodb/src/write.rs) replaces by key. The [discovery proof](../../poc/0/document/tests/discovery.rs) checks native effects. Keep testing mismatched established layouts. |
| Scope and atomicity | [Partition scope](../../pillars/kor-data/src/container.rs) accepts lazy operations directly. The free `with` helper is specialized to Data errors. Preserve [transaction outcomes](#m04d-transaction-boundary) across both. |
| Other consumers | [Placement](prototype.md#p2-placement-evidence), [work](prototype.md#p6b-current-work-and-live-answers) and [Media](prototype.md#p4-ownership-evidence) have their own ownership questions. Recheck each operation without assuming an entity history or an automatic rule for delayed results. |

The earlier [specialist review](../study/m03c-specialist-review.md) helps locate decisions to challenge. Check each finding against the current request and source.

##### M0.3d evidence

The [domain manifest](../../poc/0/domain/Cargo.toml) names only `kor` with the entity feature. Published LinqR 0.4.2 owns predicate capture, diagnostics and fallible rule construction. [KoR's macros](../../core/kor-macros/src/lib.rs) forward the re-export path through derives, `#[rules]` and nested `q!`. [Concrete dispatch](../../core/kor/src/declared.rs) calls `<T as linqr::policy::DeclaredPolicy>::declared_policy()` when a declaration exists. Absence gives an empty local policy. A construction failure remains an error.

[Private and conditional predicates](../../poc/0/domain/tests/invariants.rs) exercise that boundary. [Generic hosts](../../poc/0/records/tests/model.rs) compose different contributions with the same model, including a model without invariants. Duplicate codes or predicates fail assembly. The [ticket case](../../poc/0/relational/tests/tickets.rs) applies the combined rules on SQLite and PostgreSQL. KoR's temporary policy builder and private stand-in were removed. The recorded migration used five lockfiles with registry packages and no path override.

The migration checks passed locally on Windows x86-64 with Rust 1.89.0 and stable, including independent hosts and the domain WebAssembly build. The reduced run checked 15 dependency trees, ran 25 commands and caught 36 injected faults. Those results predate the current changes.

##### M0.3e · Let contributors decide where work belongs

###### Provider and resource evidence

The [independent host](../../poc/0/databases/Cargo.toml) can supply an eligible adapter, provider settings and permission to create storage. [SQLite and PostgreSQL](../../poc/0/databases/tests/providers.rs) exercised election in both orders. The [MongoDB case](../../poc/0/document/tests/discovery.rs) used the same discovery path. A helper compiled as an indirect dependency did not offer its private provider to the host.

The [choice experiment](../../poc/0/databases/tests/choice.rs) rejects repeated model preferences. Two competing suppliers of the same unpinned setting also conflict. The solution owner can combine its internal choices and present a single contribution.

###### Container and placement evidence

The [container experiment](../../poc/0/databases/tests/containers.rs) combined a market, a language and a nested archive destination. One deployment kept a discriminator on shared rows. Another used a distinct table. A dedicated database still needed a branch table and region field. Clearing a temporary partition left the enclosing allocation in effect.

The [session exercise](../../poc/0/databases/tests/isolation.rs) separates configuration from database access. Reopening the same location by explicit choice is supported. A split still fails if it would weaken a declared uniqueness rule. See [configuration as a capability](../architecture/configuration.md).

##### M0.3f evidence

An operator can ask to prepare a location before serving a user. The [catalog](../../pillars/kor-data/src/databases/catalog.rs) and [first use](../../poc/0/databases/tests/choice.rs) should agree about the binding and creation grant. In the earlier trial a missing volume blocked preparation. Once it appeared, preparation and a concurrent save could share the acquisition. Inspection without a creation grant left missing storage alone.

The [SQL checks](../../poc/0/partitions/tests/archive_bindings.rs) compared queries, counts, ordered windows, projections and key lookups on ordinary, partitioned and retained layouts. The [audit](../../poc/0/partitions/tests/audit_scope.rs) separated equal IDs in different partitions. [Handoff](../../poc/0/partitions/tests/managed_handoff.rs) exercised ownership transfer. Selecting a new name alone leaves existing data in place.

A provider can check a specific mapping without knowing all possible destinations. The contributor with the inventory can identify wider coverage. Checks across databases have no common instant by default. The earlier reduced run covered 17 dependency trees, 28 commands and 46 deliberate faults. Rust 1.89.0 and 1.100.1 ran the database and partition cases and 20 MongoDB cases at that checkpoint.

##### What M0.4 inherits

The selected operation, current scope, applicable declarations and provider capabilities determine what can happen. A contributor adding a rule to a related model should be able to use those same decisions for a write, a transaction and an audit. An application without that rule should pay no cost for administering it.

##### M0.4a evidence

The [record operations](../../pillars/kor-data/src/record.rs) allow a caller to delete a value. [A host with Archive](../../poc/0/partitions/tests/archive.rs) can retain it and expose separate inspection and restore operations. [Two processes](../../poc/0/relational/tests/delete_process.rs) exercised a different requirement, preventing deletion of a parent while a declared relationship still needs it. Keep the relationship check attached to that declaration.

Earlier deletion experiments also guarded against reuse of a business key. That experiment supplies no general conflict rule. The remaining SQL work is listed in the [review](#review-before-m04).

##### M0.4b evidence

An editor may ask to see the proposed title beside the title currently visible to them. The optional [comparison](../../pillars/kor-data/src/record/comparison.rs) reads a permitted projection at the selected destination. The [SQL cases](../../poc/0/relational/tests/comparison.rs) exercise the distinction between a title and a private note. Asking this question makes no reservation and grants no authority to edit. The application decides whether it needs a comparison at all.

##### M0.4c evidence

A staffing owner wants to release a slot and lower an agent's capacity together. The [staffing declarations](../../poc/0/partitions/tests/staffing.rs) and [transaction cases](../../poc/0/relational/tests/transaction_limits.rs) explore checking the final state of affected parents. Other cases cover a [shared catalog](../../poc/0/partitions/tests/catalogue.rs), a [shared limit](../../poc/0/partitions/tests/shared_capacity.rs) and [creating both records](../../poc/0/partitions/tests/drafts.rs). Each uses ordinary operations in one transaction.

##### M0.4d transaction boundary

[Data](../../pillars/kor-data/src/transaction.rs) coordinates the body and optional callbacks. The [relational family](../../families/kor-data-relational/src/transaction.rs) enlists a native session and manages operation recovery. In the [order example](../../poc/0/relational/tests/transaction.rs), the application can handle a duplicate audit entry after successful recovery and flag the order. Propagating the failure asks for rollback. [Configured stores](../../poc/0/databases/tests/transaction.rs) exercise a nested partition and refusal of a second transaction owner.

The earlier reduced run covered 29 commands and 21 deliberate changes, including a missed operation recovery that left an extra archive copy. The focused SQLite checks also ran on Rust 1.89. The current transaction work is unverified. Distinguish [confirmed commit, requested rollback, failure and an uncertain outcome](../architecture/work-and-outcomes.md). Dropping a future cannot confirm what happened to a submitted commit. Local callbacks cannot undo external effects or guarantee durable recovery.

#### M0 contracts

| Request | Promise |
| --- | --- |
| Read a complete entity | Return a domain value such as `Ticket`. A projection returns the selected shape. Both honor the applicable query conditions. Entities carry no framework version, token, revision, route or provenance. |
| `save` | Upsert by key in the current scope. Create if absent or replace the live value if present. The same operation applies to a freshly constructed value and one read elsewhere. |
| `insert` | Create only. A duplicate cannot overwrite the existing record. |
| Update, delete or restore | Perform the requested change at the current destination under the declared rules and retention behavior. Retention can reserve a key and require explicit restoration. |
| `with` | Temporarily change scope. Inherit an enclosing transaction. Returning, failing or cancelling restores the outer scope. |
| `transaction` | Request one atomic commit for the participating operations. Use ordinary reads and writes in its body. Refuse an unsupported combination and report the actual outcome. |

Applications and optional contributors own conflict policies. A save does not require an earlier read or a freshness check. If an application asks for a constraint, apply it on each path that changes the governed state. A job or preview needs a fresh decision only where the chosen operation calls for one.

#### M0 acceptance cases

Use the following questions to test the owner's promises on real providers. They replace the earlier numbered checklist.

* **Plain record.** Save a new value, save another value with the same key, then try a duplicate insert. Read complete values and projections and inspect the refused proposal. Repeat in a different explicit partition and check both locations.
* **Declared rule.** Make an assignment invalid by editing fields directly. Try a second entry point. Check the same invariant. Remove an independent host rule and explain what changes for fresh and existing data.
* **Capacity.** With the staffing contribution present, race two assignments for one slot. Race assignment against a capacity reduction and deletion of a required parent. Check committed state through an independent reader. Repeat a failed transaction with retention selected.
* **Outcomes.** Compare a handled refusal, propagated error and requested rollback. Interrupt the reply to a commit. Verify the evidence for each outcome. Ask which additional recovery promise, if any, the caller chose.
* **Consequences and explanation.** If an owner requests durable work, interrupt it and inspect recovery. If a caller requests a live answer, change a private field and check the permitted projection. Show the chosen inputs, observations and gaps in the explanation.

### Milestone 1 · Serve the same operations over Web and MCP

#### The EntityController test

An author wants to publish Todo to a team and later offer supervisors a branch queue. [Serving](../study/serving.md) explores the authoring cost. Keep publication, permission and rendering separate. Let the host expose an operation to Web, MCP or both. A third consumer should be able to use it with both absent.

Compare authorized results, refused writes and actual effects across entry points. Let a presentation contributor supply a default for a protected field. An explicit authorized response chosen by the application should survive serialization unchanged. Check that removing the serving contributor leaves local operations intact.

### Milestone 2 · Move an existing application between stores

Try the [offline handoff](prototype.md#p1-offline-handoff-evidence) with a different inventory. Check ownership before and after interruption. Distinguish an existing allocation from a new default. Measure unsupported operations, data loss, memory use and the edits an application author actually made.

#### Case 26. Index advice

Compare the suggested index with the catalog and the actual provider plan on seeded data using the executed query and its bindings. Repeat with a candidate the planner cannot use. Advice alone grants no permission to change a schema.

### Milestone 3 · Choose model routes and recover interrupted work

Let an owner choose where inference may run. Repeat with a supplied image. If the owner asks for a single charge, show what happens when the provider completed a request but the worker lost its reply. Identify the evidence needed to reconcile that outcome.

### Milestone 4 · Review a rule change before deployment

Change the threshold for a reminder. Compare predicted and observed recipients on the same inputs. Identify declared consumers, opaque code and the owner's decision about pending work.

### Milestone 5 · Add identity, storage and optional integrations

[R3](realignment.md#r3-review) exercises [Tenancy](../architecture/tenancy.md) with an unchanged product, two concurrent sessions, a missing resource and a standalone host after removal. A future identity integration can repeat the exercise with an independent Storage consumer.

### Milestone 6 · Measure the cost of change and assess 1.0 readiness

Change automatic renewal while preserving manual renewal. Compare the context, repairs, dependencies and runtime costs of equivalent applications. Keep the first attempts of a human and a coding agent. Report regressions, unknowns and failed predictions. Readiness and release remain separate maintainer decisions.
