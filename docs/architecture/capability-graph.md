# KoR's capability graph

[Ninth law](open-decisions.md) · [Eighth law](../../VISION.md#make-intent-executable-in-practice) · [Seventh law](../../VISION.md#demand-driven-activation-in-practice) · [Foundation epic](../plans/foundation.md) · [Who decides?](ownership.md)

A bot can watch for a peer becoming reachable. A command-line tool can ask which peers are reachable now and exit. An embedded library can offer both operations to another application. All three can use the same definition of reachable. Only the bot needs an ongoing observation.

The [ninth law](#from-availability-to-an-operation) asks who can change a decision and which other authors inherit it. The [eighth law](../../VISION.md#make-intent-executable-in-practice) asks whether the call says what the author means. The [seventh](../../VISION.md#demand-driven-activation-in-practice) asks what should start and when it should stop. The [December 31 review](../study/2026-12-31-intent/README.md) records earlier first impressions.

This graph traces who supplies a decision and which operations use it. [Core](../../core/kor/README.md) covers composition, execution, ownership and inspection. [Foundation](../plans/foundation.md), the [prototype](../plans/prototype.md) and the [delivery plan](../plans/delivery.md) record the experiments. Use the [realignment gates](../plans/realignment.md) to distinguish the verified paths from planned work.

**Phase A.** [Discovery](../../core/kor/README.md#choose-what-participates) supplies modules. [Data](../../pillars/kor-data/src/databases.rs) combines the selected provider with a model descriptor on demand. A [private contributor](../../scripts/check_conventions.py) can declare its model and durable work without knowing the host’s adapters. Removing the contributor leaves the ordinary entity and its rules intact.

**Phase B.** [One query](../study/one-query.md) starts with `T::all()` or `T::query(…)`. Both return the same LinqR type. Data binds an operation to the current scope and carries source choices through narrowing. The provider executes the prepared selection. LinqR supplies collection, traversal, cursor preparation and key reconciliation. [Search](../../poc/0/search/src/lib.rs) reopens winners within that selection. [Observation](../../pillars/kor-data/src/watch.rs) follows its chosen source.

## When a contributor hosts an application

A contributor can consume the same capabilities it offers to another host. A registry needs Data before it can decide where a customer’s Data belongs. Give the registry an independent root and the cycle disappears.

```text
owner settings → control App → ordinary registry repositories
                                     ↓
identity + membership → contributor resolves an assignment
                                     ↓
customer App → session facts → ordinary Data, AI, Media or Storage
                                     ↓
                             family → native adapter
```

The link between the roots is the contributor’s decision. Neither root inherits the other’s ambient scope. `Module::local` controls which declarations another module can see. [App scope](../../core/kor/src/scope.rs) establishes where work runs. A contributor that only needs local declarations can stay in one root.

| Connector | Question for an independent author | Delivery |
| --- | --- | --- |
| Plain values, rules and bound questions | Can I reuse the same question without losing its input, grant or window? | R0, R2 |
| Recursive installation and assembly | Can I bring dependencies and offer a capability through the same public contracts? | R0 |
| Optional work and removal | Which declaration needs a physical column, a counter, or retention after delete? | [R0.1](../plans/realignment.md#r01--prove-what-disappears) |
| Inventory and scope | Who supplied this effective value at the last context change? | [R1 scoped settings](../../core/kor/README.md#let-a-contributor-supply-a-scoped-value) |
| Contributed dimensions | Which native inputs must change and which remain global? | [R2 slot bindings](../../poc/0/questions/README.md) and [delivery](../plans/realignment.md#r2-review) |
| Configuration as a capability | Can another author supply the same choice at sign-in or for one job? | [Effective choices](configuration.md) and [R3](../plans/realignment.md#r3-review) |
| Lazy operations | Can I inspect the same choice that execution will use without starting I/O? | [R1 operation inspection](../../pillars/kor-data/README.md#inspect-an-operation-before-it-runs) |

The [realignment reviews](../plans/realignment.md) follow these dependencies. A contributor can also consume the graph. The [registry](../../poc/0/registry/README.md) uses a second application root. [Training](../../poc/0/rehearsal/README.md) composes independently with the same product.

## From availability to an operation

[Semantic search](semantic-search.md) shows how an independent contributor consumes an existing managed selection and a scoped embedding provider. The [plain host](../../poc/0/search/app/Cargo.toml) needs neither AI nor search. Choosing semantic ranking adds both. An optional vector implementation consumes the same effective Data resource and an explicitly assigned index. The [experiment](../study/semantic-search/README.md) measures which work runs on a save, a cold search and a repeated search.

[KOR-ADR-019](contribution.md) guides new composition work. A visible declaration, a selected assembly and a fact in the executing scope are three different things. A bound consumer can receive the assembly and read the current facts. A receiver-only operation has no such argument. The [bridge investigation](../study/2027-01-01-architecture-review/bridge.md) explains why independent copies could disagree.

The root can now request `context_from::<T>()`. [Validation](../../core/kor/src/compose/catalog.rs) requires a single fixed visible assembly. [Build](../../core/kor/src/compose/assembly.rs) shares that allocation with the root before installation callbacks. A repeated request selects the same fact. A competing root fact is an error. LinqR can query `app.capabilities().query(|c| c.context)` to see these selections. Visibility, startup and runtime demand remain separate.

A nested fact of the same type shadows a scoped read without changing a bound input. A captured pre-build scope keeps its snapshot. Use private types for invariant state. [Data](../../pillars/kor-data/src/lib.rs) also checks the registration identity of public model rules. [Media](../../pillars/kor-media/src/previews.rs) takes a bound renderer and reads only the display at use.

A module can remain installed for the life of the host while its list of resources changes. One resource can serve many sessions. One session can need several resources. Core supplies installation, scope, demand and ownership. The [owner of each decision](open-decisions.md#give-a-decision-an-owner) supplies its convention and interprets contributions.

This is the target dependency graph. Dashed edges show optional contributions. [Any contributor can supply settings](open-decisions.md#supply-an-ordinary-setting-in-scope) within the scope of its work. A capability can use its own conventions when no other contributor supplies a value.

```mermaid
flowchart TD
    Installed["F7.1 + F11–12 · installed provider kinds"] --> Inventory["Configured resources and provisioning options"]
    Owner["Solution owner"] --> Inventory
    Entry["Local call, sign-in or authorized job"] --> Facts["F7 · environment scoped to this work"]
    Request["Operation and explicit choices"] --> Choose["Capability owner · resolve applicable choices"]
    Entry -.-> Contributors["Independent contributors"]
    Request -.-> Contributors
    Inventory -.-> Contributors
    Contributors -.->|Applicable facts| Facts
    Baseline["F2 · conventions and optional deployment settings"] --> Settings["Effective settings for this scope"]
    Control["Optional control plane · operator choices"] -.-> Contributors
    Contributors -.->|Supplied values| Settings
    Settings --> Choose
    Facts --> Choose
    Inventory --> Choose
    Choose --> Data["Data · source, container, fields and obligations"]
    Choose --> Others["Storage, Media or AI · own choices"]
    Partition["Built-in partitioning when in use"] -.-> Data
    Data --> Demand["F6–7 · acquire what this use needs"]
    Others --> Demand
    Demand --> Use["Execute within the binding and release"]
```

Core defines typed settings and carries the environment for each operation. A load balancer can choose an endpoint for one operation. A CQRS contributor can select a read model for a query. Neither needs a login. The receiving capability reads its usual settings. In this design the resolver [logs the source](open-decisions.md#where-did-this-setting-come-from) when the choice is known. Bootstrap can describe possible overrides before a session exists.

In a solution that opts into [Tenancy](tenancy.md#data-reads-its-ordinary-settings), the solution’s independent control plane holds memberships and grants. Tenancy verifies membership at admission and supplies ordinary session settings. An explicit address belongs to the requesting author. A database connection establishes no customer identity.

Each capability resolves its own choices. An image operation can go straight to Media. A History contributor can use Data's partitioning and inherit the original scope. Neither needs a common routing service. An allocation can also determine which deployment accepts a request. No request needs to provision the whole inventory.

The [next review](../plans/delivery.md#recurring-architectural-review) should start with a consumer that works alone. Add a contributor through the same public contracts available to an outside author. Trace the new decision through a second consumer. Change the decision for one operation and then remove the contributor. Check which work, settings and dependencies disappear and what happens to any existing data.

## Four stars, one entity operation

> A second company is joining the support desk. It has its own database. Give both companies a triage queue.

Both customers should be able to run the same code to correct a ticket.

```rust
let mut ticket = Ticket::get(id).require().await?;
ticket.subject = corrected_subject;
ticket.save().await?;
```

These three lines ask for a plain `Ticket` and a save. They need a configured writer in the current implementation. The goal is for conventions to supply all routine setup. The [four stars from Koan](#source-evidence) suggest four ways to test whether independent authors can extend this operation without changing those lines.

| Capability | What to trace | Where work remains |
| --- | --- | --- |
| Entity and provider choice | [Direct dependencies](../../poc/0/databases/README.md) offer adapters. SQLite supplies an executable-based default. | The host still declares the managed model. |
| Contributions in scope | [Data mapping](../../pillars/kor-data/src/container.rs) combines names and optional discriminators. A [session](../../poc/0/registry/tests/registry.rs) supplies settings. | [Removal](../../poc/0/databases/tests/isolation.rs) restores the original application choices. |
| Data operations | [Reads and writes](../../pillars/kor-data/src/record.rs) use the executing scope. [Administration](../../pillars/kor-data/README.md#make-storage-available) needs the same mapping. | Test every applicable contribution through provision, verify, query, write, audit and transfer. Exercise the same resource through [vector ranking](capability-families.md#one-provider-can-have-several-adapters). |
| Publication | A [named view](../../poc/0/relational/tests/tickets.rs) can select a triage answer. | [Serving](../study/serving.md) is proposed. Let a team publish the resource or just a view and an action. Each channel can use the operation directly. |

The arrows show the intended dependencies. Dashed edges represent optional work. A local application can save without a listener, published resource or control plane.

```mermaid
flowchart TD
    Request["Caller · operation and explicit choices"] --> Data["Data · resolve this use"]
    Context["Scope · applicable facts and settings"] --> Data
    Inventory["Available providers and resources"] --> Data
    Extension["Independent contributors"] -.-> Context
    Extension -.-> Names["Framework · compose resource names"]
    Extension -.-> Rules["Combine declared rules and host contributions"]
    Model["Domain · fields, keys and predicates"] --> Rules
    Model --> Query["LinqR · question or projection"]
    Query --> Data
    Rules -.-> Data
    Data --> Names
    Names --> Mapping["Family · map tables, collections and indexes"]
    Data --> Mapping
    Mapping --> Adapter["Adapter · native operations, validation and limits"]
    Adapter --> Read["Read a value or view"]
    Adapter --> Write["Write under the requested contract"]
    Adapter --> Admin["Verify or provision when requested"]
    Tx["Author requests one commit"] -.-> Write
    Read --> App["Local application or job"]
    Write --> App
    Read -.-> Watch["Watch the permitted answer"]
    Write -.-> Work["Declared durable consequence"]
    App -.-> Offer["Choose an audience and publish"]
    Offer --> Web["HTTP"]
    Offer --> Tools["MCP"]
```

A declaration can have several consumers. A [presentation hint](../../core/kor/README.md#mark-a-field-for-a-delivery-contributor) can guide a response. A predicate can run on a local value or supply a query. A [host](../../poc/0/records/tests/model.rs) can combine model checks with its own rules. A [permit](../../poc/0/document/tests/embedded.rs) can limit the fields an operation may select. Each owner decides what its input means. One use grants no rights to the others.

### What changes when a branch joins?

1. **Edit business data.** An agent filters tickets by area. [Changing East to West](../../poc/0/relational/tests/branches.rs) edits a property of one ticket. A supervisor may ask about both.
2. **Choose independent partitions when needed.** Ticket 42 can identify a different record in each. The [executing scope](scope-and-destinations.md#where-the-ticket-came-from-and-where-it-goes) decides which one a save creates or replaces. A move explicitly requests an atomic transfer.
3. **Offer the application to another company.** A solution can add Tenancy independently of either choice. The control plane establishes the session's assignments. Data and Storage inherit the decisions that apply to each operation.
4. **Choose what others can do.** A supervisor may assign a ticket without general edit rights. The application chooses the audience, inputs and permitted answer. Web and MCP supply delivery.

[Foundation handoff](../plans/foundation.md#from-a-scope-fact-to-an-entity-operation) · [P8 decisions](../plans/prototype.md#p8-architectural-review) · [Four open questions](../plans/prototype.md#what-p7-hands-to-the-four-stars) · [M0.3 composition trials](../plans/delivery.md#composition-in-m03) · [M1 publication trials](../plans/delivery.md#the-entitycontroller-test)

## What a caller can predict

Start with a request. “Show me a proof” and “keep the artwork” can use the same picture. Only the second asks for a write. Under [law eight](../../VISION.md#make-intent-executable-in-practice), a caller should be able to tell which work an expression requests, even when several contributors cooperate.

This graph follows **operations**. An arrow points from a supplied capability or result to a consumer. A working path through ordinary Rust needs no module registration. The [Studio example](../../poc/0/studio/README.md) explores how much setup the application needs to save an original.

```mermaid
flowchart TD
    Supplied["Use my PNG"] --> Picture["Media · Picture"]
    Answer["Ask the chosen model"] --> Draw["Illustrator · draw pixels"]
    Draw --> Picture
    Picture --> Render["Poster · render a page"]
    Picture --> Save["Media · save an independent Artwork"]
    Picture --> Composition["Data · save the Poster with its picture"]
    Render --> Release["Marketing · render first, then save the artwork"]
    Save --> Release
    Release --> Press["Press · prepare an HTML figure"]
    Choice["Host chooses an authorized store"] --> Catalog["Host binds the Artwork catalog"]
    Catalog --> Save
    Choice --> Binding["Separate Poster binding"]
    Binding --> Composition
    Save --> Check["Data resolves the writer for this request"]
    Catalog --> Check
    Catalog --> Verify["Relational checks installed layout and writer on request"]
    Approval["Host approves creation"] --> Create["Relational provisions a missing table"]
```

[The exhibit](../../poc/0/exhibit/src/main.rs) supplies a catalog explicitly. [Press](../../poc/0/press/src/lib.rs) can format the result after the host closes. Saving a Poster is an independent operation. [Sound](../../poc/0/sound/README.md) reaches Data through a value and a blob without depending on image processing.

The design gives the cataloged media item and its immutable bytes different IDs. Replacing an image creates a new media ID and a new storage ID. A caller can update a poster to refer to the replacement. The original ID still means the original bytes. [Picture::save](../../pillars/kor-media/src/library.rs) currently constructs an independent Artwork and asks for a strict insert. Check the full [storage and media lifecycle](../study/value-placement.md) separately before treating those identity guarantees as implemented.

### Where to look for the next missing connection

| If the author says… | Who has the facts? | What to prove |
| --- | --- | --- |
| “Render this picture.” | Poster owns layout. Media owns opening a picture. | Fresh pixels need no running host, generator or writer. A stored picture uses its recorded reader. |
| “Use press unless I choose another gallery.” | Marketing offers a preference. The caller can override it. Data resolves the requested name and the family checks the binding. | [P7.2](../plans/prototype.md#p72-results) checks the same behavior with a recording. A missing name fails. A lost reply requires reconciliation in the chosen gallery before a retry. |
| “Make this operation available in my app.” | The contributor knows the typed inputs. The host knows approved routes. Only a family understands its physical schema. | [Studio](../../poc/0/studio/README.md) renders a proof without a catalog. [Data resolves the writer on use](work-and-outcomes.md#let-the-operation-speak-for-itself). Hosts can independently require readiness. |
| “Explain why my request failed.” | The operation owns its refusal. The scope knows whether work ran. The host knows the chosen input and origin. | Preserve the exact recoverable proposal, identify the author's next decision and keep an unknown commit distinct from a refusal. |

This changes how we [revisit the foundation](../plans/foundation.md#revisit-the-foundation-from-the-call-site). Begin at the public call and walk backwards until an author has to repeat a decision. Try the fix there. A graph of declarations can explain explicit inputs. It cannot infer which functions a Rust body will call. Importing an image type must never authorize inference or schema creation.

## Compose one result at a time

> I have a poster ID. Give me a small proof.

Use ordinary operations first. The entity read returns a plain Poster. Rendering yields pixels that the caller can borrow again.

```rust
let poster = Poster::get(id).require().await?;
let page = poster.render().await?;
let small = thumbnail(&page, 320)?;
let large = thumbnail(&page, 640)?;
```

A consumer can also begin with an uploaded image, reuse the same thumbnail function and finish without a database. [Sound](../../poc/0/sound/tests/inspection/preview.rs) has a similar choice between opening once and repeating a decode. Keeping the result matters when the next consumer needs two derivatives.

The [pipeline experiment](../study/2026-12-31-intent/pipeline-probe.md) tried local extension traits to pass the successful result of one future to another. Each step can preserve the input lifetime and report its own failure. The [caller comparison](../study/2026-12-31-intent/README.md#could-one-await-be-enough) records the extra imports and ownership costs. Those chains are experiments. They establish no transaction or background work.

| Request | Where the decision belongs |
| --- | --- |
| Limit which rows can leave a store | A supported LinqR question and any applicable grants, checked before execution. |
| Keep a changing answer | A watch with an owner, a baseline and a defined response to gaps. |
| Capture every occurrence | A source with the required continuity and delivery guarantees. |
| Continue after restart | Durable work and a recovery decision at the effect boundary. |

## From a Cargo choice to a running app

**[F7.1](../plans/foundation.md#f71-verification).** Adding a contributor can change the application's manifest and leave `main.rs` alone. A command can opt into conventional composition with `kor::main!();`. A host that owns its runtime can choose `kor::app!()` or supply ordinary modules explicitly. All three paths lead to the same resolver, installation scopes and cleanup. See the [launch and embedding guide](../../core/kor/README.md#start-an-application) and the [original design study](../study/2026-12-31-bootstrap/README.md).

| Question | Who answers it? |
| --- | --- |
| What can this binary use? | Cargo determines the available dependencies for this target and feature set. |
| Which contributors did the author choose? | The opted-in launcher reads active direct dependency keys such as `kor-web` and `vendor-kor-payments`. The host can narrow or replace its choices. |
| What can a contributor supply? | Its typed entry point declares offers and public prerequisites. The contributor chooses which helpers stay local. A family can supply inherited behavior. |
| What actually loaded here? | Successful composition yields one inventory row per participating module installation in this root. A rejected candidate has a diagnostic instead. |
| Which implementation answers this call? | Typed inputs, visibility and explicit choices determine the answer. A provider can be installed without being selected. |
| Which resource does that implementation use? | The [planned Data convention](open-decisions.md#choose-a-provider-and-a-resource) can elect a provider or use an explicit default. Each provider may serve several named resources. The choice still has to honor the active scope and any existing allocation. |
| What is running and can it serve? | Demand, current owners and separate readiness observations supply the evidence. Publication and caller permission are independent decisions. |

This gives a direct dependency and a transitive dependency different meanings. The author can request SQLite alone. Its contributor can deliberately compose the Data and Relational capabilities it needs. A library used privately by SQLite gains no application-wide role merely by being linked. An integration can recognize complementary offers within the same host. Explicit developer choices still prevail.

## What a module author needs

A contributor can offer a value with `Module::new().with(value)`. For a calculation, `.with(provide(calculate))` lets the Rust parameters name the inputs. Export `pub fn module() -> kor::Module` to participate in the Cargo convention. An explicit host can call any ordinary factory. No startup method, descriptor or runtime selection is required.

| When the contributor needs to... | What they add | What the host decides |
| --- | --- | --- |
| Publish more than one interface | `from Index::build;` inside `kor::module!` and the role implementations | Provide settings, choose a branch and request a role. |
| Keep a helper private | `.local(helper)` | Where to install the module and which public offer to choose. |
| Offer a setting | A typed `Setting` with its convention | Supply deployment values, pin a choice or accept the convention. |
| Open something fallible | `acquire(open)` | Request it for a call or at startup. |
| Share a live resource | `Shared` for leases or `managed` for host cleanup | Supply the executor, drive the work and finish shutdown. |
| Keep a question open | `watch` and a reaction in a running scope | Choose the lifetime, time source and response to an outage. |
| Add a startup message | A `BootSection` with the `report` feature | Read the report, render it or leave it alone. |

The [host operation](../../core/kor/src/compose/lifecycle.rs) owns the order of startup, the application body and shutdown. Without it an embedder returning early with `?` could skip asynchronous cleanup. [`app.launch(body).await`](../../core/kor/README.md#use-your-own-runtime) leaves polling to the caller. [`kor::main!`](../../core/kor/src/launcher.rs) also chooses conventional modules, prints the optional report and drives the future. If reporting fails before startup, the launcher shuts down installed owners. A caller choosing separate `start` and `shutdown` retains control over retries and deadlines.

### What each feature costs

The [subtraction check](../../scripts/check_subtraction.py) inspects a single consumer at a time. Asking for every workspace member together can hide a dependency introduced by a renderer. The [manifest](../../core/kor/Cargo.toml) and [lockfile](../../Cargo.lock) pin the graph used for these checks.

| Choice | Responsibility and dependencies |
| --- | --- |
| Explicit composition | Rust owns function types, borrowing, futures and destruction. KoR resolves offers in their installation scopes, keeps choices and owns work. The sole direct dependency is `linqr` with defaults off for inspectable questions. Its derives run on the build host. |
| `report` | Static sections and a replaceable renderer over existing inventory. No new dependency. |
| `discovery` | [`kor-macros`](../../core/kor-macros/Cargo.toml) reads Cargo manifests with `toml_edit` and generates typed calls with `syn`, `quote` and `proc-macro2`. That work stays on the build host. |
| `toml` | Adds `toml_edit` with parsing enabled to read a deployment document in the application. Its syntax and table support come from `toml_parser`, `toml_datetime`, `winnow` and `indexmap` with `hashbrown` and `equivalent`. In-memory settings work with this source file removed. |
| `policy` | Enables `linqr/policy` for the model's own checks. Data can assemble rules without enabling the domain macros. |
| `entity` | Adds `policy`, the domain attributes from `kor-macros` and UUID v7 generation. The [domain alone](../../poc/0/domain/Cargo.toml) builds without a store or runtime. |
| `watch` | LinqR's `router` and `policy` features supply event matching and shared rule methods. `linqr-stream` compares keyed answers. Its stream support uses `futures-core`, `futures-util`, `futures-task` and `pin-project-lite`. KoR owns admission, sharing and release. |
| `launcher` | Combines discovery and reporting with `futures-executor` for the native entry point. Its futures support also uses `slab`. A host supplying its own executor can omit the whole feature. |

An adapter owns its native operations and limits. Pillars own persistence, message delivery, transport and media semantics. The [F11 checks](../plans/foundation.md#f11-verification) need none of those packages, Koi or S².

## What a module brings

A module is an independently composable unit of functionality. The author supplies what it contributes. KoR needs to identify that contribution in its composition and should derive the identity wherever it can. Two installations of one definition may have different names, settings and owners.

A module can supply a value or convention, consume an operation, announce occurrences or compose other modules. A calendar needs no startup hook. The application can contribute domain work through the same contracts as a library.

For F7.1, keep three things separate.

- **Description.** A plain optional `ModuleDescriptor` carries data such as name and description. Empty fields stay empty. A reader can use the contributor's Cargo metadata for display without calling the factory. Preserve package identity, dependency alias, installation path and display label separately.
- **Roles.** A contributor can offer ordinary functions or implement several interfaces on one type. Each role belongs to the crate that understands it. The [role block](../../core/kor/src/roles.rs) publishes only the implementations it encloses. Unrelated traits such as `Display` stay private.
- **Ownership.** Each installation owns its state. Health and Payments can see the same connection through different typed views. Releasing one view must never shut down the others. A second installation gets a fresh owner. The [existing lifecycle](#what-travels-with-the-work) gives an owner one cleanup responsibility.

## How contributors fit together

The [external journal](../../core/kor/tests/regions/regions/src/journal.rs) offers three ways to use one account. Supplying an opening balance adds one input to the journal. The application can post, read a balance or count entries without knowing the private owner type.

```mermaid
flowchart LR
    A["Local value, setting or provider"] --> B["One checked constructor per installation"]
    B --> C["One owner on first demand"]
    C --> D["Post"]
    C --> E["Balance"]
    C --> F["Entries"]
    B -.-> G["Explain selected inputs"]
    C -.-> H["Observe ownership and close once"]
```

[Build checks](../../core/kor/src/compose/catalog.rs) follow the signature even for a dormant role. A cycle, missing required input or call-time choice inside that signature cannot be repaired by the first request. A call can still select which already configured journal to use. Inspection follows the role to its owner and from there to the declared inputs. All three roles share the same cleanup order.

### Which connections can an author reuse?

| Author's intent | Existing capability | Next question |
| --- | --- | --- |
| Let several operations use a value | Typed binding and local offers | Can an external contributor express its need with an ordinary parameter? |
| Publish several interfaces on one instance | F11.1 constructor and role projections | Does removing a prerequisite reach every selected use without inventing additional inputs? |
| Let independent crates extend one target | F12.1 `assemble` accepts an empty slice and gives the target each visible declaration and its origin | Can a second host use the result without repeating the contributor list? |
| Interpret one fact in several places | `Scope` carries typed values across work | Which requirements need to be visible before a consumer runs? |
| Explain an application's choices | Detached LinqR rows and an optional reader | Can the host explain a selected fallback and its consequences without rendering a report? |
| React to a change | Each watch keeps its own filter over a source | Can another author reuse the source without changing the publisher? |

[F12.0](../plans/foundation.md#f120-verification) exercised the existing public contracts. The [regional key and path](../../core/kor/tests/extensions/tests/context.rs) require no new scope machinery. The host and command target both need information before installation. [F12.1](../plans/foundation.md#f121-verification) gives each author access to the facts they need.

- A target calls [`assemble(menu)`](../../core/kor/README.md#combine-declarations-before-startup). The existing catalog selects the literal inputs visible at that installation. The target's function gets a slice with their origins and returns one owned result. It can accept zero declarations. The target defines conflicts and meaningful ordering.
- An embedding host can use [`build_if(review)`](../../core/kor/README.md#review-choices-before-installation). It sees the resolved choices and their origins after assembly, while every owner is still unattached. The host has no need to run a fallible acquisition just to inspect its route. A successful review installs that same composition. Plain `build()` skips the snapshot.

The [combined host](../../core/kor/tests/extensions/tests/combined.rs) uses the graph in both directions. Its chosen destination yields an advisory even with reporting off. Removing a contributor changes the menu. The key command still answers in the caller's region. Only a rebuild tells the host which verbs the menu author retained.

Assembly works on definitions. `provide`, `acquire` and role constructors remain demand-driven. A contributor can use `Scope` to interpret a request when the work runs. No one needs to pass a region through the catalog to get it to both consumers.

### Where the foundation ends

[Removing both command contributors](../plans/foundation.md#f123-verification) leaves the host able to assemble an empty table. Core needs no region, tenant, business rule or transport choice. [PoC 0](../plans/prototype.md) asks which decisions Data, Media and the next contributor can supply through public operations.

[Entity construction](../../core/kor/README.md#give-a-model-an-identity) can use an explicit key or a generated ID. LinqR supplies typed questions and local predicates. [Data](../../pillars/kor-data/src/lib.rs) assembles the applicable rules for a managed model in each host. A model can have no rules. The [generic host example](../../poc/0/records/tests/model.rs) adds one check to a model in one host while leaving another host alone.

### What a managed save needs

| Request | Dependencies | What the caller can omit |
| --- | --- | --- |
| Validate a proposal locally | The value and the rules the caller wants to check | A database and its driver |
| Read a value or projection | A question, the source for this scope and a supported translation | A writer |
| Save | The proposed fields and key, applicable contributions and a writer at execution | A prior read |
| Insert | The same inputs and strict creation at the chosen destination | An exploratory query for a collision |
| Save several things as one change | The author's [transaction](work-and-outcomes.md#a-transaction-adds-one-promise) and an owner that can commit all participants | A special multi-record method |
| Change providers for a fresh store | A compatible family implementation and the native adapter | The previous provider's driver |

**A save follows the scope where it runs.** [Record operations](../../pillars/kor-data/src/record.rs) take and return plain entity values. `.save()` and `.upsert()` create or replace the live value at that key. `.insert()` refuses an occupied key. An older copy can overwrite later edits, including fields the author left alone. A protection such as comparing a GUIDv7 `last_updated` value needs an owner who requests it and a writer capable of enforcing it. The design leaves the conditional API open.

The [placement example](../../poc/0/partitions/tests/routes.rs) chooses a store for each operation. The [partition example](../../poc/0/databases/tests/transaction.rs) saves under the same key in a different partition, then exercises an explicit move. Selecting a new default does not migrate data. A [whole-store handoff](../../poc/0/partitions/tests/managed_handoff.rs) needs an inventory, control over writers and a plan for pending work.

Optional behavior has its own dependencies.

* [Uniqueness](capability-families.md#one-declaration-through-the-rings) needs a constraint or an equivalent enforcement path covering the requested population. [Staffing](../../poc/0/staffing/src/lib.rs) chooses a reference and count limit. The family must check the affected parents at commit, even when a caller can see only part of that population.
* [Retention](../../poc/0/archive/src/lib.rs) can change what deletion means and which records a query returns. A separate [comparison](../../pillars/kor-data/src/record/comparison.rs) can show the permitted fields of a proposal and the current value. It confers no protection on a later write.
* An [ordered lookup](../../pillars/kor-data/src/record/lookup.rs) keeps the first position of each distinct requested key. A family that splits a promised snapshot across statements must [keep that snapshot](../../poc/0/relational/tests/snapshot.rs). A [restricted read](../../pillars/kor-data/README.md#restrict-a-read) applies the selected grants to the question.
* A [durable reaction](../../poc/0/relational/tests/reactions.rs) can ask the writer to record work alongside a change. A [live queue](../../poc/0/live/README.md) can refresh on demand without a worker. Each has an independent owner. A [preview example](../../poc/0/previews/src/lib.rs) chooses to check the requested image before attaching a derivative. Other authors can keep derivatives by their source image ID.
* [Managed binary content](../../pillars/kor-data/src/blob.rs) can defer reading bytes until the caller needs them. A [gallery preference](../../poc/0/marketing/src/lib.rs) and [recording archive](../../poc/0/sound/tests/inspection/archive.rs) can both use the public choice of destination. A caller's explicit choice wins. A contributor can supply a preference and the host a fallback. Reject an unavailable explicit destination.
* [External storage](../study/value-placement.md) introduces independent ownership. A failed catalog write can leave stored bytes behind. Cleanup requires evidence about all remaining references. A checksum can detect a damaged object. Keeping an immutable identity and deciding how long to retain the object are separate responsibilities.
* [Vector search](../../families/kor-data-vector/src/lib.rs) needs a space, a comparison and eligible candidates. Data can reopen ranked IDs in the applicable scope. The [vector family](capability-families.md#one-provider-can-have-several-adapters) supplies the physical name. A fixed comparison space cannot follow dynamic mappings. Two PostgreSQL bindings can share a server and still use independent transactions.
* [Caption search](../plans/prototype.md#p6d-local-inference-evidence) combines an image description with a text embedding. The application chooses which text to index and when. A well-formed model reply can still misdescribe the image.

## App establishes the root scope

`App` is the KoR host. Creating one establishes the starting scope for its composition and gives the application an owner for the work it will run. A process can host several independent apps. An empty app needs no executor, service loop or connection.

The composition starts with `App::builder()`. The builder carries this same root through `build()?` into a validated `App`. The original `Plan` name remains an alias. See [how the public API evolved](../study/2026-12-31-bootstrap/README.md#review-of-f0-through-f7).

Consider an accounting tool that also ships as part of an ERP. Both hosts can use the same definition.

```rust
let accounting = || Module::new().with(Invoicing).with(Taxation);
let erp = || Module::new().with(accounting()).with(Inventory);

let standalone = App::builder().with(accounting());
let suite = App::builder().with(erp());
```

The closures illustrate ordinary Rust factories. Each call supplies fresh values, so reuse requires neither cloning a module nor transferring a live host. The same `.with(...)` composes children in either role. Constructing an `App` establishes a root. Passing an existing app as a value keeps its contents under that separate root.

| Question | Answer in the example |
| --- | --- |
| What can I prepare without a host? | The accounting and ERP definitions, including their nested contributions. They carry no application scope. |
| Where does Invoicing participate? | Once under Accounting in `standalone` and once under ERP and Accounting in `suite`. Each installation has its own owner and path. |
| Which scope does Invoicing inherit? | The enclosing scope. In this example every installation in `suite` shares its root, regardless of nesting depth. |
| Who owns a listener declared by Invoicing? | The installation in the app that registered it. Dropping `standalone` leaves the listener in `suite` alone. |

The module path tells you who contributed a value. The scope tells you which surroundings apply when you use it. Wrapping Accounting in ERP changes the path while preserving the enclosing scope. A deliberate narrower scope, such as a temporary destination for a save, changes the applicable defaults within that boundary. It preserves the root and cannot grant access.

Creating or inspecting an app never selects it as the current application. Execution enters the chosen host's scope for the duration of the call. A nested call into another host returns to its caller's scope, including on error. A root identifies where work belongs. It provides no caller identity or permission on its own.

The [F0 development graph](../plans/f0-root-scope.md) tests these relationships before startup. Calling `.build()` on the builder validates the fixed plan and returns the host. A consumer or an explicit startup obligation creates demand under [law seven](../../VISION.md#demand-driven-activation-in-practice). An embedding program can supply the executor when work needs one.

## Three views of one application

```mermaid
flowchart TD
    subgraph Definition
        M["Direct local Cargo keys on an opted-in host"] --> A["Typed module entries and static descriptors"]
        X["Explicit composition and application-owned work"] --> A
        A --> B["Offers, roles, prerequisites and local helpers"]
        A -.-> T["Describe available modules without constructing owners"]
    end
    subgraph Composition
        R["App establishes one root"] --> P["Install modules in the inherited scope"]
        B --> P
        P --> E["Resolve choices and validate fixed requirements"]
        C["Explicit choices and settings"] --> D["Effective configuration with origins"]
        D --> E
        E --> F["Selected bindings and reasons"]
        F --> F1["Targets combine visible declarations"]
        F1 --> F2["Optional host review of fixed choices"]
        F2 --> F3["Attach owners after acceptance"]
        E --> E1["Check each private owner's fixed inputs"]
        F3 --> S["Participating modules and provenance per installation"]
        S -.-> V["Optional banner or other public reader"]
    end
    subgraph Runtime
        N1["Native entry point"] --> N2["App::launch"]
        N3["Embedding host"] --> N2
        N2 --> G["Call, reaction or startup obligation"]
        G --> H["Demand in an execution scope"]
        R --> H
        F3 --> I["Acquire required resources when permitted"]
        H --> I
        E1 --> I2["Construct once per installation"]
        H -->|First request for a role| I2
        I2 --> J
        I --> J["Observe readiness and execute"]
        I --> R1["Contributor chooses whether to retry a failed open"]
        R1 -->|Signal and continuing demand| I
        H --> O["Scope owns work until its lifetime ends"]
        O --> W["First demand establishes a silent baseline"]
        O --> U["Contributor hands off a guard"]
        U --> L
        J -.-> W
        W --> D1["Buffer changes while the expression completes"]
        D1 --> N["Compare membership for each key"]
        N --> K
        F --> A1["Which inputs lost every selected route?"]
        W --> A1
        A1 --> N
        N --> T1["Has this key matched continuously?"]
        T2["Explicit clock in the declaring scope"] --> T1
        T1 --> K
        J --> K["Deliver to current owners"]
        K --> L["Release work after its last owner leaves"]
        O --> D2["Close admissions and drain work before cleanup"]
        N2 -->|Body returns or startup fails| D2
        D2 -->|Done| L
        D2 -->|Deadline| D3["Report outstanding work and allow resumption"]
    end
    S -.-> Q["Explain current choices and resource use"]
    F -.-> Q
    J -.-> Q
    O -.-> Q
    L -.-> Q
    Q --> Q1["Who loses their last selected route?"]
    Q --> Q2["Which rows would a new rule add or remove?"]
```

Read the graph in both directions. Starting with a declaration, ask which operations could use it. Starting with an open resource, ask which consumers still need it and why this implementation was chosen. F7.1 adds the conventional inputs and inventory. The [retained program](../../scripts/subtraction/retained.rs) also works with the launcher and banner removed.

### Count modules once

`app.modules()` is a detached LinqR snapshot of the modules installed in this host. One package installed twice has two paths. One installation offering five interfaces has one row. Include a participating module even when it has no descriptor, no public roles or no active work. The root app supplies the heading. An application-owned module installed under that root gets its own row. A plain value, a role view and an unused candidate each add zero rows.

The [structural snapshot](../../core/kor/tests/inspection.rs) is available as `structure()`, including groups and values. Borrowed `installations()` still exposes declaration sites. F7's `capabilities()` can call an owner's `status()`. The [inventory](../../core/kor/src/inventory.rs) derives its rows from placements and static descriptions, skipping that call. The [inventory experiment](../study/2026-12-31-bootstrap/evidence.md#a-detached-module-inventory) illustrates how the counts differ.

The [bootstrap report](../../core/kor/README.md#see-what-loaded) is an optional reader of this public snapshot. A CLI, IDE, MCP tool or independent renderer can ask the same question. Pillars may supply their own sections. Rendering the list creates no demand for the listed services. Muting a renderer changes no installations. Removing a separately installed renderer removes its own row and leaves the other modules alone.

| Concern | Decision | Evidence to keep |
| --- | --- | --- |
| Composition | Which modules participate here? What do they offer or require? | Definition, installation, relationship and origin. A Cargo feature establishes compiled availability. |
| Configuration | Which explicit choice or convention applies? | Source, effective value when safe to display, and reason. Keep missing, disabled and malformed inputs distinct. |
| Lifecycle | Who needs this resource? What may run now? | Actual owner, dependencies, readiness, failure and outstanding work. |
| Execution | Whose operation is this and which facts travel with it? | Owning app, inherited scope, caller authority, deadline and cancellation boundary. |
| Introspection | What can a human or agent establish? | The decisions execution used, known consumers and any gaps in the evidence. Inspecting a plan must leave dormant sources closed. |

## How an installation participates

Ask the contributor what a function needs. Ask the host which modules should meet those needs. [F3](../plans/foundation.md#f3--compose-independent-modules) takes dependencies from ordinary Rust parameters. [F4](../plans/foundation.md#f4--publish-an-inspectable-plan) lets the host inspect its choices. [F6.1](../plans/foundation.md#f61--reconcile-wave-1a-composition-seams) lets the same definition live in several places and answer differently in each.

A module can [keep inputs local](../../core/kor/README.md#keep-inputs-local) with `.local(x)` or `.locals([a, b])`. An exported report can use its own private ledger even when another region requests the report. Each provider resolves its inputs where it was installed. `.with_all([a, b])` shares both children wherever the parent is visible. The host can inspect the whole tree. Locality controls discovery and gives no security guarantee.

The plan visits parents before children. Each subtree occupies a contiguous range of installation IDs. An offer inherits the innermost local boundary, so checking visibility takes one range check against the consumer's location. The type index and these boundaries supply the candidates for both binding and inspection. The plan keeps fixed decisions and derives candidate lists when asked.

For a single `&T`, ambiguity needs an explicit choice. A name such as `"accounting/payables"` starts at the declaring module. Each segment must be nonempty and cannot contain `/`. A named group suffices if exactly one visible offer matches inside it. A host can replace a nested default. Two choices at the same scope must agree on the installation. `Vec<&T>` still gets every visible offer. A [setting](../../core/kor/README.md#resolve-a-setting) also enters through an ordinary typed parameter. A host pin takes precedence over nested defaults. Inspection can show the source without exposing the value.

`defer::<T>()` leaves the choice to each caller. At least one visible named offer must have a route through all its prerequisites at build time. Other offers can stay dormant. Each call must name its choice, even if only one works. Its binding owns that answer. Two calls can use different ledgers without rewriting the plan.

To [ask about a change](../../core/kor/README.md#ask-about-a-change), start with `app.of::<Ledger>().consumers()` or `app.if_removed("storage")?`. A declared input can have several candidates, a fixed answer, an absent optional answer or a choice still to make. `app.edges()` exposes the same facts as LinqR rows, one per declared input or explicit requirement. A removal preview traces the affected fixed consumers and checks surviving commitments with that branch excluded. It runs no providers and leaves the running host alone. Future calls and live availability require their own evidence.

An integration can become available once both its inputs are present. Its availability still leaves the application free to decide whether to use it. Demand travels upstream through the chosen dependencies. Release travels back through the work they own. A pair of dormant watches cannot keep each other alive.

## Who holds the work

F7 [restores the environment on exit](work-and-outcomes.md#a-scope-can-finish-work). [Data](../../pillars/kor-data/src/transaction.rs) owns transaction outcomes and finalization. [Relational](../../families/kor-data-relational/src/transaction.rs) holds one session and isolates individual operations. A recoverable save can fail without ending the transaction when the caller handles it. [Transaction handlers](work-and-outcomes.md#a-handled-error-belongs-to-the-application) distinguish escaping errors, explicit rollback, confirmed outcomes and final cleanup. An outbox can preserve a durable consequence across process loss.

[F5](../plans/foundation.md#f5--establish-demand-and-ownership) gives a provider two ways to offer a function that returns `Result<T, E>`. With `provide`, the consumer handles the result. With `acquire`, the consumer asks for `&T`. A failure reaches the owner of the attempt before the consumer runs.

`app.run(f)` owns a finite call. `on_start::<T>()` commits the host to obtaining `T` when the application explicitly calls `app.start()`. Build validates both the selection and its prerequisites without invoking runtime providers. Contributors can assemble plain declarations during build. Startup acquires its requested roots together. Only a successful attempt passes ownership to the host. This gives the application a retry point without exposing a partly started host.

After startup, an operation can borrow a retained result and acquire another input for this call alone. Failure releases only the values this attempt acquired. Dependents drop before their prerequisites. A binding's dependency list stops at a value already held by the host. The plan's `startup` and `retained` facts show which installations the host requested and which provider results it owns. Neither implies readiness or authority.

[F6](../plans/foundation.md#f6--share-a-resource-safely) lets an author install a `Shared<T, E>` like any other value. Selecting an installation selects the owner. The author decides which requests are compatible by giving them the same owner. Type equality alone says nothing about whether two callers may share credentials, data or a connection.

The first caller to poll a lease request starts acquisition. The owner keeps the pending operation, so a different caller can finish it. Overlapping users share the result. The last release closes it. A pending asynchronous close has to finish before the next open. The host supplies the executor.

## What travels with the work

**The active scope owns work by default.** A function can declare a reaction and return. Its caller's execution scope keeps listening. A different contributor can supply the question. A capability question bound to one host cannot silently move to another.

A request chooses a destination. A shared listener belongs to an office. Either may use the same application clock. Canceling a request should leave the listener in its office and the next request free to choose another destination.

| Owner | Author's choice | Lifetime |
| --- | --- | --- |
| Host | `App::builder().context(clock)` | The root supplies defaults to its operations and installations. Another app has its own root. |
| Installation | `Module::new().context(office).with(managed(listener))` | The listener sees its installation path and enclosing context during open, observation and cleanup, whoever drives the poll. |
| Operation | `app.scope(work).with(destination)` | The choice follows that future. Nested work in the same host can narrow it again. Returning, unwinding and cancellation restore the previous scope. |
| Call | `app.run(f)` or `binding.run()` | Each call has its own lifetime. An ordinary Rust helper invoked by `f` shares that lifetime. |

The [scope implementation](../../core/kor/src/scope.rs) keeps facts in a shared immutable snapshot. A thread sees the snapshot only while running a callback, polling the future or dropping its work. `Scope::current()?.carry(work)` hands a snapshot to a separate task. Clocks and ID sources are ordinary typed contributors. The host can supply the same replay inputs through either a native executor or a test.

F7 separates **facts that can travel** from **ownership with an end**. The host or operation retains its work. Captured scopes hold a weak reference to that owner. A contributor can use `Scope::keep(guard)?` to hand off an ordinary synchronous guard. KoR releases guards in reverse order under the facts of the scope that accepted each guard. A saved scope cannot add guards after its owner ends. F8 uses this same handoff for a subscription and its producer. An explicit handle still has the lifetime chosen by the caller.

[Host ownership](../../core/kor/README.md#let-the-host-finish-cleanup) is a separate decision from sharing. A plain `Shared` can outlive an app. `managed(value)` hands the host observation and shutdown through the public [Lifecycle contract](../../core/kor/src/lifecycle.rs). `managed_by(f)` takes its dependencies from the function signature. The host checks them during composition and constructs the owner during explicit startup. A plain Rust parameter still receives the concrete type. This lets an independent crate keep its resource and error private.

`app.capabilities()` and `app.of::<T>().providers()` can read a current snapshot. Phase and lease count describe ownership. Readiness needs evidence from the contributor. A listener with a live lease can stop accepting traffic. `app.if_removed(...)` remains a static question and skips the observation entirely.

When the application awaits `app.shutdown()` it stops new admissions and wakes scoped tasks. As they retire, the host can release retained results in reverse activation order. Each dependent gets to finish and drop its leases before its prerequisites close. The [F7 checks](../plans/foundation.md#f7-verification) exercise these boundaries across independent crates.

## From a declaration to a live answer

```rust
let open = tickets.watch(|t| t.stage != Stage::Resolved);
let urgent = open.watch(|t| t.priority >= 8);
let unassigned = urgent.watch(|t| t.assignee.is_none());

unassigned.when(escalate).otherwise(stand_down);
urgent.when(show_card).otherwise(clear_card);
```

1. **Declare.** The three watches describe questions. Refinement preserves the parent so another branch can still use it. Core can inspect the predicate supplied to its own watch. A [Data watch](../../pillars/kor-data/src/watch.rs) keeps its store query inside the reader. Its outer `rule()` alone cannot explain that query.
2. **React.** `when` creates demand in the active scope. An optional `otherwise` completes the same reaction. Before a host exists, a module or root can collect a group with `.react(monitor)` and defer activation to `app.start()?`.
3. **Acquire.** Resolve the actual binding and scope. Start only what the active consumers need. A refined predicate can run directly against the source. Maintaining three intermediate lists would waste work. Two simultaneous first listeners on a shareable source should join one acquisition. Canceling one waiter must leave the other intact.
4. **Establish a baseline.** For a live answer, subscribe to buffered changes before the first read, or use a source that supplies a consistent snapshot and continuation. Reconcile changes that arrive during the read. Existing matches form the baseline. A `Change::Entered` handler sees subsequent entries. A late listener gets its own starting boundary. Report gaps or resynchronize explicitly when continuity is lost.
5. **Deliver.** Route potential matches, then compare the answers each listener may actually see. Share acquisition only across compatible source, scope, authority and consistency requirements. Keep per-listener projections, cursors and cancellation independent. Recheck authority before refresh and delivery. Stop a revoked subscription without inventing exits.
6. **Release.** Removing a listener stops new admissions to it. Its owner accounts for callbacks already in flight. When the last consumer of a branch leaves, release its exclusive work. Other branches and independently owned resources continue. A shutdown deadline can expire with work outstanding.

The [source](../../core/kor/src/watch/source.rs) is the unit of sharing. Its clones use the same acquisition. Construct different sources for incompatible read authority, binding or continuity. The [host](../../core/kor/src/watch/host.rs) uses this same mechanism for installed capability rows, keyed by the installation number in one application. A contributor can report status changes through its existing installation scope. Its reader runs there even when another module triggers the change. Callbacks see the subscriber's facts.

### Who owns a reaction?

The question can be shared across modules. Ownership follows the [site of the reaction](../../core/kor/README.md#who-owns-the-reaction). A module keeps the declaration with its own definition, outside the list of provided values. Its installation supplies the handler's path and context. A root declaration belongs to the application. Inside `app.run` or `app.scope`, a runtime declaration belongs to that operation. A copied `Scope` can carry facts across threads without extending the operation's lifetime.

The [reaction](../../core/kor/src/watch/reaction.rs) solves a Rust ordering problem. `when` cannot know which method follows it. It establishes a silent baseline immediately and gives the registration to the scope. The source's [bounded queue](../../core/kor/src/watch/hub.rs) holds subsequent answers while the branch is being assembled. `otherwise` installs its handler before releasing the queue. A single-arm temporary releases its hold at the semicolon. The next publication can deliver immediately. If the source goes quiet after a racing change, the call or poll boundary drains the queue. Every nested call, installation callback and poll has its own boundary, even during group declaration. No destructor opens a source or runs a handler.

An operation can observe capabilities without borrowing `App`. At build and after successful startup KoR [records the selected installations](../../core/kor/src/compose/questions.rs) and weak references to their status providers. The first listener samples real status under the provider's own installation facts. Preparing those references performs no health checks. The reader retains no resource lease.

Registration failures reach `app.run` or `app.scope` at the call or poll boundary. A later refusal wakes the affected operation. A bound function preserves its return type and forwards the failure to its parent. Explicit groups and handles offer immediate registration results when the next decision depends on them.

| Prior membership of one key | Current membership | Reaction |
| --- | --- | --- |
| Absent | Present | `when` sees the new match. |
| Present | Absent | `otherwise` sees the last visible match. |
| Present | Present | Both branches stay quiet. `.on(Change::Modified, ...)` can separately follow edits. |
| Absent | Absent | Both branches stay quiet. |

A baseline is quiet. Withdrawal says the key left this answer. For example, a closed inbox can leave the outage list because the evidence is gone. A separate `available()` rule requires positive readiness. Losing access, a gap or cancellation interrupts observation without fabricating a withdrawal. For repeated occurrences, `when` runs on every match. There is no membership to withdraw.

An author who needs an initial answer or a shorter lifetime can use `.on(change, handler)?` for keyed answers and `.subscribe(handler)?` for occurrences. These return an owned handle. Scope-owned reactions and explicit handles use the same source and delivery paths.

### What counts as news?

| Consumer's question | What reaches it |
| --- | --- |
| Did this event happen? | Each matching occurrence. Two equal readings can be two events. Preserve occurrence boundaries even when payloads compare equal. |
| Who matches now? | Entries, exits and changes to the visible answer. A private edit or two edits that cancel in one commit can leave it unchanged. |
| Can any eligible route still serve? | A change in the aggregate answer. Losing one of two ready routes leaves the answer true. Missing evidence may leave it unknown. |
| Has this condition lasted ten seconds? | A qualifying episode, driven by observations and explicit time. The source or host must supply the clock input even when there are no writes. |

A refresh signal means the answer might have changed. Several signals can lead to one read. An item that enters and exits between reads can go unseen. A promise to report every transition needs ordered changes from a defined starting point. An incomplete snapshot cannot establish that a missing item exited.

An application can choose a [durable reaction](../../poc/0/relational/tests/reactions.rs) even when no worker is connected. If the writer promises a durable request with a change, both must commit together. A module can also consume transient events without an entity or a store. The publisher states what happened. Each listener chooses what matters. See the [support queue](../guides/support.md#live-queues-and-durable-reactions).

## Loss, time and recovery

**Which consumers are affected?** Each resolved input in `app.edges()` has a set of selected provider IDs. The two [live questions](../../core/kor/src/watch/host.rs) join those IDs to one complete observation. `app.of::<Relay>().any_available()` finds the inputs with at least one ready provider. `all_unavailable()` requires a nonempty selection and explicit failure of every member. Unknown readiness can leave an input in neither answer. An absent optional input has no outage. A bound optional input retains its optional flag for the application to interpret.

The key is the consumer's installation path and input position. A sibling can choose a different relay. A collection can require every member for one purpose and tolerate partial loss for another. Asking a question leaves all bindings intact. Individual changes still flow through `app.watch(...)`.

**How long has that been true?** A [timed watch](../../core/kor/src/watch/time.rs) adds one eligibility condition to the projected answer. `WatchClock` arrives through F7 like any other typed fact. The host advances it explicitly. A source observation takes the latest supplied time when queued. A clock signal enters the same bounded queue and can mature a match without reading a source or advancing its revision. Losing the key resets its start. A grant ending or a gap ends the observation.

LinqR's `KeyedView` compares the final eligible rows. Its separate `SustainedTracker` emits once per episode and closes a timestamp on each tick. Here a key can leave and reenter at the same supplied time, and the handler can withdraw a previously delivered value. KoR keeps each matching key's start and latest projection for this purpose. Ordinary watches allocate no episode map.

**Should the owner try again?** [Shared acquisition](../../core/kor/src/shared.rs) asks the contributor only when opening fails. Returning a future from `retry_when` keeps the current waiters together for another attempt under the installation's facts. Returning `None` shares the error. A new caller can still make a new request. The last waiter releases the signal. A deadline on one caller leaves the others alone. A failed stream history still needs a new baseline.

**Can the host finish?** Shutdown closes admissions, wakes scoped tasks and waits for admitted callbacks before releasing installation guards. It then finishes dependents before prerequisites. [A deadline](../../core/kor/README.md#give-shutdown-a-deadline) limits the caller's wait. On timeout, the remaining operations and cleanup steps stay visible as counts. The host can resume cleanup with admission still closed.

## Explain a running app

[The proposed stack views](work-and-outcomes.md#ask-the-running-application) reuse the installation inventory and effective choices. A contributor can expose health. The stack view, bootstrap logger and optional management interfaces can consume that same evidence. F8 can follow a changed answer. Listing contributors must not run a probe.

A contributor can install a relay that nobody has used yet. The app can even select it at startup and leave it idle until the first message. [`app.explain()`](../../core/kor/README.md#explain-what-is-running) lets an operator ask why it was chosen, whether anyone is using it and who depends on it. The same answer is available to an agent through LinqR.

**Where did it come from?** [The capture](../../core/kor/src/compose/explain.rs) joins the module inventory to installation paths and validated inputs. From a named address, `why` leads to the enclosing module, the nearest Cargo key if present, and the effective choice. Each projected role points to the private owner in its own installation. Two copies of the same module can tell different stories. Use IDs within one capture and stable application names when comparing apps.

**Why is it still open?** A bound function can sit unused. `active_inputs` counts the input positions in calls currently executing, including choices deferred until dispatch. A lease can outlive the call. [Shared](../../core/kor/src/shared.rs) already knows its phase, outstanding leases, waiters, retry state and latest change. A custom owner can report what it knows through [`Lifecycle::evidence`](../../core/kor/src/lifecycle.rs). The host records completion of cleanup. Nothing here identifies the person holding a lease.

Inspection reads each distinct owner once and retains no handle to it. The evidence reader runs without an active scope. The caller resumes in its original scope. Independent owners can change between reads. The capture uses readiness from a live observation when compatible with the reported phase and lease count. Otherwise readiness stays unknown. It starts no observer, invokes no health check and retains no history of previous captures.

**Who loses a route?** `facts.without(address)?` follows the selected inputs and role owners in that capture. Affected inputs include optional dependencies and collections that lose one member. A required input is blocked only if every selected route disappears. This loss propagates through the outputs that required it. Deferred choices stay visible separately. [`app.if_removed(address)?`](../../core/kor/README.md#ask-about-a-change) rechecks composition with the installation excluded. [Live availability](#loss-time-and-recovery) answers a different question about the health of the selected routes.

**Would a change help?** [Compare the two LinqR rules](../../core/kor/README.md#compare-two-rules-on-one-capture) over the same rows. The [selection test](../../core/kor/tests/explain.rs) then applies the proposed choice in a second app, checks the actual binding and runs the caller. Opaque Rust bodies stay opaque. A rule comparison can predict membership, while executing the changed app establishes what its code does.

## Where LinqR fits

`app.capabilities()` is a detached LinqR source. A tool can ask which bindings the app requires, which it chose explicitly and which have no readiness evidence. `app.capabilities_with(...)` lets the owner supply observations for each installation. An unavailable source stays selected. [F8](../plans/foundation.md#f8-verification) keeps that question open with `app.watch(...)` for installed capabilities.

The same rule can answer a third question. If we required verified peers tomorrow, which current candidates would we lose? S² [compares eligibility rules over captured facts](https://github.com/sylin-org/s2/blob/76f8e547c897e6dbba1a958b5b19e90e99453b1e/crates/s2-engine/src/workload_exec.rs#L37-L58) and [checks their implications](https://github.com/sylin-org/s2/blob/76f8e547c897e6dbba1a958b5b19e90e99453b1e/crates/s2-engine/tests/verify_rules.rs#L28-L58). KoR can use that approach when the snapshot contains the facts both rules need. The owner still chooses among eligible candidates.

| Owner | Work it can already do or must supply |
| --- | --- |
| Rust | Represent typed operations and ownership, borrow values, consume a builder to publish a completed plan and release synchronous resources. |
| LinqR | Compose inspectable rules, match events and before/after pairs, compare permitted projections and track keyed answers. Its stream adapter accepts inputs and explicit time. |
| KoR | Bind a question to the application's selected source, own registrations and tasks, coordinate demand, and expose failures and decisions. |
| Source and delivery boundary | Supply observations, ordering and completeness, enforce the chosen access and delivery contract, and account for loss or recovery. |

Sharing a predicate doesn't imply sharing an authorized answer. A routing hit identifies a candidate listener. Ordinary Rust can handle an opaque callback, but inspection must say where the known relationships end.

## Source evidence

Follow the [four stars](#four-stars-one-entity-operation) through Koan at `c7dd101a8e28`.

- [An entity save](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/EntityModelExtensions.cs#L599) reaches [source resolution](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Routing/RoutedSource.cs#L47) and [adapter selection](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/AdapterResolver.cs#L37). See [KoR's record operations](#what-a-managed-save-needs) for the current design.
- [Tenancy](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Tenancy/Initialization/TenancyModule.cs#L47) contributes a requirement. [Data](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Scope/DataScopePlan.cs#L50) interprets it. The [region and archive test](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Data/Axes/Koan.Data.Axes.Integration.Tests/MultiAxisCompositionSpec.cs#L26) shows why each contribution must be independently adjustable.
- [DataService](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/DataService.cs#L115) assembles the managed repository. Trace [read predicates](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/ReadScopeFold.cs#L10) and [mutations](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Pipeline/Interceptors/EntityInterceptorPipeline.Mutations.cs#L393) to see what the entity author inherits.
- [ApprovalsController](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/FirstUse/Web/ApprovalsController.cs#L7) supplies an address and an entity type. [Endpoint execution](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Web/Endpoints/EntityEndpointService.cs#L458) also serves [MCP calls](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Mcp/Execution/EndpointToolExecutor.cs#L112). KoR should let either channel run without the other.

The [LinqR watch probes](../study/linqr-watch.md) reproduced the initial subscription race and checked ownership, baseline and change semantics on two versions. The [F8 tests](../plans/foundation.md#f8-verification) exercise the host's side of those contracts.

- Koan.Core separates [activation](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Semantics/SemanticActivationCompiler.cs#L90-L145), [lifecycle ordering](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Semantics/SemanticModuleRuntime.cs#L126-L152) and [runtime dependencies](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Nodes/AdapterGraph.cs#L600-L618). Its [route probe](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Nodes/AdapterGraph.cs#L692-L716) can succeed when any route answers.
- S² makes [capabilities queryable](https://github.com/sylin-org/s2/blob/76f8e547c897e6dbba1a958b5b19e90e99453b1e/crates/s2-spec/src/context/meta/capabilities.rs#L233-L273). It [routes changes and compares visible answers](https://github.com/sylin-org/s2/blob/76f8e547c897e6dbba1a958b5b19e90e99453b1e/crates/s2-engine/src/watch/inventory.rs#L536-L569), [classifies meaningful transitions](https://github.com/sylin-org/s2/blob/76f8e547c897e6dbba1a958b5b19e90e99453b1e/crates/s2-engine/src/transitions.rs#L408-L444) and uses LinqR for [sustained audio levels](https://github.com/sylin-org/s2/blob/76f8e547c897e6dbba1a958b5b19e90e99453b1e/crates/s2-media/src/graph/passes/duck.rs#L12-L45).
- LinqR's [router](https://github.com/sylin-org/LinqR/blob/2f93f7b0bbbe509c491b3c59e177bca6d7afea76/core/linqr/src/router.rs#L325-L399) identifies matching subscriptions. The [authorized selection](https://github.com/sylin-org/LinqR/blob/2f93f7b0bbbe509c491b3c59e177bca6d7afea76/adapters/linqr-wire/src/exec.rs#L784-L837) determines what changed for a listener. [KeyedView](https://github.com/sylin-org/LinqR/blob/2f93f7b0bbbe509c491b3c59e177bca6d7afea76/adapters/linqr-stream/src/keyed.rs#L629-L642) expects the subscription to be in place before the initial read.
