# Prelude · Application foundation epic

[Capability graph](../architecture/capability-graph.md) · [Nine founding laws](../../VISION.md#nine-founding-laws) · [Architecture review](../study/prelude-architecture-review.md) · [PoC 0](prototype.md) · [Delivery plan](delivery.md)

**The deliverable at every stage is the meta-framework.** Remove the example. What can an unrelated author now build? What fails if we remove one more framework part? Keep a part only when those answers explain why it belongs here.

Start with the application the author wants to run. Add an independently published capability and ask what had to change in `main.rs`. One Cargo declaration should usually suffice. An embedded host should be able to choose a smaller set. Both hosts must be able to explain what loaded and keep a question about it open only while someone wants the answer.

[F12.3 closes Wave 1D](#f123-verification). The [command host](../../core/kor/tests/extensions/tests/combined.rs) composes independently written extensions under two hosts. [PoC 0](prototype.md) took those contracts into real stores and independent contributors. The [eighth-law review](#revisit-the-foundation-from-the-call-site) asks what those callers must write. The [ninth-law review](#open-decisions-across-the-foundation) asks whose decisions they should inherit.

## Capability waves

A module that works alone can still pick up its sibling's settings when both run inside a suite. Exercise every new capability in a nested application as well as on its own. See the [Prelude architecture review](../study/prelude-architecture-review.md) for the four cross-milestone fractures (`ce1` through `ce4`) reproduced on the `F0` through `F6` baseline.

The four waves below precede [PoC 0](prototype.md).

```mermaid
flowchart TD
    subgraph Wave1A["Wave 1A · Composable host & hierarchical addressing"]
        A1["F0 + F1: App root, scope-free Module tree & origins"]
        A2["F2: Typed settings & provenance"]
        A3["F3 + F4 · Function binding and validated App"]
        A4["F6.1: Local inputs, typed settings, nested choices and removal previews"]
        A1 --> A2 --> A4
        A1 --> A3 --> A4
    end
    subgraph Wave1B["Wave 1B · Scoped sync/async resource ownership"]
        B1["F5 + F6: Call/startup demand & concurrent Shared leases"]
        B2["F7: Scope owns work through completion, cancellation and shutdown"]
        A3 --> B1 --> B2
        A4 --> B2
    end
    subgraph Wave1C["Wave 1C · Application startup, observation and subtraction"]
        C0["F7.1: One entry point, independent roles and a public module inventory"]
        C1["F8 + F9: Scoped reactions, sustained loss, shared retry and shutdown"]
        C2["F10: Explain current choices, demand and impact"]
        C3["F11: Remove the examples and retest"]
        B2 --> C0 --> C1 --> C2 --> C3
    end
    C4["F11.1 · Use ordinary inputs for one owner with several roles"]
    A4 --> C4
    B2 --> C4
    C3 --> C4
    subgraph Wave1D["Wave 1D · Independent contributors"]
        D0["F12.0 · Try the existing public contracts"]
        D1["F12.1 · Close only demonstrated gaps"]
        D2["F12.2 · Compose across crates and hosts"]
        D3["F12.3 · Remove contributors and check what survives"]
        C4 --> D0 --> D1 --> D2 --> D3
    end
    D3 --> PoC0["PoC 0 · Independent families and third-party frameworks"]
    PoC0 --> Calls["P7.1a · Read each operation back"]
    PoC0 --> Outside["P7.1b · Compose unrelated futures"]
    Calls --> Review["P7.1c · Compare with direct calls"]
    Outside --> Review
    Review --> Pref["P7.2 · Change one preference"]
    Review --> Need["P7.3 · Check the writer an operation needs"]
    Pref --> Subtract["P8 · Remove the examples"]
    Need --> Subtract
    Subtract --> Model["M0.1 and M0.2 · Model and expression"]
    Model --> Bound["M0.3a to M0.3c · Scope, route and membership"]
    Bound --> Check["Review before M0.4 · Which decisions still leak?"]
    D3 -.-> Check
```

**Wave exit rule.** A wave closes only when every capability in that wave composes with every earlier capability across:
1. Standalone modules and modules nested at depth 3 or deeper (`suite -> erp -> accounting`).
2. Two concurrent `App` roots in one process with independent lifecycles.
3. Multi-crate external consumers using only public APIs, verified on native MSRV (`1.89`), stable Rust, and `wasm32-unknown-unknown`.
4. Deliberate-break fault tests and complete removal of the wave's motivating example.

## Functional milestones

The [current library](../../core/kor/README.md) implements `F0` through [F12](#f123-verification). [Wave 1A](#f61-verification) and [Wave 1B](#f7-verification) precede the new application entry points. Earlier sections preserve the names used at each milestone. Since F7.1, `AppBuilder::build` returns `App` and `Plan` remains an alias. The optional `watch` feature adds live observation. See the [F0 graph](f0-root-scope.md#dependency-graph) for initial prerequisites and the results for [host ownership](f0-root-scope.md#what-the-implementation-proved), [settings](#f2-verification), [independent modules](#f3-verification), [plan validation](#f4-verification), [resource ownership](#f5-verification) and [concurrent use](#f6-verification) for checks and limits.

| Wave and stage | What another author can do | What belongs in the build |
| --- | --- | --- |
| Wave 1A · F0.0 | Depend on `kor` with defaults off on native Rust and WebAssembly. | One unpublished library with zero dependencies. |
| Wave 1A · F0.1 to F0.3 and F0.5 | Install an ordinary value, borrow it, move the host and borrow it again. | Keep the plain Rust comparison and the first public consumer in integration tests. |
| Wave 1A · F0.4, F0.6 to F0.7 | Compose without a host. Install the same definition directly and nested. Drop either app independently. | Use Rust ownership and paths first. Show which failure would require a new abstraction. |
| Wave 1A · F0.8 to F0.9 | Query the installed structure, then replace every example type and get the same answers. | Introduce LinqR for descriptions. Keep contributed values free of query requirements. |
| Wave 1A · F1 | Consume a value by type, name two uses of one definition and find their origins. | Keep the call site and optional name on each declaration. Use Rust types for matching. |
| Wave 1A · F2 | Supply a convention, use deployment input or pin a typed choice per installation. Explain which source won. | Keep typed resolution portable. Select the TOML reader only for applications that use it. |
| Wave 1A · F3 | Connect functions from independent modules. Inspect the inputs to one call before running it. | Derive the dependencies from Rust parameters. Follow only those needed for the requested call. |
| Wave 1A · F4 | Inspect the application's validated plan before starting anything. | A failed choice publishes no partial plan. |
| **Wave 1A exit · F6.1** | Keep a team's defaults local, change one from the host, keep unrelated settings separate and ask what would break if a branch disappeared. | Use module-relative choices, typed settings and the same resolver for execution and static questions. |
| Wave 1B · F5 | Use a resource for one call or retain it from explicit startup until the host drops. | Keep acquisition fallible and let Rust release each owned result in reverse dependency order. |
| Wave 1B · F6 | Share a resource across concurrent callers. | Let the owner keep the in-flight operation while each caller controls its own wait. |
| **Wave 1B exit · F7** | [Let the scope own work](#scope-owns-work) across calls, thread changes and `.await`. | Release each operation's guards when it ends. Keep shared owners in their installation scope and drain them through `app.shutdown().await`. |
| Wave 1C · F7.1 | Add a contributor through Cargo. Implement a role once. See which modules loaded. | Reuse the F0 through F7 host, keep the launcher optional and let an independent renderer read detached public facts. |
| Wave 1C · F8 | [Declare what matters and how to react](#f8-verification) inside ordinary application code. | Give the reaction to the F7 owner at `when`. Buffer changes during assembly. Both branches share one baseline and projection. |
| Wave 1C · F9 | [Report sustained loss, recover and stop safely](#f9-verification). | Combine F6.1 choices with F8 answers. F7 supplies the clock and drain. F6 owns shared retries. |
| Wave 1C · F10 | [Explain a running app](#f10-verification) and compare a proposed change with the actual outcome. | Join inventory and selected inputs to passive ownership facts. Use LinqR to compare rules on one capture. |
| **Wave 1C exit · F11** | [Run the same work with fewer dependencies](#f11-verification). | Recheck every dependency after subtraction. |
| F11.1 | [Publish several roles from a constructor with inputs](#f111-verification). | Reuse function binding, installation choices, first demand, cleanup and explanation. |
| Wave 1D · F12.0 and F12.1 | [Find where a contributor needs help](#f120--find-the-first-missing-capability). | Try the public API first. Add only the missing facts or timing that another author needs. |
| **Wave 1D exit · F12.2 and F12.3** | Combine a host decision, a scope fact and independent extensions to one subject. | Check the result with and without each contributor, using only public contracts. |

Work through `F12` (closing Waves 1A through 1D) before [PoC 0](prototype.md). P0 is the direct Rust comparison inside that later experiment. [M0](delivery.md#m0-acceptance-cases) tests the first Data delivery.

## How to work through a stage

Start with the smallest public Rust expression that conveys the author's choice. Try it with ordinary values and functions. Add shared machinery only for a failure that the simpler version cannot prevent. Preserve each stage's tests and verify horizontal composition across all earlier capabilities in the wave before advancing.

Use the real filesystem, loopback sockets, real concurrent callers and LinqR. A barrier can pause an operation at a known point. A counter can record an acquisition. Neither substitutes for the operation. For every exit test, break the relevant behavior deliberately and show that the test catches it. Record the revision, commands, observations and open limits.

Keep the pure definition usable without a running host, executor, database or protocol server. Run the [portable build checks](../../CONTRIBUTING.md#rust-checks) after each change. Use the [workspace plan](delivery.md#2-cargo-workspace-topology) to decide when a capability needs a separate crate.

## Revisit the foundation from the call site

The four waves closed under the seven laws in force at the time. The retrospective rows in F11 and F12.3 apply the [first-use review](../study/2026-12-31-intent/README.md#what-the-foundation-already-lets-us-say) and the [ninth law](#open-decisions-across-the-foundation). The original test counts stand. Law eight changes how we judge the next edit. Keep a public operation that already expresses its author's decision. Start with a real consumer when a call is hard to predict.

| Reuse first | Ask an independent author | Evidence to bring back |
| --- | --- | --- |
| F0–F4 and F6.1, definition and choice | Supply an address from a function. Then pass a function as a value. Install the same contributor under two branches with different defaults. | The two intentions stay expressible. If the wrong one compiles, the missing-input diagnostic should explain what was offered and where. An override affects only its branch. |
| F5–F7 and F9, work and lifetime | Change a calculation to borrow its input across an await. Cancel one of two callers. | Compare an ordinary scoped async block with the existing bound call. Preserve the borrow, active scope while polling, last lease and shutdown. Distinguish a scope failure from a recoverable application refusal. |
| F7.1, F11 and F11.1, starting small | Add one contributor to the conventional host and use the same roles under an embedder. | Show the Cargo and source diff. No application needs to learn `Plan`, instantiate a role to inspect it or drive another runtime. Keep optional features removable. |
| F8–F10, reactions and explanation | Clear a report on departure. Then change the request to require confirmed recovery. | Demonstrate the difference with unknown readiness, an existing outage and lost authority. Explain what a bare `when` guarantees and when the caller needs immediate registration confirmation. |
| F12.0–F12.3, independent authors | Add a third route, report which one won, then remove it. | Compare the host's own warning list with a general question about selected inputs. Keep policy in the contributor. Show what can be learned without resolving a deferred input. |

Use [P7.1](prototype.md#p71-write-the-first-attempt) to select the cases that matter to current callers. [P7.2](prototype.md#p72-results) used the existing typed scope to let a caller override a contributor's default. Both picture and recording authors kept selection in Data. [P7.3](prototype.md#p73-results) used a local provider and a required input for an operation, then the existing deferred selection for a later choice. Data owns the writer declaration. The relational family checks installed requirements. Neither change needed new Core behavior. Try ordinary Rust and existing contracts first. Change the smallest owner that can serve the second caller. For a Core change, reproduce the failure outside the workspace, rerun the affected wave and remove both examples. A successful experiment can end with no Core diff.

### What the foundation owes an async caller

[The outside test](../study/2026-12-31-intent/pipeline-probe.md) can add verbs to an opaque future and pass the whole result to `app.scope`. Keep the four completed waves intact. Use these checks when [P7.1c](prototype.md#p71c-check-the-boundaries-before-sharing-syntax) identifies a concrete failure.

1. **F3, F5 and F6.** A binding returning an owned future may release its inputs before the first poll. For a computation borrowing `&Document` across suspension, retain the owner until the borrow ends. Test both completion and cancellation with a second lease still active. An extension on the returned future alone cannot extend the original borrow.
2. **F7 and F9.** Compare an explicit async body with the entire composition inside one `app.scope(work)`. Check admission before the first effect, facts after suspension, cleanup on cancellation and scope errors separately from operation errors. Run with two hosts and an explicit handoff. A guard retained inside a narrower scope can expire before the next operation.
3. **F8 and F10.** Keep an observation's first listener and last owner visible. Do not defer `when` as a side effect of a fluent spelling. A reader may inspect declared inputs and live owners. A future supplies no inspectable plan of its internal operations.
4. **F11 through F12.** Remove the outside traits and compare the ordinary calls. Retain public methods, control of startup, portable builds and independent failure diagnostics. No foundation crate should acquire a Poster, Media or database dependency to support the experiment.

## Open decisions across the foundation

[Law nine](../architecture/open-decisions.md) applies wherever authors have a legitimate choice. Find the owner who can explain the choice. Start with its useful default. Let an independent author supply a variation through a public contract. If Accounting uses the calendar and a report uses Accounting, the report should inherit the calendar choice without registering it again.

These are review cases for independent crates. The original milestones and test counts stand.

| What holds | What an independent author should try next |
| --- | --- |
| [F0](f0-root-scope.md#what-a-nested-consumer-inherits) and [F1](#f1--retain-declarations-and-their-owners) retain placements and origins. | Supply one calendar to Accounting. Let a nested invoice and report inherit it. A second host using identical names must keep its own choice. |
| [F2](#f2-verification) distinguishes omission, a configured value and an explicit pin. | Install a contributor with two named configurations. Explain which one applies here. Reject an invalid explicit choice before opening anything. A private value must stay out of the explanation. |
| [F3](#f3-verification), [F4](#f4-verification) and [F6.1](#f61-verification) resolve typed inputs with local visibility and explicit choices. | Have an outside target define eligibility and elect among several eligible offers. Reverse declaration order. Check the target's default, an explicit default, an ineligible pin and a genuine tie. Core's single-input ambiguity check still protects ordinary calls. |
| [F5](#f5-verification) and [F6](#f6-verification) separate a declaration, an acquisition and a shared lease. | Add a named destination through an installed contributor. Listing it must open nothing. On first use, two compatible callers share the resource. Retiring that destination must respect work already admitted. |
| [F7](#f7-verification) carries facts with the work. [Shared scope keys](../../core/kor/tests/scope_keys.rs) let two consumers read the same declarations. | Add an independent dimension once. Exercise a request, nested call and background operation. A missing required value must stop each dependent effect. An unrelated operation should need no such fact. |
| [F7.1](#f71-verification) composes direct Cargo contributors and lists installed modules. | Add an adapter and applicable configuration to a conventional host. Compare the Cargo and application diffs with explicit embedding. An indirect helper acquires no independent role merely by being compiled. |
| [F8](#f8-verification) and [F9](#f9-verification) distinguish observation, outage and recovery. | Change a contributor's inventory while its host runs. Observe the changed answer, release the listener and check the selected provider separately. A health event alone cannot authorize a switch. |
| [F10](#f10-verification) explains fixed inputs and owner evidence. | Compare the owner's reason for electing a named target with the target actually used. Include a refusal. A fixed edge cannot explain an opaque runtime choice by itself. |
| [F11](#f11-verification) removes optional machinery. [F11.1](#f111-verification) shares one owner across roles. | Remove the optional contributor, report and launcher. Exercise the original default and verify that unused variations require no registration, background work or extra dependency. |
| [F12.0](#f120-verification) exposed missing facts. [F12.1](#f121-verification) lets the target combine zero or more visible declarations. | Give a second target the same kind of variation. Keep its conflict and ordering rules local. Compare an empty contribution set with a missing required input. |
| [F12.2](#f122--exercise-one-composition-across-crates) and [F12.3](#f123-verification) exercised independent contributors and removal. | Add a third contributor without editing either sibling. Check that a consumer nested one level deeper inherits the result. Remove the third contributor and compare the outcome with the original default. |

**Where the graph stops.** F12 fixes the visible declarations at build. An installed contributor can own changing state. The [command host](../../core/kor/tests/extensions/tests/combined.rs) still knows its candidate names and rebuilds to remove a module. It leaves open how a different owner can add, change or retire named destinations at runtime without rebuilding the host. Try that with the owner first. If independent owners hit the same gap, bring their outside examples back to Core.

## F0 · Establish the root scope

Follow the [F0 dependency graph and work packages](f0-root-scope.md). Two paths can begin independently. Create an empty `App` that owns one root scope. Build a reusable composition from ordinary Rust values without a host. Bring the paths together by installing the composition under that root.

**Exit.** Use the same definition directly in one app and nested in another. Show each installation's path and inherited root through a synchronous call and a structural LinqR query. Nesting alone creates no scope. Drop either app first. The other still works. Construction and inspection open no operational resource, start no task and select no current application.

## F1 · Retain declarations and their owners

Extend F0's installation paths with declaration origins and explicit names where needed. Let another module consume a typed value or convention through the public surface. Derive identities where possible. Resolve name collisions within the applicable composition.

**Exit.** Compose the same definition twice under different names. Show both origins. Reject a genuinely conflicting identity with both locations. Omit one installation and confirm its declarations disappear. A pure module supplies no lifecycle callbacks.

The [declaration tests](../../core/kor/tests/declarations.rs) exercise the public API. A module factory can consume a plain reference with `loopback(app.get()?)`. An explicit name belongs to its parent group. The same name in two groups is legal. A duplicate in one group returns both source locations. A request for a single type with several matches fails even if one happened to be declared first. F1 makes no choice about configuration precedence or preferred providers.

## F2 · Resolve configuration

Combine a supplied convention, deployment input and explicit application choices. Let the owner of a setting define its meaning. Track which input won without copying secrets into output. Keep compilation, deployment and caller input separate.

**Exit.** Exercise a real settings file with an omitted value, explicit `false`, a malformed value and an application override. Explain each outcome. Run two applications with different choices at once. Removing an override restores the applicable convention. An invalid explicit value cannot silently become a default.

### How the binding decides

The [public examples](../../core/kor/README.md#resolve-a-setting) run as doctests. A [`Setting<T>`](../../core/kor/src/settings.rs) carries a stable public key and a typed convention. The application can pin a different `T` for one use. The deployment is an input snapshot. A resolved decision is an ordinary value that F1 can already install, name and share. There is no process setting registry.

| Input to this binding | Observable decision |
| --- | --- |
| Application pin, including `false` or a value equal to the convention | Use the supplied `T` and report `Application`. Removing the pin exposes the deployment input again. |
| Deployment text | The owner's `FromStr` accepts or rejects it. A successful decision reports `Deployment` and a line number when available. Invalid input reports the key, expected type and available line. |
| Absent key | Use the contributor's convention and report `Convention`. An empty string, zero or a malformed parent section counts as supplied input. |
| Unreadable file, invalid syntax or duplicate dotted key | Loading fails before resolution. No pin can turn a malformed document into a usable snapshot. |

The optional [TOML reader](../../core/kor/src/settings/toml.rs) uses `toml_edit` for parsing and source positions. It accepts scalars for individual settings. It decodes strings, normalizes integers and booleans, and keeps a float's decimal point or exponent so an integer parser can reject it. Table and array values at the requested scalar key fail resolution. Only the winning value goes through the owner's parser. Inputs for unrelated settings can stay unused.

Keys and Rust type names are diagnostic metadata. Keep them free of secrets. KoR's setting diagnostics omit the value, file path, source excerpt and original parser error. The owner still receives the typed value and controls any output it produces. File loading is explicit and synchronous. F2 adds no implicit environment reads, automatic reload, caller overrides or provider selection.

### F2 verification

The [portable cases](../../core/kor/tests/settings.rs) test independent apps, sibling modules, explicit pins and a non-`Clone` type whose parse error echoes the input. The [file cases](../../core/kor/tests/settings_file.rs) cover real changes and deletion after reading, missing files, reversed key collisions and malformed input. An independent Rust 1.89 project depended only on `kor` with `toml` enabled. It read a nonzero batch limit from line two of its file and pinned another limit for a stream. Printing both decisions exposed only their keys and origins.

On the F2 working tree based on `a8b201f`, `cargo test --locked -p kor --no-default-features` passed 27 tests and `cargo test --locked -p kor --features toml` passed 32 on Windows with Rust 1.89.0 and stable 1.100.1. The portable build cross-compiled for the [F0 targets](f0-root-scope.md#f00-portable-workspace). WebAssembly also compiled with the reader enabled. This says nothing about filesystem access on that target.

In disposable copies, the focused tests rejected nine changes. They ignored a pin, misreported its source, swallowed a parse error, shared the first app's value, leaked raw text through debug output, shifted line numbers, blamed the wrong collision line, converted a float to an integer and defaulted through a malformed parent. (See [F6.1](#f61--reconcile-wave-1a-composition-seams) for nominal setting identity when binding multiple settings through F3.)

## F3 · Compose independent modules

Use F0's nesting and F1's declarations to connect a consumer to its prerequisites. A parent in the module tree need not be a provider. Let an integration become available when both inputs participate. Keep membership, selection and startup order separate. An optional dependency can be absent. A required dependency must be satisfiable when the application commits to using it.

**Exit.** Reorder independent declarations and compare the result. Add and remove the second input. Explain what became possible or disappeared. Report a real dependency cycle with its path. A pair of unconsumed declarations opens nothing.

### What a contributor supplies

When you already have both inputs, call the function directly. When the app decides which modules to install, [offer the function](../../core/kor/README.md#bind-a-consumer) with `provide(f)`. Its [signature](../../core/kor/src/compose/signature.rs) supplies the dependency list. A second author can take its result by reference and offer a new result the same way. An integration needs no changes to either input crate.

The [binding](../../core/kor/src/compose.rs) indexes the app's installations by Rust type. It follows dependencies from the requested consumer and keeps the chosen installations with their F1 origins. An unrelated broken branch stays idle. Names and positions describe the candidates in an ambiguity error. Neither gives one candidate priority.

| What a parameter asks for | What `app.bind(f)` checks |
| --- | --- |
| `&T` | One installed `T` or one provider of `T`. A missing input reports the chain from the consumer. |
| `Option<&T>` | Absence is allowed. A present provider still has to resolve. Ambiguity still fails. |
| A type already in the current chain | Return the closed cycle, including its repeated endpoint. |
| A result shared by two branches | Keep both uses and compute the result once per `run()`. |

Binding leaves the functions idle. `run()` calls them in dependency order and returns the consumer's own result. F3 supported synchronous calls with up to four borrowed arguments. [F11.1](#f111-verification) raises that limit to twelve. Each invocation owns its intermediate values. F4 adds application-wide choices. F5 adds explicit startup ownership. F6 covers concurrent acquisition.

### F3 verification

The [binding cases](../../core/kor/tests/binding.rs) reorder and regroup independent inputs, remove one, restore it and pass the result on to another consumer. A real loopback listener recorded zero opens during installation, failed binding, inspection and dropping an unused binding. One call opened it once. The same port could be bound again after the call.

A disposable six-crate workspace tested the public boundary. Two unrelated crates supplied rows and a threshold. A third counted matches and a fourth formatted the count. Only a generic module helper and the host depended on KoR. Without the threshold, binding failed. With it, the host produced `result total=2`. The workspace passed `cargo +1.89.0 test --offline -p host` on Windows and `cargo build --frozen --target wasm32-unknown-unknown -p host` on stable. The retained tests exercise the same generic helper through `kor::Function`.

On the F3 working tree based on `a8b201f`, `cargo test --locked --workspace --no-default-features` passed 38 tests and `cargo test --locked --workspace --all-features` passed 43 on Windows. Rust 1.89.0 and stable 1.100.1 agreed. The portable library built for the [F0 targets](f0-root-scope.md#f00-portable-workspace). WebAssembly also compiled with `toml` enabled. Only the native Windows builds ran the tests.

In a disposable copy, `cargo +1.89.0 test --frozen -p kor --test binding` passed all eight cases. Focused reruns caught eight deliberate changes. They skipped nested inputs, required an optional input, picked the first match, hid a broken optional provider, included the request prefix in a cycle, repeated shared work, opened a socket during binding and dropped the root consumer from a missing-input error.

## F4 · Publish an inspectable plan

Resolve effective bindings in private, validate fixed requirements and publish a complete plan or an attributable error. Keep a late-bound choice visible as unresolved. Use LinqR over the application's own typed capability facts. Separate support, selection, readiness and caller authority.

**Exit.** A later validation error publishes no partial plan. An incompatible explicit selection fails without rerouting. Show how a requirement for one selected implementation differs from a requirement for all. Query the plan and explain one choice without opening the selected resource. Keep unknown readiness distinct from observed failure.

### What the plan owns

The [working example](../../core/kor/README.md#check-the-application-before-startup) combines a local reading with every reading in a region. A module requires the report once. The report function declares the inputs. The application chooses its local station. A change of station leaves the calculation and the contributing modules untouched.

`App::build` consumes the host. The private [catalog](../../core/kor/src/compose/catalog.rs) indexes installations by output type, resolves named choices and checks every fixed requirement with the [same resolver](../../core/kor/src/compose.rs) used for calls. Only a successful build returns a [plan](../../core/kor/src/compose/plan.rs). A failure identifies the requirement, its declaration site, the providers on the failing path and the underlying error. Validation discards its execution steps. A later call runs only the providers it needs.

| Decision | What remains visible |
| --- | --- |
| A module needs one `T` | A single source wins by uniqueness or by an explicit branch choice. The facts distinguish the offer's location from the site of that choice. |
| A module needs all sources of `T` | The set must be nonempty and every member must bind. `all` stays true on the member also chosen for a single input. Work is shared by installation within a call. |
| A function accepts `Option<&T>` | A present input is validated. It only counts as required if a fixed consumer needs it unconditionally. |
| The host defers a single choice | A separate row records the unresolved requirement. Call-specific choices leave the published plan intact. |
| A provider reports a failure | The owner can supply that observation through `capabilities_with`. It affects the returned snapshot. It grants no authority and changes no routing choice. |

Support describes the Rust type offered and whether its dependencies were checked. A provider can be valid to invoke and still return an error. Inspection neither executes it nor infers readiness from its result type. F4 has no live health monitor, caller identity or fallback election. The initial F4 baseline allowed only direct root children as selection names. [F6.1](#f61--reconcile-wave-1a-composition-seams) lifts that restriction so nested modules remain composable.

### F4 verification

The [plan cases](../../core/kor/tests/plan.rs) reject a failing nested requirement after an earlier valid one. The host drops its channel sender without sending anything. A selected file provider made zero open attempts during validation, inspection and binding. One invocation failed on a real path. LinqR found the failure in the owner's next snapshot. The original snapshot still said unknown and the alternative stayed idle.

The [execution cases](../../core/kor/tests/plan_execution.rs) distinguish two installations of the same type, share one across single and collection inputs, and catch a provider that consumes a collection containing itself. A disposable six-crate workspace separated samples, calculation, module, display, inspection and host. The inspector queried the plan using only KoR. Selecting different stations produced offsets of `5` and `-5`. An unknown station failed. `cargo +1.89.0 test --offline -p host` passed on Windows and `cargo build --frozen --target wasm32-unknown-unknown -p host` passed on stable.

On the F4 working tree based on `a8b201f`, `cargo test --locked --workspace --no-default-features` passed 56 tests and `cargo test --locked --workspace --all-features` passed 61 on Windows with Rust 1.89.0 and stable 1.100.1. The [portable targets](f0-root-scope.md#f00-portable-workspace) built on stable. WebAssembly also built with `toml` enabled. Only Windows ran the tests.

In a disposable copy, both suites passed before changes. Focused runs of `cargo +1.89.0 test --frozen -p kor --test plan` and `--test plan_execution` then caught 16 deliberate faults. These included ignoring nested requirements, rerouting a choice, treating unknown readiness as failure, opening a file while building, conflating distinct providers and losing the failing provider's name.

## F5 · Establish demand and ownership

Give the root its first operational work. Start with a finite operation on a real file. Let a call own its work. Let an explicit startup requirement own a longer-lived operation. Decide where errors surface before introducing background execution. An application can be built, inspected and dropped without ever starting.

**Exit.** Trace definition, first use, completion and release. A dormant declaration against an unavailable path opens nothing. An explicitly required startup operation against that path reports the failure at startup. Fail the second acquisition after the first succeeds and prove the first resource is released exactly once.

### One function, two owners

The [public examples](../../core/kor/README.md#own-work-for-a-call-or-at-startup) load a document on each request or retain it for a batch. The loader uses ordinary Rust. The contributor chooses whether a returned `Result` is data for the next function (`provide`) or whether success supplies that function's input (`acquire`). The host decides how long the result should live.

The [catalog](../../core/kor/src/compose/catalog.rs) resolves startup requirements during build. [Execution](../../core/kor/src/compose/demand.rs) follows the selected installations. Each attempt owns its completed results in acquisition order. On success, a call returns the consumer's own output and drops its temporary values. Startup transfers the values and their installation positions to the app. Two startup roots can share a prerequisite. The host keeps it until drop. Calls can borrow it, including through the original binding API.

| Failure point | Owner and outcome |
| --- | --- |
| Invalid fixed or deferred choice | The builder or caller gets a composition error before acquisition. |
| A provider fails | The caller or startup receives the failing installation and original error. The attempt stops and releases completed results in reverse order. |
| A consumer returns an error or unwinds | The consumer controls the result. Rust drops the temporary values. The host keeps any results it already owned. |

An unsuccessful start can be retried explicitly. A second successful start does no more work. An operation can also run before startup, with its own temporary inputs. These are synchronous ownership rules. They provide no rollback of external writes, background executor, concurrent acquisition sharing or asynchronous shutdown protocol.

### F5 verification

The [file cases](../../core/kor/tests/file_demand.rs) use an OS lock and a second open handle. A call held the lock while reading, released it before returning and read changed contents on its next invocation. Startup held one lock across repeated calls. A second host could acquire it only after the first dropped. A failed second file open released the first lock exactly once for both owners. Creating a missing file let the same startup retry without switching to the working backup.

The [lifetime cases](../../core/kor/tests/demand.rs) record real file reads, consumer completion and release. They check cleanup after a parse error, panic and failed later startup root. LinqR saw two startup requests and three retained results because those requests shared a prerequisite. A detached snapshot kept nothing open.

A disposable four-crate workspace separated file access, indexing, a generic contributor and the host. The host counted three lines in both modes. After deleting the file, the same loader reported a call failure in one mode and a startup failure in the other. `cargo +1.89.0 test --offline -p host` passed on Windows. `cargo build --frozen --target wasm32-unknown-unknown -p host` compiled the same public surface on stable.

On the F5 working tree based on `a8b201f`, `cargo test --locked --workspace --no-default-features` passed 67 tests and `cargo test --locked --workspace --all-features` passed 72. Rust 1.89.0 and stable 1.100.1 agreed on Windows. The library built for all five [portable targets](f0-root-scope.md#f00-portable-workspace) on stable. Only the Windows host exercised file locking.

In a disposable copy, both suites passed with `cargo +1.89.0 test --frozen -p kor` and the respective `--test file_demand` and `--test demand` filters. Focused reruns caught 13 deliberate faults, including early activation, skipping a later startup root, releasing prerequisites first, ignoring a deferred selection, losing a branch name, leaking a handle and confusing requested work with retained work.

## F6 · Share a resource safely

Use a loopback listener bound by the application. Establish an owner for shared acquisition, separate from each caller's wait. Make acquisition and release safe when callers arrive or leave together. Prefer Rust ownership for synchronous cleanup. Await work that needs asynchronous shutdown.

**Exit.** Race two compatible first users behind a barrier. Observe one bind and exercise the socket. Cancel one waiter. The other still receives data. Isolate incompatible owners. On last release verify the port can be rebound. Repeat with a failed bind, a canceled start and a new user arriving during teardown.

### One owner, independent callers

Install [one shared owner](../../core/kor/README.md#share-a-resource) for each set of compatible requests. A consumer with the owner calls `inbox.lease().await?`. An application can supply that same owner through `app.run(Inbox::lease)?.await?`. Neither expression requires a new registration mode. Holding the owner at startup leaves the listener closed.

A plain `Arc<T>` can share an existing value. It cannot transfer a pending open from a canceled caller to a surviving waiter or keep the next open behind a pending close. [Shared](../../core/kor/src/shared.rs) keeps those operations with the owner. It runs application code outside the lock. A failed attempt gives all its registered waiters the same error even if a later attempt succeeds first. Canceling the final waiter drops the pending opener, which must tolerate cancellation.

Rust releases ordinary values synchronously. An asynchronous shutdown needs a caller to drive it. Await the last lease's `release()`, drain a pending close through the owner or let a later request finish it before reopening. Draining leaves active leases alone. Dropping every handle can abandon unfinished work. [F7](#f7--carry-execution-scope) lets the contributor give ownership of cleanup to the host with `managed(inbox)`.

### F6 verification

On the F6 working tree based on `a8b201f`, `cargo test --locked --workspace --no-default-features` passed 80 tests and `cargo test --frozen --workspace --all-features` passed 85. Rust 1.89.0 and stable 1.100.1 agreed on Windows. Stable compiled the library for all five [portable targets](f0-root-scope.md#f00-portable-workspace). Only Windows ran the socket tests.

The [listener tests](../../core/kor/tests/shared_listener.rs) raced two callers at a barrier and paused after a single loopback bind. Canceling the caller driving the open let the other receive `received` over TCP. Other cases held the port during a failed attempt, canceled the sole waiter after binding, raced final releases and admitted a new caller during asynchronous shutdown. A delayed release completed during a later shutdown without waiting for it.

The [installation tests](../../core/kor/tests/shared.rs) selected two named owners of the same type in one app and a third in another app. Only repeated use of the same owner shared a socket. Further cases checked startup retention, a blocked synchronous destructor and recovery from a panic after binding.

A separate workspace split the listener module, a function taking an ordinary `&TcpListener` and the host into three crates. After the opener suspended and woke its caller, the host obtained two leases, dropped its plan and kept using the second lease until explicit release. The same address could then be rebound. `cargo +1.89.0 test --offline -p host` passed on Windows and `cargo build --frozen --target wasm32-unknown-unknown -p host` compiled on stable.

An initial parallel run hit Windows `AddrInUse` once on the independent rebind after release. The [test helper](../../core/kor/tests/support/mod.rs) now gives that specific check up to 500 ms to reclaim the same address. It leaves the actual opener, close ordering and occupied-port checks untouched. Both test binaries then passed 25 consecutive runs with `--test-threads=8` on Rust 1.89.0. This exercises particular interleavings and makes no claim of exhaustive coverage.

In a disposable copy, `cargo +1.89.0 test --frozen -p kor --test shared --test shared_listener` passed. Focused reruns with `--test <suite> <case> -- --exact` detected 14 deliberate faults. They covered a lost wake during open and close, duplicate acquisition, abandoning a slow waiter, losing a failed attempt, holding a canceled bind, skipping shutdown or drain, waiting for the wrong shutdown, omitting final cleanup, reopening before destruction, stranding the owner on panic, eager opening and ignoring the selected branch.

## F6.1 · Reconcile Wave 1A composition seams

The [independent review](../study/prelude-architecture-review.md#4-ranked-findings-and-next-capability-to-prove) exposed two failures in composition. Adding a parent could obscure a named provider. An unrelated boolean could satisfy a consumer that had lost its own setting. The [public guide](../../core/kor/README.md#keep-inputs-local) now starts from what the author wants to share, choose or find out.

| Author's decision | Expression | Meaning |
| --- | --- | --- |
| Share several contributions | `.with_all([a, b])` | Install two direct children in order. |
| Keep the implementation inside a module | `.local(x)`, `.locals([a, b])` or `.local_named("accounting", x)?` | Children in the group can use them. The parent can still export a result computed from them. |
| Choose a ledger | `.select::<Ledger>("accounting/payables")` | Use a visible named path relative to this group. An enclosing choice overrides this default. |
| Supply a setting | `.with(TLS.offer())` | The ordinary parameter `&TlsVerify` identifies the decision. The plan records its source. |
| Choose on each call | `.defer::<Ledger>()` | At least one visible named path must bind, including its transitive inputs. No provider runs at build time. |
| Inspect a decision | `app.of::<Ledger>().consumers()` | See one row per declared input, including absent optionals. |
| Preview a change | `app.if_removed("storage")?` | See which fixed consumers depend on it and whether the remaining commitments would pass. |

The [composition graph](../architecture/capability-graph.md#how-an-installation-participates) distinguishes a declaration from a possible provider, a fixed choice and a call-specific answer. The F6.1 changes concern static composition. Active use and live availability need runtime observations in later waves.

**Exit.** Install Accounting in two regions of one suite and in a separate host at the same time. Change one region's ledger and setting. Prove that the other keeps its own default, the private auditor stays in its home region and both summaries reach the suite. Ask about those choices without starting work. Compare a removal preview with an actual rebuild.

### F6.1 verification

The [independent workspace](../../core/kor/tests/regions/Cargo.toml) separates [Accounting](../../core/kor/tests/regions/accounting/src/lib.rs), [the regions](../../core/kor/tests/regions/regions/src/lib.rs) and [the host](../../core/kor/tests/regions/src/lib.rs). [Four tests](../../core/kor/tests/regions/tests/composition.rs) ran the standalone and suite hosts concurrently and checked the following results.

- Four ledger offers satisfied two declared ledger inputs. Brazil kept Receivables and its private auditor. Portugal selected Payables and observed an absent auditor. Both inherited the suite clock.
- A deployment section supplied Brazil's setting. Portugal pinned the same key without parsing a malformed override. An unrelated retry flag stayed separate. Regrouping changed neither key.
- An unqualified host report failed when the ledgers were local. Exporting both groups made that report ambiguous. Removing the clock in a preview affected both sets of books and both summaries. The real suite kept working.

[Locality tests](../../core/kor/tests/locality.rs) checked nested boundaries, sibling composition, direct lookups, grouped call sites and collection visibility. [Setting tests](../../core/kor/tests/installed_settings.rs) checked provenance and diagnostics. [Question tests](../../core/kor/tests/questions.rs) exercised repeated inputs, alternatives, independent calls, a retained startup result and a changed host rebuilt without a required or optional input. Replacing the regions with unrelated rates, currencies and reports required no regional concepts in KoR.

On the working tree based on `a8b201f05467`, Rust 1.89.0 and 1.100.1 each passed 102 tests with default features disabled and 108 with all features, including doctests. We used `cargo test --frozen --workspace --no-default-features` (`-p kor` on 1.89.0) and `cargo test --frozen --workspace --all-features`. In `core/kor/tests/regions`, `cargo test --frozen --workspace` passed all four cases on both compilers. This separate workspace has its own lockfile and default features disabled.

In disposable copies, focused test runs caught 51 deliberate faults across composition and inspection (25), settings (10) and the independent host (16). Examples included leaking a private input, binding a different ledger than the caller requested, losing a setting's origin and ignoring a removed dependency during a preview. Two regressions also failed before the fixes. Naming a group and its sole matching child produced a false conflict. Reordering siblings changed the reported reason for a choice.

The [Rust checks](../../CONTRIBUTING.md#rust-checks) cover formatting, Clippy, documentation and the portable dependency tree. The library compiled for Windows x86-64, Linux musl on i686 and x86-64, FreeBSD x86-64 and `wasm32-unknown-unknown`. The separate workspace also compiled for WebAssembly. Only Windows ran the binaries. These checks cover static composition and synchronous calls. [F7](#f7-verification) extends the evidence across suspension.

## F7 · Carry execution scope

A caller can [choose a destination for one operation](../../core/kor/README.md#run-work-in-context) and let another task continue it. A contributor can [give a resource to the host](../../core/kor/README.md#let-the-host-finish-cleanup) and know which facts its callbacks will see. The [capability graph](../architecture/capability-graph.md#what-travels-with-the-work) separates root, installation and operation ownership.

| Intent | Public expression | What KoR owns |
| --- | --- | --- |
| Keep a choice local to one operation | `app.scope(work).with(destination)` | Carry an immutable snapshot across polls and restore the previous one on exit. |
| Require a fact before any effect | `app.scope(work).requiring::<Caller>()` | Reject a missing caller before polling the body. |
| Bound this caller's wait | `app.scope(work).until(timer)` | Drop this operation when its signal resolves. Other waiters can finish shared work. |
| Hand work to another task | `Scope::current()?.carry(work)` | Transfer the facts explicitly. Each task owns its wait. |
| Keep a contributor's guard past a helper's return | `Scope::keep(guard)?` | Release it with the current operation or installation, including on cancellation. |
| Let the host close an owner | `managed(inbox)` or `managed_by(make_inbox)` | Use one public lifecycle contract for KoR and independent contributors. |
| Find out what is open | `app.of::<Inbox>().providers()` | Report the phase, outstanding leases and the owner's separate readiness observation. |
| Finish the application | `app.shutdown().await` | Close admission, let scoped operations retire and drain in reverse dependency order. |

**Exit.** Interleave two independent hosts and two narrow callers on one executor. Cancel the caller driving an in-flight private socket open. Show the surviving caller finishes with the same installation facts and the other host stays isolated. Observe service readiness changing independently of the socket. Shut down the host without importing the private types. Prove the same ownership rules with unrelated resources.

### Scope owns work

Calling an ordinary helper leaves the current owner in place. An `app.run` call, a bound call or an `app.scope` operation gives its own work a lifetime. An installation has the host's lifetime. This is the ownership boundary F8 needs, even when no one enables `watch`.

A contributor can [hand a Rust guard to that owner](../../core/kor/README.md#let-the-scope-keep-a-guard). The owner releases guards in reverse order under their scope on completion, cancellation, deadline or unwind. Keeping a copy of the facts cannot prolong that lifetime or reopen it. A carried operation has its own guards. Callers still control their own leases and explicitly spawned tasks. Owners that need asynchronous cleanup use `Lifecycle`.

### F7 verification

The [independent host](../../core/kor/tests/regions/tests/lifecycle.rs) installed [private listeners](../../core/kor/tests/regions/accounting/src/inbox.rs) under `erp/accounting` and in a separate app. Caller A overrode the clock with 99 and canceled after binding a loopback port. Caller B completed the same acquisition. The nested owner observed 42 throughout and the standalone owner observed 7. Neither saw the caller's tenant. The alternate listener stayed idle.

Pausing intake changed readiness to `Unavailable` while the listener stayed open with one lease. After final release, the port remained occupied through a suspended close. Awaiting host shutdown released the port and completed the [private period handoff](../../core/kor/tests/regions/regions/src/erp.rs) exactly once. The other host kept operating.

- [Ownership tests](../../core/kor/tests/ownership.rs) bind real sockets. Completion releases a port even if the future remains in memory. Cancellation on another thread releases guards in reverse order. A saved scope cannot reclaim a finished operation. A branch guard sees its own installation facts during host shutdown.
- [Scope tests](../../core/kor/tests/scope.rs) exercised thread handoff, deterministic clock and ID inputs, missing facts, deadline, nested errors, cancellation, unwinding, replaced wakers and a panicking destructor.
- [Shared owners](../../core/kor/tests/shared.rs) and [TCP listeners](../../core/kor/tests/shared_listener.rs) exercised late lease requests, failed opens, simultaneous release, waiting shutdown and cleanup after a canceled driver.
- [Lifecycle tests](../../core/kor/tests/lifecycle.rs) removed the accounting example. An owner factory originally received its scope after dependents had run. Two tests failed when a dependent inspected it or requested a lease during startup. The host now attaches the owner at construction, before exposing it. A retained lease drops before the owner drains, regardless of declaration order. Static previews skip readiness callbacks.

On the working tree based on `a8b201f05467`, Rust 1.89.0 and 1.100.1 each passed 124 tests with default features off and 130 with all features, including doctests. Commands were `cargo test --frozen --workspace --no-default-features` (`-p kor` on 1.89.0) and `cargo test --frozen --workspace --all-features`. The [independent workspace](../../core/kor/tests/regions/Cargo.toml) passed all five cases with `cargo test --frozen --workspace` on both. Its F7 case passed 60 consecutive runs on 1.89.0. Each shared-resource test binary passed 30 runs with eight test threads.

Disposable workspaces caught 56 deliberate failures across scope (19), shared acquisition (10), lifecycle integration (14) and the independent host (13). Focused reruns included `cargo +1.89.0 test --frozen -p kor --test lifecycle` and the independent workspace's `cargo +1.89.0 test --frozen --workspace --test lifecycle`. Cases included leaking tenant facts, switching clocks, forgetting a wake, admitting late work, treating an open socket as ready, reversing cleanup order and skipping the private contributor.

The [Rust checks](../../CONTRIBUTING.md#rust-checks) passed. Stable compiled the core for Windows x86-64, Linux musl on i686 and x86-64, FreeBSD x86-64 and WebAssembly. The independent host also compiled for WebAssembly. Runtime evidence comes from Windows. Repetitions exercise particular schedules and provide no exhaustive concurrency proof.

**Boundaries.** The host supplies the executor and timer. Explicit handoff copies facts, with cancellation owned by each task. A failed synchronous startup uses ordinary Rust destruction. Async cleanup needs a committed owner and an awaited shutdown. Outstanding leases and scoped work must retire for shutdown to finish. See [F9](#f9-verification) for timeout reporting and retry.

## F7.1 · Start an application and list its modules

**Implemented in Wave 1C.** A file-processing command grows through independently authored Cargo contributors. Its entire conventional entry point stays `kor::main!();`. A second program embeds the same modules and makes a different choice. A third party can replace the startup report without changing either application. See the [author experience](../study/2026-12-31-bootstrap/README.md) and [experiments](../study/2026-12-31-bootstrap/evidence.md). [The current guide](../../core/kor/README.md) covers both entry points.

### Dependency order

| Work | Needs | Functional outcome and proof |
| --- | --- | --- |
| A · Speak in terms of the application | F0, F4, F5, F7 | Expose the validated host as `App`. Keep the construction state distinct and move `Plan` behind the application. Compile an explicit embedder covering pre-build inspection, fixed requirements, binding, startup failure, scoped work and cleanup. Preserve a single root throughout. Keep existing structural queries available under a clear name. |
| B · Describe a contributor | F0, F1, F2 | Accept an ordinary typed factory and optional plain descriptor. Read the description before construction. Check missing fields, package fallbacks, explicit display overrides, redaction and two installations with distinct paths. A descriptor-only module needs no lifecycle hooks. |
| C · Publish independent roles | A, B, F3, F6, F6.1, F7 | Publish two interfaces from one owner and add a third from an independent crate without editing Core. One role changes state that a second observes. Prove two independent installations and one cleanup apiece. Make unrelated Rust traits invisible. Exercise a real async role before settling the authoring syntax. |
| D · Compose from Cargo | A, B, F6.1 | Turn opted-in direct keys into typed entries using the same resolver as manual composition. Include an application-owned module and a contributor that brings its own family. Verify host overrides and private helpers. Remove the launcher and run the explicit path on the portable build. |
| E · Run and report | C, D, F5, F7 | Run a finite job, a service with an explicit stop signal and an embedded host. End each lifetime with the appropriate cleanup, including body failure. Let an independent renderer query the same static inventory as the application. |

A and B can proceed independently. After they meet, C can exercise handwritten factories while D proves the launcher. Combine both in E. Keep build-time expansion and any executable runtime outside the pure dependency graph. Reuse Rust signatures, F6.1 choices and F7 ownership. A second resolver, a central list of roles or a privileged banner would each need an independent justification.

### Acceptance cases

| Challenge | Required observation |
| --- | --- |
| Grow the application | Save the bytes of `main.rs`. Add, remove and re-add a contributor with ordinary Cargo commands in the same target directory. Results change and the entry point stays byte-identical. Test opt-in body and embedded forms independently of the conventional launcher. |
| Decide what participates | Match `kor-counter` and `vendor-kor-counter` together. Preserve the local keys. Reverse the order, try a plain alias and an opt-in alias, and reject a matching crate with no valid entry. Check near misses, inherited workspace keys, inactive optional and target dependencies, dev/build helpers and transitive packages. Fail unsupported cases with a remedy. |
| Respect application choices | Compose two roots with different participation in one process and two binaries in one package. A local or explicitly disabled input stays out of the other host. Deliberate prerequisites compose recursively. An unresolved tie stays visible. No implicit publication, provider election by load order or network activity from discovery. |
| Inspect without demand | Read optional metadata before constructing the owner. After successful composition list participating installations with their provenance. Compare the LinqR result with the rendered rows. Include an empty app, missing metadata, two roles, duplicate placements, a dormant module and a failed composition. Reading or rendering adds no constructor, status callback, lease, provider invocation or watch. |
| Replace the renderer | Use a separate crate that depends only on published contracts. Add an optional pillar section and remove it again. Quiet mode and a replacement renderer preserve composition, application output and cleanup. Count an installed renderer once. Muting it changes no rows. Uninstalling it removes its row. |
| Break the guarantees | Make aliases collide, erase a vendor, instantiate per role, share state across roots, omit a shutdown or read health during the listing. Tests must fail for the intended reason. Rerun the F0 through F7 cases, independent host and portable matrix. |

**Exit.** A fresh author can explain their application using its work and dependencies. An outside author can ship a contributor or a renderer without editing KoR. Remove the example domain and renderer. The same public inventory still explains the remaining modules. Record the compiler results, actual dependency costs and unresolved limits before proceeding to F8.

### F7.1 verification

The [API review](../study/2026-12-31-bootstrap/README.md#review-of-f0-through-f7) asked what has to change when an application grows. The [Cargo exercise](../../scripts/check_bootstrap.py) read 33 bytes from a file, added a word counter, removed it, restored it and combined it with a line counter. The output changed to include seven words and three lines. The bytes of `main.rs` stayed identical.

| Public behavior | Implementation and evidence |
| --- | --- |
| Start or embed | [Cargo discovery](../../core/kor-macros/src/lib.rs) emits typed module calls for the active direct keys in sorted order. [The launcher](../../core/kor/src/launcher.rs) drives a root-scoped body and awaits shutdown after either success or error. [The lifecycle tests](../../core/kor/tests/launch/tests/launch.rs) exercise a real command, a service blocked on an explicit stop signal, failed validation, a failed file acquisition and a failed body. |
| Describe and inspect | [Inventory tests](../../core/kor/tests/inventory.rs) distinguish four modules from 12 structural entries. They query detached rows after host drop, check missing and overridden fields, and verify that lookup still uses the original placement. [The report](../../core/kor/src/report.rs) reads the selected renderer without invoking a provider. An [independent contributor](../../core/kor/tests/launch/console/src/lib.rs) queries the rows with LinqR. Muting the renderer preserves the work and row count. Removing its package removes its own row. |
| Publish several roles | [Role tests](../../core/kor/tests/roles.rs) exercise a real pending async operation, concurrent first demand, nested installations, installation scope and one cleanup per constructed owner. [Three independent crates](../../core/kor/tests/regions/tests/roles.rs) share a contract without teaching Core about it. The [implementation](../../core/kor/src/roles.rs) captures the installation's own lazy instance directly. A type search for a private owner would also find an enclosing installation of the same type. |

**Migration.** `App::builder()` creates an `AppBuilder`. Helpers that name an unbuilt host must now use that type. `App::new()` remains a compatibility spelling. After validation, `App` is the public host, including for existing `Plan` signatures. Use `structure()` for the former all-values `modules()` query and `InstallationInfo` for its rows. `app.modules()` now returns `ModuleInfo` for participating modules only.

**Verification on Windows.** Rust 1.89.0 and 1.100.1 each passed 147 workspace tests including doctests with all features, six independent region tests, three launch tests with each of two renderer configurations and 24 Cargo cases including three expected compiler failures. The portable `kor` package passed 136 tests with default features off on 1.89.0. Stable passed the same cases plus four macro tests in the workspace. Formatting, Clippy and rustdoc passed. Stable built the portable package for Windows x86-64, Linux musl on i686 and x86-64, FreeBSD x86-64 and WebAssembly. Discovery, all features and the independent region workspace also built for WebAssembly. These cross-builds establish compilation only. See [commands](../../CONTRIBUTING.md#rust-checks) and [CI](../../.github/workflows/rust.yml).

Disposable copies caught ten deliberate faults. Two lost a vendor or collapsed aliases. Five bypassed host validation, split an owner by role, shared it across installations, skipped its cleanup or constructed it in caller scope. Three omitted launcher shutdown or read live status during inventory or report generation. Removing all example and test directories still left both the portable library and launcher buildable.

**Costs and limits.** The portable graph still has only `linqr` with its defaults off. `discovery` adds the optional host-side `kor-macros` crate with `syn`, `quote`, `proc-macro2` and `toml_edit`. `launcher` adds `futures-executor` and its five transitive runtime dependencies. It does not supply an I/O reactor. `futures-channel` belongs only to the independent test service.

- Exact target triples and crate-local predicates in target tables require an explicit alias or exclusion. A custom library name must be addressable through the normalized local key. A missing `module()` gets rustc's ordinary diagnostic. A package factory is ordinary Rust and must defer any work it wants KoR to own.
- A manual factory may attach `kor::package!()`. The role macro supplies it automatically. The documentation URL requires an explicit display field. The role block accepts inline implementations of dyn-compatible `Send + Sync` interfaces. Handles may outlive shutdown.
- The banner describes successful composition before startup. A resource can still fail to open. The launcher awaits cleanup on returned errors. Panic recovery and a timeout for outstanding scoped work remain outside this milestone.

## F8 · Maintain a question on demand

Start from the [F7.1 inventory](#f71--start-an-application-and-list-its-modules) for placement and origin. Join by installation to F4 and F6.1 choices and F7 observations. A health transition changes the live answer while the loaded module count stays fixed. Keep the one-shot banner independent of the watch. Drive real changes in availability of the F6 `Shared` resource without Data. Keep [watch declaration and consumption](../architecture/capability-graph.md#from-a-declaration-to-a-live-answer) separate. Start with the existing APIs exercised by the [LinqR probes](../study/linqr-watch.md).

```rust
fn monitor() {
    let required = Capability::watch(|c| c.required);
    let missing = required.watch(|c| c.unavailable());

    missing.when(report_outage).otherwise(clear_report);
}
```

**Intent review.** A question states the condition once. `when` and `otherwise` describe its consequences. Each key has independent membership. Existing outages stay quiet. A departure supplies the last matching value. The [declaring scope](../architecture/capability-graph.md#who-owns-a-reaction) retains the reaction and releases it at the end of its lifetime. Removing a requirement or losing evidence can clear a report. A recovery announcement requires positive evidence through `required.watch(|c| c.available())`.

**Ownership.** Call `monitor()` from `kor::main!`, `app.run` or `app.scope`. The helper can return and the caller can continue serving. Its scope retains the reaction through the same F7 handoff as any other guard. Use `.react(monitor)` on a module or builder to declare work before startup. An unscoped caller can request an immediate group result with `app.react(monitor)?`. Use `.on(change, handler)?` or `.subscribe(handler)?` to keep a handle yourself.

**First demand.** In a running scope `when` establishes the silent baseline. Changes that race assembly wait in the existing bounded queue. `otherwise` installs the departure handler before delivery. With just `when`, the next publication can deliver after the statement. If a change arrived during registration and the source falls quiet, the call or poll boundary drains it. No destructor opens a source or calls a handler.

**Failure.** The owning call or poll reports `RunError::Observation` or `ScopeError::Observation`. A later refusal wakes the waiting operation. A bound function keeps its return type and reports to its parent. The host exposes `app.listener_errors()`. Code after `when` may run before that boundary. Choose an explicit result if the next action depends on success.

**Exit.** Run the [watch acceptance cases](#watch-acceptance-cases) below. Keep the same behavior when a watch is declared by a nested module. Show an outage already in the initial answer without sending a new alert. Exercise both occurrence routing (`Router`) and net answer comparison (`KeyedView`) through public APIs. A failed subscription must leave no listener attached. Use the same public path for the framework's events and the application's events.

### F8 verification

The [`watch` feature](../../core/kor/Cargo.toml) enables LinqR 0.4.1's `Router` for occurrences, `linqr-stream`'s `KeyedView` for answers and `linqr/policy` for the `#[rules]` macro. One Rust definition of `available()` and `unavailable()` works on both rows and query proxies. The portable graph stays unchanged. Both forms use the same [registration and cancellation path](../../core/kor/src/watch.rs). KoR adds no worker, clock or executor.

| Evidence | What it exercises |
| --- | --- |
| [Ordinary functions](../../core/kor/tests/scoped_watches.rs) | Publish on the next line, race the first read and branch assembly, deliver a quiet change during installation, isolate a nested call inside a group, unwind, refuse another host and wake an idle operation after revocation. |
| [Scoped reactions](../../core/kor/tests/reactions.rs) | One projection per match across both branches, buffered refresh while establishing the baseline, withdrawal of the previous visible value, nested declarations, wrong-host refusal, group rollback, synchronous ownership and unchanged installation paths. |
| [Operation ownership](../../core/kor/tests/reaction_scope.rs) | Move work between threads. Finish one operation, cancel another and hit a deadline on a third while the application continues listening. |
| [Occurrences](../../core/kor/tests/events.rs) | Equal events, independent filters and hosts, a full queue, replacement during delivery, a failing rule, listener panic and rollback on startup failure. |
| [Keyed answers](../../core/kor/tests/answers.rs) | Idle refinement, independent baselines, projection equality, replacement at capacity, canceled edits, revocation between projection and delivery, gaps and overflow isolated to a slow listener. |
| [Acquisition and release](../../core/kor/tests/refresh.rs) | Concurrent first listeners share one loopback socket. Signals before and during the first read converge. Commits during a blocked projection stay distinct. Partial reads stop the watch. Tests revoke during a read, narrow with a new grant, cancel a wait and drain an admitted callback. |
| [Host observations](../../core/kor/tests/watch_shared.rs) | Existing outages establish a silent baseline. A failed bind and retry, pending open and close, lease counts and readiness signals update the answer. An older slow health sample cannot replace a newer one. A question prepared before startup finds a resource created during startup. Health reads stop with the operation. No observation takes a lease. |
| [Independent contributors](../../core/kor/tests/regions/tests/lifecycle.rs) | A sibling watches the accounting inbox from another crate. A tenant can also listen from an ordinary function. Each handler sees its own facts when the inbox changes. Pausing intake changes availability while the lease stays live. |

The [acceptance cases](#watch-acceptance-cases) distinguish an occurrence, a complete commit and a request to refresh. Callers can inspect `initial()` and `current()` on an owned observation. A module installs handlers for subsequent changes. New admissions stop on release or revocation. An interrupted listener reports the cause through `error()` or `finished().await`. The host exposes `listener_errors()` for installed listeners.

**Regression checks.** The seven public watch suites and the F7 guard suite passed 60 consecutive runs each. Eight faults injected in disposable copies broke the expected tests for delivery during assembly, draining a quiet queue, supervision, waking a suspended owner, prompt release, cleanup order, installation facts and nested ownership. Earlier checks caught five other changes to reaction handling. They rejected firing `when` on a modification, dropping `otherwise`, accepting another app's question, allowing a nested call's reaction to escape, and retaining reactions until a completed future was dropped. The earlier acquisition checks also caught lost refreshes, stale signals, health reads outliving their owner and a panicking listener stopping healthy peers. Removing the test programs left the library buildable with and without `watch`.

**Limits.** The producer supplies complete rows and owns the truth of the snapshot. Ordered commits must be consecutive. A gap, incomplete read or overflow of a keyed listener's queue ends that observation. Reattach for a fresh baseline. A full occurrence queue refuses the publication before acceptance. A refresh may coalesce signals. Handlers run synchronously, and concurrent registrations can wait for the first read. The source and listener scopes remain separate. The application decides which readers can share authority and when to revoke it. F9 adds opt-in retry for shared opens, aggregate availability and timed conditions.

## F9 · Recover and shut down

Observe a real dependency leaving and returning. Distinguish an optional loss, a transient failure and an incompatible configuration. Keep caller deadlines separate from shared cancellation. Test a timed condition with explicit clock input from `F7` while the source remains quiet.

**Exit.** Lose one of two eligible routes, then both, then restore one. Compare the individual changes with the collective answer and affected consumers from `app.edges()`. Unrelated work continues. Call `app.shutdown().await` during recovery and during an admitted callback. Reject new work, drain or account for outstanding work, then release dependencies in reverse order. Report a timeout honestly if work remains. No retry may reopen a released source.

### F9 verification

A delivery service can [watch the consumers of a relay](../../core/kor/README.md#report-an-outage-only-when-every-route-fails). Removing the service leaves four reusable choices.

| Author intent | Public expression | Evidence |
| --- | --- | --- |
| Find the inputs that lost every route | `app.of::<Relay>().all_unavailable()` | [Two real listeners](../../core/kor/tests/availability.rs) serve a collection and a pinned optional input. Losing the pinned route affects only one. Replacing a route in one observation leaves the collective answer unchanged. `any_available()` requires positive evidence. |
| Page after ten seconds of continuous loss | `blocked.for_at_least(grace).when(page)` | [Timed answers](../../core/kor/tests/timed.rs) measure from first observation, preserve the latest projection and reset absent keys. Clock advances preserve the source revision. Revocation and gaps end the episode. |
| Retry only a failure the contributor understands | `Shared::new(open).retry_when(next_attempt)` | [Acquisition tests](../../core/kor/tests/recovery.rs) occupy a real port. One waiter times out while another recovers. An incompatible address returns its original error. Last release and shutdown both stop recovery, including inside the final signal poll. |
| Bound the wait for shutdown | `app.shutdown_until(deadline).await` | [Shutdown tests](../../core/kor/tests/shutdown.rs) hold a lease and pause an admitted callback. The deadline reports outstanding work. Intake stays closed, the callback retains its guard and resumed cleanup releases the port. |

In the [independent workspace](../../core/kor/tests/regions/tests/lifecycle.rs), Accounting exposes [a question about its private feed](../../core/kor/tests/regions/accounting/src/inbox.rs). A host selects a nested installation and supplies its tenant and watch clock. A paused inbox pages the affected desk after ten quiet seconds. The consuming crate never names the socket or error type.

**Regression checks.** Disposable copies caught fourteen changes. Six altered provider selection, unknown evidence or timing. Four bypassed retry waits, attempt numbers, outage visibility or the final stop check. Four broke guard lifetime, draining, deadline wake retention or cleanup counts. The library built with the test programs removed, both with and without `watch`.

**Boundaries.** The [capability graph](../architecture/capability-graph.md#loss-time-and-recovery) distinguishes a change in readiness, a failure to open and a loss of stream continuity. The application decides whether alternatives are interchangeable. A stopped observation needs a fresh baseline. The host supplies time and drives futures. A shutdown deadline can interrupt only work that yields.

## F10 · Explain what happened

Use the facts and causal edges retained throughout `F0` through `F9`. Trace a direct Cargo key, an explicit installation and a prerequisite brought by another contributor. For each, connect the installation to its roles, effective choices, active demand, present owner and last meaningful change. Explain how an installed provider can remain idle. Let a human and an agent ask the same questions through LinqR queries without reconstructing decisions from logs. Inspecting an idle application must leave its resources idle.

**Exit.** Query why a resource is open, which installations depend on it, and which required operations lose service if it disappears. Compare a proposed selection or rule change against the same captured facts, then compare the prediction with an actual change. Identify incomplete evidence and opaque Rust callables explicitly. Inspect again after last release and `app.shutdown().await`, confirming inspection itself keeps no observed resource alive.

### F10 verification

A host can keep an answer for later review. A contributor can offer the same facts through its own interface.

```rust
let facts = app.explain();
println!("{}", facts.why("mail/relay")?);
let affected = facts.without("mail/relay")?;
let blocked = affected.query(|input| input.blocked).count()?;
```

| Question | Evidence |
| --- | --- |
| Where did this input come from? | A [separate application](../../core/kor/tests/launch/tests/explain.rs) follows an explicit report to a provider supplied through a direct Cargo key. With the feature off, the optional input is empty. [Repeated roles](../../core/kor/tests/roles.rs) resolve to their own nested owner. In a [two-app test](../../core/kor/tests/explain.rs) an evidence reader receives neither scope and the caller recovers its context. |
| Why is it open? | A [loopback listener](../../core/kor/tests/explain.rs) goes from idle to leased to released and stopped. Earlier captures survive shutdown and dropping the app. The port can be rebound immediately after release. [Owner evidence](../../core/kor/tests/resource_evidence.rs) covers waiting, retry and incomplete cleanup. |
| Who would lose service? | [Selected inputs](../../core/kor/tests/explain.rs) distinguish a blocked requirement from an affected optional input or a collection with another route. A deferred call counts only during dispatch, even if it unwinds. An [independent host](../../core/kor/tests/regions/tests/lifecycle.rs) predicts which desk will get an outage notification and checks the actual F9 notification without importing the private feed type. |
| What would a change do? | The same test suite uses LinqR `except` in both directions on one capture. A second app selects the predicted replacement and returns its value. The original caller still gets its original value. |

**Regression checks.** Disposable copies caught health probes during inspection, incorrect lease and retry evidence, premature cleanup, selection of a sibling role owner, false reports of lost routes, missing dispatch counts, lost readiness observations and unrecorded shutdown. The library built without the tests, with and without `watch`.

**Limits.** [The capability graph](../architecture/capability-graph.md#explain-a-running-app) distinguishes the consequences of losing a selected route from revalidating a changed composition and measuring live health. IDs are local to a capture. Owners report independently. The host can count leases without knowing who holds each one. A custom owner can decline to report activity. Inspection never executes opaque provider bodies to infer missing evidence.

## F11 · Remove the examples

Close **Wave 1C** by running a one-shot program, an embedded composition and a long-lived application through the same public interfaces. Compare `main.rs` before and after adding a contributor to the conventional application. Require an empty diff when startup intent stays the same. Remove the example code, the banner and then the launcher. Re-run the retained cases against explicit composition. Account for every remaining dependency and every concept a module author must learn. Revisit anything that forces a pure module to participate in a runtime it never uses.

**Exit (closes Wave 1C).** Show which responsibilities ordinary Rust and LinqR already fulfill, which KoR must retain and which decisions belong to later pillars. Confirm there is no dependency on Data, Web, Media, a storage adapter, Koi or S², and move optional file-format parsing cleanly behind its feature or contributor boundary. Review the result against all nine laws.

### F11 verification

**Wave 1C closed.** Two responsibilities moved. The [application](../../core/kor/src/compose/lifecycle.rs) owns the lifetime of the work. A host that already has an executor can call `app.launch(body).await`. The [native entry point](../../core/kor/src/launcher.rs) delegates to the same operation. A contributor that only wants to add a startup message can depend on `report` alone. [The dependency review](../architecture/capability-graph.md#what-a-module-author-needs) accounts for the remaining types and packages.

**What stayed the same?** On Rust 1.89 and stable the [Cargo exercise](../../scripts/check_bootstrap.py) added, removed and restored a counter. The command read the file once and gained the correct count. The bytes of `main.rs` stayed identical. The [native service](../../core/kor/tests/launch/tests/launch.rs) waited for an explicit stop signal. The [independent renderer](../../core/kor/tests/launch/console/src/lib.rs) rendered an embedded app's report without Cargo discovery, a deployment reader or an executor.

**What survived removal?** The [subtraction check](../../scripts/check_subtraction.py) copies just the libraries, manifests, library guide and lockfile into a disposable workspace. The original applications and integration suites stay outside it. A [new consumer](../../scripts/subtraction/retained.rs) supplies one ordinary worker setting. The same calculation needs four batches under the convention and two under a host override. Both hosts keep their answers.

| Source removed from the copy | Retained behavior |
| --- | --- |
| Deployment reader and all original examples | `kor::main!` runs the command with a banner. The embedded host and live service still work. |
| Startup report | `kor::app!` still composes the command. The host drives the service itself. The built-in launcher feature is off from this point. |
| Native launcher | Explicit composition still runs all three cases. The build also drops KoR's discovery macro. |
| Watch entry point | The two finite cases still work. Outside build-host macros the only library under `kor` is `linqr` with defaults off. |

The service uses the worker setting as its threshold. Two real leases on one loopback socket pause intake. The host resumes polling and the first release resumes intake. The cycle repeats. The last release frees the port. Ending the operation disconnects the reactions and the app reports closed.

**Review against the [nine laws](../../VISION.md#nine-founding-laws)**

| Law | Check |
| --- | --- |
| Irreducible declaration | The worker contributor supplies one setting. It declares no health hook, runtime, launcher or display metadata. |
| Guarantee-driven composition | Failed startup skips the body. A returned error reaches the embedder after cleanup. |
| Path-independent correctness | The conventional and explicit entry points share the same calculation, choice resolution and application lifetime. |
| Progressive complexity | A finite call and a live reaction consume the same module without changing it. |
| Architectural sufficiency | Rust supplies polling and destruction. LinqR supplies matching and keyed comparisons. KoR retains scoped ownership, composition and the order of cleanup. |
| Developer sovereignty | The host pins a worker count, chooses its own executor and can skip rendering even when two banners conflict. |
| Demand-driven activation | Declaring the reaction leaves the socket idle. A lease opens it and the final release frees it. |
| Make intent executable · retrospective | The finite and live callers use the worker directly. Asking for confirmed recovery still requires a positive readiness condition. |
| Open decisions, inherited composition · retrospective | An independent renderer can replace the report. Removing it leaves the worker and its callers intact. The [outside checks](#open-decisions-across-the-foundation) extend that question to provider choices. |

**Regression checks.** Six changes in disposable copies failed as intended. The [host tests](../../core/kor/tests/shutdown.rs) caught an early return on failed startup, a body outside its scope and missing shutdown. The [launcher tests](../../core/kor/tests/launch/tests/launch.rs) caught missing cleanup after a banner error and a quiet launch trying to render. The dependency check caught a renderer pulling in discovery.

**Limits.** A canceled future or panic cannot await cleanup. The embedder retains the app and can finish with `app.shutdown().await`. Shutdown waits for outstanding leases. WebAssembly checks compile the portable interfaces. Native checks exercise sockets, signals and cancellation. No pillar, storage adapter or external service participates.

## F11.1 · Let a contributor declare what it needs

A journal can offer posting, account balances and audit entries. Its author writes `from Journal::new;` alongside the three role implementations. `fn new(opening: Option<&OpeningBalance>) -> Self` describes the only new choice. A host that supplies no opening balance can use the original contributor unchanged.

The [review and decisions](../study/f11-contributor-review.md) connect F3 binding, F6.1 visibility, F7 ownership, F7.1 roles, F10 explanation and the F11 dependency checks. The [contributor guide](../../core/kor/README.md#publish-a-contributor) gives a complete example and [import changes](../../core/kor/README.md#imports-in-f111).

### F11.1 verification

| Question | Evidence |
| --- | --- |
| Can an outside author do this? | The [journal](../../core/kor/tests/regions/regions/src/journal.rs) takes a private opening balance in each [branch](../../core/kor/tests/regions/tests/roles.rs). The same three roles observe the same journal within a branch. Debiting the west leaves the east unchanged. |
| What does build check? | [Ordinary constructor inputs](../../core/kor/tests/role_inputs.rs) include a pinned setting and a collection. Missing inputs, cycles and a deferred choice for an installation-owned input fail before demand. An owner appears once in the input graph. The projections still lead back to it. |
| Who creates and owns the instance? | [Role tests](../../core/kor/tests/roles.rs) cover nested installations and concurrent first use. A reusable binding racing a direct call prepares one set of inputs. A cached role skips its prerequisites. A failed acquisition permits retry. |
| Which scope wins? | On a call, the owner and caller can use the same temporary provider under different facts in either argument order. At startup, a shared retained prerequisite belongs to the host in either root order. The constructor itself always runs in its installation. |
| What survives failure and shutdown? | [Retry and cleanup](../../core/kor/tests/role_startup.rs) demonstrate that a failed startup does not publish an owner tied to a discarded pool. The client closes before its pool even when declared first and used only after startup. |
| How much must the author learn? | [Signatures](../../core/kor/tests/arity.rs) cover five mixed inputs and twelve ordered inputs. [Imports](../../core/kor/tests/imports.rs) leave application names free. [Diagnostics](../../core/kor/tests/diagnostics.rs) identify the failing branch, preserve the cause and omit the setting value. |

On Windows, Rust 1.89.0 and stable 1.100.1 each passed 261 workspace tests with all features, including doctests. The [external host](../../core/kor/tests/regions/Cargo.toml) passed seven cases without `watch` and ten with it on each compiler. The bootstrap and subtraction checks passed on both. Removing the optional parts left only `kor`, `linqr` and the consumer.

In disposable copies the role tests caught seven deliberate regressions. They detected a caller's facts leaking into an owner, startup taking the first root's facts, stale roles after retry, premature pool cleanup, repeated acquisition, lost setting provenance and constructor inputs counted after construction. Separate checks caught a discarded opening balance, argument swaps, root import collisions and lost diagnostic locations.

**Limits.** Constructors are synchronous and return an owned value. A fallible input uses `acquire` and a fallible dispatch. `bind` still requires an infallible route. A caller can retain an `Arc` beyond shutdown. Rust drops the staged values if startup fails. External effects remain the contributor's responsibility.

## F12 · Establish cross-contributor connectors

Before [PoC 0](prototype.md), prove that an independently written contributor can extend another author's work. Keep Data, Storage, Media, Web and database drivers out of this proof. The [capability graph](../architecture/capability-graph.md#how-contributors-fit-together) distinguishes one owner publishing roles from several authors extending one target.

### F12.0 · Find the first missing capability

Start outside Core. Use the public API as it stands. For each case, record what worked, the first failure visible to the author and the least information another crate needs. A case solved by existing APIs is complete. Leave the library unchanged in this step.

| Intent | Try first | Evidence to collect |
| --- | --- | --- |
| Know which behavior will run | Compose a named convenience and a fallback. Query inventory, settings, `app.explain()` and a public report section. Repeat with `report` disabled. | Can the host distinguish an installed option from a chosen behavior and explain why it accepted, refused or replaced it? Can the host make a fixed decision before an installation callback opens a socket? |
| Use the same fact in two unrelated modules | Supply a contributor-defined `Region` through `AppBuilder::context` and `Module::context`. Exercise `Scoped::with`, `Scoped::requiring` and `Scope::get`. Let one consumer qualify keys and the other qualify paths. | Keep separate roots and nested overrides independent. Distinguish a declared requirement from a read hidden inside Rust. Check request-only facts before the first dependent effect, including after suspension and cancellation. |
| Extend a subject owned by another crate | Install a target twice. Give one installation two local extensions and the other zero. Try ordinary values, `values::<T>()`, `Vec<&T>`, a function returning an immutable result and startup retention. | A vector needs at least one source. An empty iterator can be valid. Startup runs later than build. Identify which case needs earlier validation or publication, which extension supplied each input, and whether removing one leaves its sibling intact. |

Reverse declaration order. Preserve explicit choices. Reject conflicting contributions with both origins when the target's rules require uniqueness. Let the target define meaningful order, including cases where order matters. Compare removal against a rebuilt host. `explain().without(...)` follows selected routes. `if_removed(...)` rechecks requirements. Neither executes the contributor's Rust to predict its meaning.

### F12.0 verification

The command host depends on [one target](../../core/kor/tests/extensions/commands/src/lib.rs). The [indexer](../../core/kor/tests/extensions/indexer/src/lib.rs) and [archive](../../core/kor/tests/extensions/archive/src/lib.rs) each offer one command. Neither imports the other. All four packages use F11.1 unchanged.

- [Region](../../core/kor/tests/extensions/tests/context.rs) travelled from the host, a nested installation and a request to both authors. The key `east:record:42` and path `east/records/42.json` survived a suspension while a second app used `west`. Cancellation ran cleanup in the request's region. `requiring::<Region>()` rejected a missing fact before polling the body. Only the operation needs to know that requirement. Keep `Scope` as it is.
- [Host choices](../../core/kor/tests/extensions/tests/choices.rs) worked with ordinary typed inputs. A preview required `Development`. A local worker required `AllowLocal`. Neither supplied `DurableQueue`. Missing support stopped build before the installation callback sent a message. A selected acquisition presented a different problem. `bind` correctly refused the fallible route. Its structured selection was available only after that message had been sent.
- [Command assembly](../../core/kor/tests/extensions/tests/assembly.rs) worked at the root with `values::<Command>()`, even for zero commands. A nested consumer could gather private commands with `Vec<&Command>`. Installing it in an empty sibling failed because that parameter promises at least one item. Two conflicting commands produced both origins at startup, after the installation callback. The target needs its own view of the visible declarations, including the empty set, before installation.

All ten checks passed on Rust 1.89.0 and stable 1.100.1 with reporting both on and off. Both configurations compiled for WebAssembly. The tests caught four changes in a disposable copy. One ignored the development requirement, one replaced the request region, one erased the second origin and one chose a default by registration order.

The next checks should demonstrate a host inspecting the actual choices once and a target publishing a checked result from local declarations. Leave the meaning of each choice to its author.

### F12.1 · Close only demonstrated gaps

Treat the following as proposed behavior. A type name is provisional until a consumer needs it.

- **Host choices and advisories.** Test production as the conservative default for the conventional host. Require an explicit development choice for development-only conveniences. Distinguish an accepted local fallback from an unsupported guarantee. An acknowledgement cannot create missing provider support. Resolve known commitments before [installation effects](../../core/kor/tests/shutdown.rs), and deferred ones before the requested effect. Honor the host's explicit choices. Expose structured facts to LinqR without requiring `report`. A `BootReport` can render the same facts. Turning it off must change no decision.
- **Scope requirements.** Keep the existing typed transport. Introduce a declaration only for an otherwise invisible requirement needed by validation or explanation. Allow runtime values to arrive with their operation. The consumers own all rules for interpreting a region.
- **Independent extensions.** Let the target crate decide how to combine typed contributions, validate conflicts and publish an immutable result. If a result must exist at build, record each contributing installation and reject late mutation. Do not call ordinary resource factories merely to inspect a definition. Require a second subject before generalizing a common two-phase protocol.

### F12.1 verification

A target can [combine declarations](../../core/kor/README.md#combine-declarations-before-startup) before the application starts. The target receives `&[Contribution<'_, T>]`. The [catalog](../../core/kor/src/compose/catalog.rs) resolves this as one collection of zero or more literal values. The [assembly function](../../core/kor/src/compose/assembly.rs) receives those exact placements. It runs outside any caller scope, after checking fixed requirements. The host then has one ordinary value to supply as `&U`.

- [Two command tables](../../core/kor/tests/extensions/tests/declarations.rs) use the same definition inside a suite. The east branch receives two local commands and the west branch receives none. Both work in either declaration order. A runtime factory offering another command stays idle. Two copies of one literal report their distinct placement sites through the contributor's typed error. No installation callback runs on failure.
- [A second target](../../core/kor/tests/assembly.rs) sums declared costs. A setting, a managed instance and a fallible source of the same Rust type contribute nothing. Neither inspection nor a removal preview reruns the function. `if_removed` tests structural viability. A rebuild can still reject the new set under a contributor's own rule.
- A host can [review its choices](../../core/kor/README.md#review-choices-before-installation) using `build_if`. The [review checks](../../core/kor/tests/review.rs) confirm that the acquired route is visible without acquiring it. A refusal preserves the host's error and prevents installation. Acceptance uses the reviewed settings after a single parse. Plain `build` creates no review snapshot.

[Selection and isolation tests](../../core/kor/tests/assembly.rs) caught two errors during review. Checking every declaration set had marked an unused output as uniquely selected. A setting parser in a nested build had also been able to read the calling application's context. The catalog now keeps validation separate from output selection and runs deployment parsers outside the caller's scope.

In a disposable workspace the tests detected eight regressions. Two reproduced those errors. The others read live evidence before review, attached owners before acceptance, parsed settings twice, leaked a caller's scope into assembly, included runtime providers among declarations or skipped the empty case.

Both operations accept ordinary Rust functions. Their bodies are opaque. Contributors must keep assembly free of external effects. A target owns the mutability of its result, including any interior mutability it chooses to expose. KoR fixes the input list at build. Neither placement nor a positive review grants a request permission.

### F12.2 · Exercise one composition across crates

Run all three cases in a standalone host, a nested suite and a second concurrent app. Use independent packages for the target, two extensions and the consumers. Give each the same public contracts a third party receives. Repeat with reporting off. No application entry point should have to name the internal phases.

The [combined host](../../core/kor/tests/extensions/tests/combined.rs) ran the indexer and archive in two concurrent apps. A standalone host selected its local worker and a nested suite explicitly chose a development preview. Both consumed the same command definitions. Their region, destination and public decisions stayed separate. The host read the chosen rows through LinqR with reporting off. With reporting enabled, it rendered the same decision in a `BootSection`.

Removing the archive affected the table without blocking the key command. The actual rebuild lost the path command, kept the key command and left the standalone host unchanged. A separate call chose a deferred destination. The missing development input prevented the command from running. The next local choice succeeded without changing the saved host decisions.

This proves selection and command execution. The sample computes the selected destination and record address. It makes no network delivery or durability claim.

### F12.3 · Remove the contributors

Run on native Rust 1.89 and stable. Compile for `wasm32-unknown-unknown`. Deliberately permit a development-only choice in production, lose one fact, cross-wire two placements, erase an origin and allow late mutation. Each failure must be observable. Remove the examples and every optional dependency. Recheck the portable graph, the nine founding laws and the smallest surviving public surface. This closes Wave 1D.

### F12.3 verification

Rust 1.89.0 and stable 1.100.1 each passed all 270 workspace tests with every feature, including doctests. The external command host passed 14 cases on each compiler with reporting on and off. Both regional configurations, both launch configurations, bootstrap and [subtraction](../../scripts/check_subtraction.py) passed. The portable build retained only LinqR 0.4.1 with defaults disabled. Stable compiled the library for WebAssembly, i686 and x86-64 Linux musl, and x86-64 FreeBSD. The external commands and consumers also compiled for WebAssembly. Those cross-builds establish compilation only.

In a disposable copy of the [command workspace](../../core/kor/tests/extensions/Cargo.toml), deleting Archive left a runnable one-command table. Deleting Indexer as well yielded an empty table. A separate host could neither clear the private map (`E0616`) nor attach another module after build (`E0599`). Six changes to the external contributors and host failed the intended tests. They bypassed the fixed or deferred development requirement, lost the request region, reported the wrong command origin, erased the second placement site or chose by registration order.

| Founding law | What survived |
| --- | --- |
| Irreducible declaration | Each extension offers a command. The application never drives an assembly phase. |
| Guarantee-driven composition | A local choice still fails a requirement for durable support. |
| Path-independent correctness | The same table and region rules work inside the suite and on their own. |
| Progressive complexity | Plain values suffice at the root. A reusable target can accept zero or more local inputs. |
| Architectural sufficiency | The existing catalog supplies placements and visibility. The existing explanation supplies the static review. |
| Developer sovereignty | The target author decides what a conflict means. The host chooses the route and whether to display an advisory. |
| Demand-driven activation | Checking declarations acquires no runtime input. The selected command runs only on a call. |
| Make intent executable · retrospective | The caller asks for a command table. The target handles collection. Asking which route won still makes the example host enumerate route names. |
| Open decisions, inherited composition · retrospective | The target owns how commands combine. Independent extensions use that public contract. The host still names its choices and the command set stays fixed after build. |

No pillar, driver, runtime or command vocabulary entered the portable library. The foundation leaves request-only facts, posture names and advisory wording with their authors. A conventional host can require explicit opt-ins using typed inputs. An arbitrary Rust body remains opaque.

## From a scope fact to an entity operation

[F7](#f7--carry-execution-scope) carries the current branch across an await. [F12](#f121-verification) lets a consumer combine declarations before startup. The [four stars](../architecture/capability-graph.md#four-stars-one-entity-operation) put both to work outside Core.

[M0.3a](delivery.md#m03a-scope-evidence) connects the two through [shared scope keys](../../core/kor/README.md#share-a-subjects-scope). A contributor can now require a branch for all participating consumers of a subject. [Data chooses the actual binding](delivery.md#m03b-routing-evidence) from that partition when work begins. [M0.3c](delivery.md#m03c-pipeline-evidence) adds an independent archive rule that changes membership within the same partition. [M0.3d](delivery.md#m03d-evidence) checks the reverse direction. A consumer with no Archive dependency cannot call its five methods. A consumer with the methods still needs the right grant from the current scope. In M1 the application chooses what to publish through Web or MCP.

The [review before M0.4](delivery.md#review-before-m04) asks for a stronger outside proof. In a conventional host, adding `kor-data-mongodb` as a direct dependency and supplying applicable configuration should suffice for a supported operation. Check presence in the inventory, eligibility under that configuration, the choice in this scope and acquisition on demand separately. Compare the actual result with an explicit host using the same provider.

[Data today](../../pillars/kor-data/src/record.rs#L19-L34) still supplies a tenant coordinate and falls back to zero. Partitioning belongs in Data. Tenancy should be optional. Let History choose an archive partition and inherit the same customer's placement and restrictions. On a fresh store without Tenancy, check that the ordinary path adds no tenant field, lookup or synthetic tenant. An existing scoped store must retain its requirements.

With several eligible providers, test the owner's election rule and an explicit default. Change one named destination while the host runs. Check that the next eligible call honors the change, a tracked edit retains its original binding and no data moves merely because the choice changed. These decisions belong to Data and its contributors. Core needs no database or tenant vocabulary.

## Watch acceptance cases

| Case | How to challenge it | Required observation |
| --- | --- | --- |
| Idle branch | Declare and refine a watch. Inspect and discard it. | Zero source reads, subscriptions, timers or background tasks. |
| First demand | Register during composition and again in a running scope. Race two first listeners. | Registration survives the statement. One compatible acquisition starts when lifecycle permits. A startup failure reaches the owner. |
| Paired reaction | Signal during the initial read. Change a matching item and then remove it. | Both branches share a baseline. Only entry and departure run. Departure sees the last matching value. |
| Ordinary helper | Register a single branch in a function, return, then publish on the next line. Repeat with a change during registration and no further signal. | The first change arrives immediately. The quiet one reaches the handler by the enclosing call or poll boundary. |
| Sleeping owner | Revoke one operation's source while the operation is pending. | The operation wakes, reports the refusal and releases its other work. Independent operations keep running. |
| Scope ends | Complete, cancel and time out three operations while the host still listens. | Each operation loses only its own reactions. No departure is invented. A saved scope cannot revive an expired operation. |
| Startup race | Pause the initial read and change the source. Repeat with the mutation immediately before the read. | A buffered subscription or snapshot cursor closes the gap. A listener converges to a fresh answer. An ordered feed preserves each promised change. |
| Late arrival | Attach a second handler after a matching item exists. | Its baseline causes no synthetic entry. Subsequent entries reach both. Initial delivery, if requested, is distinguishable from new work. |
| Two branches | Refine a watch, then consume both parent and child. Move an item in and out of just one filter. | Each branch receives its own transitions. Detaching the child leaves the parent working. |
| Two roots | Install the same listener definition under two apps. Trigger one source, then close its app. | Only that installation handles its event. The second app still receives its own events. No listener or task outlives its owner. |
| Equality | Let listeners see different projections. Change a field visible to only one. | One modification, one silent answer. Both advance continuity. |
| Access changes | Revoke one listener while the source is quiet, mid-read and just before delivery. Separately narrow a grant. | Revocation wakes and stops only that listener with a refusal. No stale delivery or fabricated exit. Narrowing safely resets or recomputes its view. The other listener continues. |
| Occurrences | Send two equal events. Separately send three invalidations during one pending read. | Both events reach their matching listener. The invalidations may share a follow-up read. |
| Atomic change | Replace one key with another in a single batch at capacity one. Add and remove the same new key in another batch. | The replacement fits. The canceled change stays silent. A partial snapshot cannot imply exits. |
| Slow listener | Saturate a bounded consumer, introduce a cursor gap and interrupt recovery. | Apply the declared backpressure or loss behavior. Report any lost continuity. Never silently coalesce promised occurrences. |
| Route substitution | Take one selected route down and bring another up in one observation. Then lose both. | Each input sees one collective comparison per complete answer. An unselected route cannot hide a loss. |
| Quiet episode | Let a match persist, edit its projection, withdraw it and admit it again between clock advances. | A tick can trigger one entry without a read. The second episode starts from its own admission. |
| Last release | Detach inside a callback and concurrently add another listener. Then remove every owner. | No lock held across user code. No new admissions after detach. Already admitted work is accounted for. No leaked tasks or callbacks. |

[PoC 0](prototype.md#p6b-current-work-and-live-answers) repeats the latest-answer cases over committed entity changes. An observation retains a temporary source. A timer sample can skip a busy read. A known invalidation still requests a follow-up. [M0 case 8](delivery.md#m0-acceptance-cases) also requires durable consequences to survive with zero live subscribers.
