# Prelude · Application foundation epic

[Current realignment sequence](realignment.md) · Keep independent roots and ordinary assembly available to contributors. Core carries the decisions an owner made. It has no fixed vocabulary for the layers of a solution.

[Current architecture review](../study/2027-01-01-architecture-review/README.md) · [Founding laws](../../VISION.md#founding-laws) · [Capability graph](../architecture/capability-graph.md) · [Prototype](prototype.md) · [Delivery plan](delivery.md)

What can an independent contributor offer to a host? Start with an ordinary Rust value or function. Let a host install the same definition twice, use it inside a larger module and remove it again. The interesting decisions are who chooses the inputs, what starts work and who can finish it.

**These are historical experiments.** The F numbers locate observations, limits and outside consumers. They describe the tested source at each checkpoint. See the [working goal](delivery.md#working-goal) and [contributor checks](contributors.md) for current work. The earlier experiments used LinqR 0.4.1 from F0.8. See the [0.4.2 migration](delivery.md#m03d-evidence) for the change to rule binding.

## Capability waves

| Wave | Question | Experiment that joins the parts |
| --- | --- | --- |
| 1A · Composition | Which values, settings and providers does this installation see? | [Two Accounting installations](#f61-verification) in a suite and a standalone host |
| 1B · Demand and ownership | Which caller starts work and who finishes it? | [A private listener](#f7-verification) with two waiting callers and an independent host |
| 1C · Running an application | What can a host discover, observe, explain and remove? | [A command, an embedded host and a service](#f11-verification) |
| 1D · Independent extensions | Can a third party extend a contributor and reuse the result? | [A command table](#f123-verification) with two, one and zero outside commands |

The [Prelude review](../study/prelude-architecture-review.md) found problems by combining features that had worked separately. A nested installation exposed different visibility and setting choices from a single standalone module. F6.1 revisited those choices after the resource experiments.

## Functional milestones

| Stage | What the author can ask |
| --- | --- |
| [F0](#f0--establish-the-root-scope) and [F1](#f1--retain-declarations-and-their-owners) | Where is this definition installed, and who owns its values? |
| [F2](#f2--resolve-configuration), [F3](#f3--compose-independent-modules) and [F4](#f4--publish-an-inspectable-plan) | Which setting and inputs will a function use? Can the host inspect a fixed choice before launch? |
| [F5](#f5--establish-demand-and-ownership) and [F6](#f6--share-a-resource-safely) | Can a caller borrow a result for one call or share one open resource? |
| [F6.1](#f61--reconcile-wave-1a-composition-seams) and [F7](#f7--carry-execution-scope) | Which choices survive nesting, suspension, cancellation and another host? |
| [F7.1](#f71--start-an-application-and-list-its-modules) | What changes when I add a direct contributor? |
| [F8](#f8--maintain-a-question-on-demand) and [F9](#f9--recover-and-shut-down) | How can a caller observe membership, recover from an outage and end the work? |
| [F10](#f10--explain-what-happened) and [F11](#f11--remove-the-examples) | What can be explained from evidence? What still works after removal? |
| [F11.1](#f111--let-a-contributor-declare-what-it-needs) and [F12](#f12--establish-cross-contributor-connectors) | Can different roles use one owner? Can a target combine outside contributions on its own terms? |

## How to work through a stage

Start from a request an author can explain. Identify who made the decision and which part Rust or LinqR already supplies. Show the smallest public use, then repeat it through an independently authored contributor. Compare observed behavior with a deliberate substitution and a removal. A failing test is a reason to ask which promise broke. The answer might require changing the test itself.

The [Rust checks](../../CONTRIBUTING.md#rust-checks) describe the maintained commands. Provider and operating system claims need observations on those systems. A cross-build establishes compilation only. The evidence below records selected earlier runs, including failures that changed the design.

## Revisit the foundation from the call site

Give a newcomer a standalone calculation. Ask them to add a contributor to one installation, then place it in a suite. Keep their first attempt and prediction of what changes in `main.rs`, the dependency tree and the running host. Ask the contributor author to do the same exercise with a dependency of their own. A hidden requirement to repeat another author's choices is worth investigating at either level.

A useful follow-up is to give one host a replacement calendar. Invoicing and reporting should both inherit the applicable calendar. A sibling can keep the convention. If either consumer needs to know every calendar implementation or repeat the host's installation sequence, trace the missing choice to its owner. The [root experiment](f0-root-scope.md) covered ownership. This calendar variation is a design question.

### What the foundation owes an async caller

Compare one ordinary async function with the same work inside `app.scope(work)`. Observe which facts are visible after suspension, who owns a guard after a helper returns and what happens when one caller is cancelled. Distinguish a failure to enter scope from an operation refusal. [The print experiment](prototype.md#p71-results) compares explicit calls with a named operation and an optional chain.

In a nested call the framework restores the outer scope on success, error and cancellation. An application should need no finalizer for scope restoration. Where the operation has its own outcome callbacks, such as a [transaction](delivery.md#m04d-transaction-boundary), those callbacks belong to that operation.

## Open decisions across the foundation

The [open decisions review](../architecture/open-decisions.md) applies to a contributor's own dependencies as well as to the host. Ask the following questions when a new choice appears.

* Who can supply the ordinary convention? Can a caller override it explicitly? Who owns a conflict between two contributions? Try both declaration orders and a second installation.
* Can the next author use the selected result without knowing the contributor's internals? Replace one provider. Compare the actual behavior with the reason given by the owner.
* What can a newcomer infer from the inventory alone? Distinguish a declared capability, a selected input, a currently leased resource and an observed readiness result. Leave an unassessed installation visible without starting a probe.
* After removing a contributor, which inputs, dependencies and work disappear? Can an independent consumer still use the ordinary path? Compare a static prediction with the rebuilt host.

F12 fixes the visible declarations during assembly. An installed contributor may own changing state. A directory of available resources can change without adding modules to the host. A [runtime allocation](../architecture/tenancy.md) is one optional use. Its policies belong to the solution and its contributors.

## F0 · Establish the root scope

The [F0 dependency graph](f0-root-scope.md#dependency-graph) starts with a portable library. An ordinary value and a reusable definition meet an empty host at installation. The [composition cases](../../core/kor/tests/composition.rs) placed Accounting directly in one host and inside an ERP in another. A longer path preserved the owning root. Either host could drop first.

## F1 · Retain declarations and their owners

The [declaration tests](../../core/kor/tests/declarations.rs) exercise the public API. A module factory can consume a plain reference with `loopback(app.get()?)`. An explicit name belongs to its parent group. The same name in two groups is legal. A duplicate in one group returns both source locations. A request for a single type with several matches fails even if one happened to be declared first. F1 makes no choice about configuration precedence or preferred providers.

## F2 · Resolve configuration

### How the binding decides

The [public examples](../../core/kor/README.md#resolve-a-setting) run as doctests. A [`Setting<T>`](../../core/kor/src/settings.rs) carries a stable public key and a typed convention. The application can pin a different value of `T` for one use. The deployment is an input snapshot. A resolved decision is an ordinary value that F1 can already install, name and share. There is no process setting registry.

| Input to this binding | Observable decision |
| --- | --- |
| Application pin, including `false` or a value equal to the convention | Use the supplied `T` and report `Application`. Removing the pin exposes the deployment input again. |
| Deployment text | The owner's `FromStr` accepts or rejects it. A successful decision reports `Deployment` and a line number when available. Invalid input reports the key, expected type and available line. |
| Absent key | Use the contributor's convention and report `Convention`. An empty string, zero or a malformed parent section counts as supplied input. |
| Unreadable file, invalid syntax or duplicate dotted key | Loading fails before resolution. No pin can turn a malformed document into a usable snapshot. |

Keys and Rust type names are diagnostic metadata. Keep them free of secrets. KoR's setting diagnostics omit the value, file path, source excerpt and original parser error. The owner still receives the typed value and controls any output it produces. File loading is explicit and synchronous. F2 adds no implicit environment reads, automatic reload, caller overrides or provider selection.

### F2 verification

The [portable cases](../../core/kor/tests/settings.rs) test independent apps, sibling modules, explicit pins and a non-`Clone` type whose parse error echoes the input. The [file cases](../../core/kor/tests/settings_file.rs) cover real changes and deletion after reading, missing files, reversed key collisions and malformed input. An independent Rust 1.89 project depended only on `kor` with `toml` enabled. It read a nonzero batch limit from line two of its file and pinned another limit for a stream. Printing both decisions exposed only their keys and origins.

On the F2 working tree based on `a8b201f`, `cargo test --locked -p kor --no-default-features` passed 27 tests and `cargo test --locked -p kor --features toml` passed 32 on Windows with Rust 1.89.0 and stable 1.100.1. The portable build cross-compiled for the [F0 targets](f0-root-scope.md#f00-portable-workspace). WebAssembly also compiled with the reader enabled. This says nothing about filesystem access on that target.

In disposable copies, the focused tests rejected nine changes. They ignored a pin, misreported its source, swallowed a parse error, shared the first app's value, leaked raw text through debug output, shifted line numbers, blamed the wrong collision line, converted a float to an integer and defaulted through a malformed parent. (See [F6.1](#f61--reconcile-wave-1a-composition-seams) for nominal setting identity when binding multiple settings through F3.)

## F3 · Compose independent modules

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

### What the plan owns

The [working example](../../core/kor/README.md#check-the-application-before-startup) combines a local reading with every reading in a region. A module requires the report once. The report function declares the inputs. The application chooses its local station. A change of station leaves the calculation and the contributing modules untouched.

The [catalog](../../core/kor/src/compose/catalog.rs) checks fixed requirements before publishing an application. An explicit choice, a collection of eligible inputs and a deferred choice answer different requests. A valid binding means the dependencies are available to invoke the provider. It says nothing about whether a future file open will succeed.

The original F4 name `Plan` remains an alias for a validated `App`. Today `App::builder()` returns an `AppBuilder`. Its `build()` produces the validated host or a composition error.

### F4 verification

The [plan cases](../../core/kor/tests/plan.rs) reject a failing nested requirement after an earlier valid one. The host drops its channel sender without sending anything. A selected file provider made zero open attempts during validation, inspection and binding. One invocation failed on a real path. LinqR found the failure in the owner's next snapshot. The original snapshot still said unknown and the alternative stayed idle.

The [execution cases](../../core/kor/tests/plan_execution.rs) distinguish two installations of the same type, share one across single and collection inputs, and catch a provider that consumes a collection containing itself. A disposable six-crate workspace separated samples, calculation, module, display, inspection and host. The inspector queried the plan using only KoR. Selecting different stations produced offsets of `5` and `-5`. An unknown station failed. `cargo +1.89.0 test --offline -p host` passed on Windows and `cargo build --frozen --target wasm32-unknown-unknown -p host` passed on stable.

On the F4 working tree based on `a8b201f`, `cargo test --locked --workspace --no-default-features` passed 56 tests and `cargo test --locked --workspace --all-features` passed 61 on Windows with Rust 1.89.0 and stable 1.100.1. The [portable targets](f0-root-scope.md#f00-portable-workspace) built on stable. WebAssembly also built with `toml` enabled. Only Windows ran the tests.

In a disposable copy, both suites passed before changes. Focused runs of `cargo +1.89.0 test --frozen -p kor --test plan` and `--test plan_execution` then caught 16 deliberate faults. These included ignoring nested requirements, rerouting a choice, treating unknown readiness as failure, opening a file while building, conflating distinct providers and losing the failing provider's name.

## F5 · Establish demand and ownership

### One function, two owners

The [public examples](../../core/kor/README.md#own-work-for-a-call-or-at-startup) load a document on each request or retain it for a batch. The loader uses ordinary Rust. The contributor chooses whether a returned `Result` is data for the next function (`provide`) or whether success supplies that function's input (`acquire`). The host decides how long the result should live.

The [catalog](../../core/kor/src/compose/catalog.rs) resolves startup requirements during build. [Execution](../../core/kor/src/compose/demand.rs) follows the selected installations. Each attempt owns its completed results in acquisition order. On success, a call returns the consumer's own output and drops its temporary values. Startup transfers the values and their installation positions to the app. Two startup roots can share a prerequisite. A running host keeps the result until release. Calls can borrow it, including through the original binding API.

An unsuccessful start can be retried explicitly. A second successful start does no more work. An operation can also run before startup, with its own temporary inputs. These observations describe the F5 experiment. F5 left external writes, concurrent sharing and asynchronous shutdown to their respective owners.

### F5 verification

The [file cases](../../core/kor/tests/file_demand.rs) use an OS lock and a second open handle. A call held the lock while reading, released it before returning and read changed contents on its next invocation. Startup held one lock across repeated calls. A second host could acquire it only after the first dropped. A failed second file open released the first lock exactly once for both owners. Creating a missing file let the same startup retry without switching to the working backup.

The [lifetime cases](../../core/kor/tests/demand.rs) record real file reads, consumer completion and release. They check cleanup after a parse error, panic and failed later startup root. LinqR saw two startup requests and three retained results because those requests shared a prerequisite. A detached snapshot kept nothing open.

A disposable four-crate workspace separated file access, indexing, a generic contributor and the host. The host counted three lines in both modes. After deleting the file, the same loader reported a call failure in one mode and a startup failure in the other. `cargo +1.89.0 test --offline -p host` passed on Windows. `cargo build --frozen --target wasm32-unknown-unknown -p host` compiled the same public surface on stable.

On the F5 working tree based on `a8b201f`, `cargo test --locked --workspace --no-default-features` passed 67 tests and `cargo test --locked --workspace --all-features` passed 72. Rust 1.89.0 and stable 1.100.1 agreed on Windows. The library built for all five [portable targets](f0-root-scope.md#f00-portable-workspace) on stable. Only the Windows host exercised file locking.

In a disposable copy, both suites passed with `cargo +1.89.0 test --frozen -p kor` and the respective `--test file_demand` and `--test demand` filters. Focused reruns caught 13 deliberate faults, including early activation, skipping a later startup root, releasing prerequisites first, ignoring a deferred selection, losing a branch name, leaking a handle and confusing requested work with retained work.

## F6 · Share a resource safely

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

Nesting exposed two needs. A group could offer a default selection to its children while keeping a provider private. A host could override one installation without changing a sibling.

| Author's decision | Expression | Meaning |
| --- | --- | --- |
| Share several contributions | `.with_all([a, b])` | Install two direct children in order. |
| Keep the implementation inside a module | `.local(x)`, `.locals([a, b])` or `.local_named("accounting", x)?` | Children in the group can use them. The parent can still export a result computed from them. |
| Choose a ledger | `.select::<Ledger>("accounting/payables")` | Use a visible named path relative to this group. An enclosing choice overrides this default. |
| Supply a setting | `.with(TLS.offer())` | The ordinary parameter `&TlsVerify` identifies the decision. The plan records its source. |
| Choose on each call | `.defer::<Ledger>()` | At least one visible named path must bind, including its transitive inputs. No provider runs at build time. |
| Inspect a decision | `app.of::<Ledger>().consumers()` | See one row per declared input, including absent optionals. |
| Preview a change | `app.if_removed("storage")?` | See which fixed consumers depend on it and whether the remaining commitments would pass. |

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

### Scope owns work

Calling an ordinary helper leaves the current owner in place. An `app.run` call, a bound call or an `app.scope` operation gives its own work a lifetime. An installation has the host's lifetime. This is the ownership boundary F8 needs, even when no one enables `watch`.

A contributor can [hand a Rust guard to that owner](../../core/kor/README.md#let-the-scope-keep-a-guard). The owner releases guards in reverse order under their scope on completion, cancellation, deadline or unwind. Keeping a copy of the facts cannot prolong that lifetime or reopen it. A carried operation has its own guards. Callers still control their own leases and explicitly spawned tasks. Owners that need asynchronous cleanup use `Lifecycle`.

### F7 verification

The [independent host](../../core/kor/tests/regions/tests/lifecycle.rs) installed [private listeners](../../core/kor/tests/regions/accounting/src/inbox.rs) under `erp/accounting` and in a separate app. Caller A overrode the clock with 99 and canceled after binding a loopback port. Caller B completed the same acquisition. The nested owner observed 42 throughout and the standalone owner observed 7. Neither saw the caller's optional tenant fact. The alternate listener stayed idle.

Pausing intake changed readiness to `Unavailable` while the listener stayed open with one lease. After final release, the port remained occupied through a suspended close. Awaiting host shutdown released the port and completed the [private period handoff](../../core/kor/tests/regions/regions/src/erp.rs) exactly once. The other host kept operating.

- [Ownership tests](../../core/kor/tests/ownership.rs) bind real sockets. Completion releases a port even if the future remains in memory. Cancellation on another thread releases guards in reverse order. A saved scope cannot reclaim a finished operation. A branch guard sees its own installation facts during host shutdown.
- [Scope tests](../../core/kor/tests/scope.rs) exercised thread handoff, deterministic clock and ID inputs, missing facts, deadline, nested errors, cancellation, unwinding, replaced wakers and a panicking destructor.
- [Shared owners](../../core/kor/tests/shared.rs) and [TCP listeners](../../core/kor/tests/shared_listener.rs) exercised late lease requests, failed opens, simultaneous release, waiting shutdown and cleanup after a canceled driver.
- [Lifecycle tests](../../core/kor/tests/lifecycle.rs) removed the accounting example. An owner factory originally received its scope after dependents had run. Two tests failed when a dependent inspected it or requested a lease during startup. The host now attaches the owner at construction, before exposing it. A retained lease drops before the owner drains, regardless of declaration order. Static previews skip readiness callbacks.

On the working tree based on `a8b201f05467`, Rust 1.89.0 and 1.100.1 each passed 124 tests with default features off and 130 with all features, including doctests. Commands were `cargo test --frozen --workspace --no-default-features` (`-p kor` on 1.89.0) and `cargo test --frozen --workspace --all-features`. The [independent workspace](../../core/kor/tests/regions/Cargo.toml) passed all five cases with `cargo test --frozen --workspace` on both. Its F7 case passed 60 consecutive runs on 1.89.0. Each shared-resource test binary passed 30 runs with eight test threads.

Disposable workspaces caught 56 deliberate failures across scope (19), shared acquisition (10), lifecycle integration (14) and the independent host (13). Focused reruns included `cargo +1.89.0 test --frozen -p kor --test lifecycle` and the independent workspace's `cargo +1.89.0 test --frozen --workspace --test lifecycle`. Cases included leaking tenant facts, switching clocks, forgetting a wake, admitting late work, treating an open socket as ready, reversing cleanup order and skipping the private contributor.

The [Rust checks](../../CONTRIBUTING.md#rust-checks) passed. Stable compiled the core for Windows x86-64, Linux musl on i686 and x86-64, FreeBSD x86-64 and WebAssembly. The independent host also compiled for WebAssembly. Runtime evidence comes from Windows. Repetitions exercise particular schedules and provide no exhaustive concurrency proof.

**Boundaries.** In the embedded case the host supplies the executor and timer. Explicit handoff copies facts, with cancellation owned by each task. A failed synchronous startup uses ordinary Rust destruction. Async cleanup needs a committed owner and an awaited shutdown. Outstanding leases and scoped work must retire for shutdown to finish. See [F9](#f9-verification) for timeout reporting and retry.

## F7.1 · Start an application and list its modules

A conventional command used `kor::main!()`. An embedded host could build its own composition. Compiling a private helper gave that helper no independent installation in the host.

### F7.1 verification

The [API review](../study/2026-12-31-bootstrap/README.md#review-of-f0-through-f7) asked what has to change when an application grows. The [Cargo exercise](../../scripts/check_bootstrap.py) read 33 bytes from a file, added a word counter, removed it, restored it and combined it with a line counter. The output changed to include seven words and three lines. The bytes of `main.rs` stayed identical.

| Public behavior | Implementation and evidence |
| --- | --- |
| Start or embed | [Cargo discovery](../../core/kor-macros/src/lib.rs) emits typed module calls for the active direct keys in sorted order. [The launcher](../../core/kor/src/launcher.rs) drives a root-scoped body and awaits shutdown after either success or error. [The lifecycle tests](../../core/kor/tests/launch/tests/launch.rs) exercise a real command, a service blocked on an explicit stop signal, failed validation, a failed file acquisition and a failed body. |
| Describe and inspect | [Inventory tests](../../core/kor/tests/inventory.rs) distinguish four modules from 12 structural entries. They query detached rows after host drop, check missing and overridden fields, and verify that lookup still uses the original placement. [The report](../../core/kor/src/report.rs) reads the selected renderer without invoking a provider. An [independent contributor](../../core/kor/tests/launch/console/src/lib.rs) queries the rows with LinqR. Muting the renderer preserves the work and row count. Removing its package removes its own row. |
| Publish several roles | [Role tests](../../core/kor/tests/roles.rs) exercise a real pending async operation, concurrent first demand, nested installations, installation scope and one cleanup per constructed owner. [Three independent crates](../../core/kor/tests/regions/tests/roles.rs) share a contract without teaching Core about it. The [implementation](../../core/kor/src/roles.rs) captures the installation's own lazy instance directly. A type search for a private owner would also find an enclosing installation of the same type. |

**Verification on Windows.** Rust 1.89.0 and 1.100.1 each passed 147 workspace tests including doctests with all features, six independent region tests, three launch tests with each of two renderer configurations and 24 Cargo cases including three expected compiler failures. The portable `kor` package passed 136 tests with default features off on 1.89.0. Stable passed the same cases plus four macro tests in the workspace. Formatting, Clippy and rustdoc passed. Stable built the portable package for Windows x86-64, Linux musl on i686 and x86-64, FreeBSD x86-64 and WebAssembly. Discovery, all features and the independent region workspace also built for WebAssembly. These cross-builds establish compilation only. See [commands](../../CONTRIBUTING.md#rust-checks) and [CI](../../.github/workflows/rust.yml).

Disposable copies caught ten deliberate faults. Two lost a vendor or collapsed aliases. Five bypassed host validation, split an owner by role, shared it across installations, skipped its cleanup or constructed it in caller scope. Three omitted launcher shutdown or read live status during inventory or report generation. Removing all example and test directories still left both the portable library and launcher buildable.

**Costs and limits.** At this checkpoint the portable graph contained only `linqr` with its defaults off. `discovery` adds the optional host-side `kor-macros` crate with `syn`, `quote`, `proc-macro2` and `toml_edit`. `launcher` adds `futures-executor` and its five transitive runtime dependencies. It does not supply an I/O reactor. `futures-channel` belongs only to the independent test service.

- Exact target triples and crate-local predicates in target tables require an explicit alias or exclusion. A custom library name must be addressable through the normalized local key. A missing `module()` gets rustc's ordinary diagnostic. A package factory is ordinary Rust and must defer any work it wants KoR to own.
- A manual factory may attach `kor::package!()`. The role macro supplies it automatically. The documentation URL requires an explicit display field. The role block accepts inline implementations of dyn-compatible `Send + Sync` interfaces. Handles may outlive shutdown.
- The banner describes successful composition before startup. A resource can still fail to open. The launcher awaits cleanup on returned errors. Panic recovery and a timeout for outstanding scoped work remain outside this milestone.

## F8 · Maintain a question on demand

An operations team wants to report newly unavailable required capabilities. It can express membership and its consequences separately.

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

### F8 verification

The optional [watch feature](../../core/kor/Cargo.toml) uses LinqR for occurrences and keyed answers. Both forms use the same [registration and cancellation path](../../core/kor/src/watch.rs).

| Evidence | What it exercises |
| --- | --- |
| [Ordinary functions](../../core/kor/tests/scoped_watches.rs) | Publish on the next line, race the first read and branch assembly, deliver a quiet change during installation, isolate a nested call inside a group, unwind, refuse another host and wake an idle operation after revocation. |
| [Scoped reactions](../../core/kor/tests/reactions.rs) | One projection per match across both branches, buffered refresh while establishing the baseline, withdrawal of the previous visible value, nested declarations, wrong-host refusal, group rollback, synchronous ownership and unchanged installation paths. |
| [Operation ownership](../../core/kor/tests/reaction_scope.rs) | Move work between threads. Finish one operation, cancel another and hit a deadline on a third while the application continues listening. |
| [Occurrences](../../core/kor/tests/events.rs) | Equal events, independent filters and hosts, a full queue, replacement during delivery, a failing rule, listener panic and rollback on startup failure. |
| [Keyed answers](../../core/kor/tests/answers.rs) | Idle refinement, independent baselines, projection equality, replacement at capacity, canceled edits, revocation between projection and delivery, gaps and overflow isolated to a slow listener. |
| [Acquisition and release](../../core/kor/tests/refresh.rs) | Concurrent first listeners share one loopback socket. Signals before and during the first read converge. Commits during a blocked projection stay distinct. Partial reads stop the watch. Tests revoke during a read, narrow with a new grant, cancel a wait and drain an admitted callback. |
| [Host observations](../../core/kor/tests/watch_shared.rs) | Existing outages establish a silent baseline. A failed bind and retry, pending open and close, lease counts and readiness signals update the answer. The selected monitor rejected out-of-order samples. A question prepared before startup finds a resource created during startup. Health reads stop with the operation. No observation takes a lease. |
| [Independent contributors](../../core/kor/tests/regions/tests/lifecycle.rs) | A sibling watches the accounting inbox from another crate. A tenant can also listen from an ordinary function. Each handler sees its own facts when the inbox changes. Pausing intake changes availability while the lease stays live. |

The [acceptance cases](#watch-acceptance-cases) distinguish an occurrence, a complete commit and a request to refresh. Callers can inspect `initial()` and `current()` on an owned observation. A module installs handlers for subsequent changes. New admissions stop on release or revocation. An interrupted listener reports the cause through `error()` or `finished().await`. The host exposes `listener_errors()` for installed listeners.

**Regression checks.** At the F8 checkpoint the seven public watch suites and the F7 guard suite passed 60 consecutive runs each. Eight faults injected in disposable copies broke the expected tests for delivery during assembly, draining a quiet queue, supervision, waking a suspended owner, prompt release, cleanup order, installation facts and nested ownership. Earlier checks caught five other changes to reaction handling. They rejected firing `when` on a modification, dropping `otherwise`, accepting another app's question, allowing a nested call's reaction to escape, and retaining reactions until a completed future was dropped. The earlier acquisition checks also caught lost refreshes, signals from a released source, health reads outliving their owner and a panicking listener stopping healthy peers. Removing the test programs left the library buildable with and without `watch`.

**Limits.** The producer supplies complete rows and owns the truth of the snapshot. Ordered commits must be consecutive. A gap, incomplete read or overflow of a keyed listener's queue ends that observation. Reattach for a fresh baseline. A full occurrence queue refuses the publication before acceptance. A refresh may coalesce signals. Handlers run synchronously, and concurrent registrations can wait for the first read. The source and listener scopes remain separate. The application decides which readers can share authority and when to revoke it. F9 adds opt-in retry for shared opens, aggregate availability and timed conditions.

## F9 · Recover and shut down

An owner can choose which alternatives are interchangeable and when to retry an open. The delivery example asked to page after ten seconds of continuous loss of every eligible relay.

### F9 verification

A delivery service can [watch the consumers of a relay](../../core/kor/README.md#report-an-outage-only-when-every-route-fails). Removing the service leaves four reusable choices.

| Author intent | Public expression | Evidence |
| --- | --- | --- |
| Find the inputs that lost every route | `app.of::<Relay>().all_unavailable()` | [Two real listeners](../../core/kor/tests/availability.rs) serve a collection and a pinned optional input. Losing the pinned route affects only one. Replacing a route in one observation leaves the collective answer unchanged. `any_available()` requires positive evidence. |
| Page after ten seconds of continuous loss | `blocked.for_at_least(grace).when(page)` | [Timed answers](../../core/kor/tests/timed.rs) measure from first observation, preserve the latest projection and reset absent keys. Advancing the clock leaves the underlying answer untouched. Revocation and gaps end the episode. |
| Retry only a failure the contributor understands | `Shared::new(open).retry_when(next_attempt)` | [Acquisition tests](../../core/kor/tests/recovery.rs) occupy a real port. One waiter times out while another recovers. An incompatible address returns its original error. Last release and shutdown both stop recovery, including inside the final signal poll. |
| Bound the wait for shutdown | `app.shutdown_until(deadline).await` | [Shutdown tests](../../core/kor/tests/shutdown.rs) hold a lease and pause an admitted callback. The deadline reports outstanding work. Intake stays closed, the callback retains its guard and resumed cleanup releases the port. |

In the [independent workspace](../../core/kor/tests/regions/tests/lifecycle.rs), Accounting exposes [a question about its private feed](../../core/kor/tests/regions/accounting/src/inbox.rs). A host selects a nested installation and supplies its tenant and watch clock. A paused inbox pages the affected desk after ten quiet seconds. The consuming crate never names the socket or error type.

**Regression checks.** Disposable copies caught fourteen changes. Six altered provider selection, unknown evidence or timing. Four bypassed retry waits, attempt numbers, outage visibility or the final stop check. Four broke guard lifetime, draining, deadline wake retention or cleanup counts. The library built with the test programs removed, both with and without `watch`.

**Boundaries.** The [capability graph](../architecture/capability-graph.md#loss-time-and-recovery) distinguishes a change in readiness, a failure to open and a loss of stream continuity. The application decides whether alternatives are interchangeable. A stopped observation needs a fresh baseline. The embedding host supplies time and drives futures. A shutdown deadline can interrupt only work that yields.

## F10 · Explain what happened

An application author wants to know who chose an input, who currently uses it and what might change after removal.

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

How much of the host does a finite calculation need once the launcher, renderer and live service disappear?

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

In disposable copies the role tests caught seven deliberate regressions. They detected a caller's facts leaking into an owner, startup taking the first root's facts, roles attached to the previous attempt after retry, premature pool cleanup, repeated acquisition, lost setting provenance and constructor inputs counted after construction. Separate checks caught a discarded opening balance, argument swaps, root import collisions and lost diagnostic locations.

**Limits.** Constructors are synchronous and return an owned value. A fallible input uses `acquire` and a fallible dispatch. `bind` still requires an infallible route. A caller can retain an `Arc` beyond shutdown. Rust drops the staged values if startup fails. External effects remain the contributor's responsibility.

## F12 · Establish cross-contributor connectors

One contributor may offer several roles. A different question arises when several authors each want to extend a single target.

### F12.0 · Find the first missing capability

The command host depends on [one target](../../core/kor/tests/extensions/commands/src/lib.rs). The [indexer](../../core/kor/tests/extensions/indexer/src/lib.rs) and [archive](../../core/kor/tests/extensions/archive/src/lib.rs) each offer one command. Neither imports the other. All four packages use F11.1 unchanged.

### F12.0 verification

- [Region](../../core/kor/tests/extensions/tests/context.rs) travelled from the host, a nested installation and a request to both authors. The key `east:record:42` and path `east/records/42.json` survived a suspension while a second app used `west`. Cancellation ran cleanup in the request's region. `requiring::<Region>()` rejected a missing fact before polling the body. That requirement belongs to the operation.
- [Host choices](../../core/kor/tests/extensions/tests/choices.rs) worked with ordinary typed inputs. A preview required `Development`. A local worker required `AllowLocal`. Neither supplied `DurableQueue`. Missing support stopped build before the installation callback sent a message. A selected acquisition presented a different problem. `bind` correctly refused the fallible route. Its structured selection was available only after that message had been sent.
- [Command assembly](../../core/kor/tests/extensions/tests/assembly.rs) worked at the root with `values::<Command>()`, even for zero commands. A nested consumer could gather private commands with `Vec<&Command>`. Installing it in an empty sibling failed because that parameter promises at least one item. Two conflicting commands produced both origins at startup, after the installation callback. The target needs its own view of the visible declarations, including the empty set, before installation.

All ten checks passed on Rust 1.89.0 and stable 1.100.1 with reporting both on and off. Both configurations compiled for WebAssembly. The tests caught four changes in a disposable copy. One ignored the development requirement, one replaced the request region, one erased the second origin and one chose a default by registration order.

### F12.1 · Close only demonstrated gaps

The command host raised two issues. The target needed to combine zero or more local declarations and the host needed to review its choices before installation.

### F12.1 verification

A target can [combine declarations](../../core/kor/README.md#combine-declarations-before-startup) before the application starts. The target receives `&[Contribution<'_, T>]`. The [catalog](../../core/kor/src/compose/catalog.rs) resolves this as one collection of zero or more literal values. The [assembly function](../../core/kor/src/compose/assembly.rs) receives those exact placements. It runs outside any caller scope, after checking fixed requirements. The host then has one ordinary value to supply as `&U`.

- [Two command tables](../../core/kor/tests/extensions/tests/declarations.rs) use the same definition inside a suite. The east branch receives two local commands and the west branch receives none. Both work in either declaration order. A runtime factory offering another command stays idle. Two copies of one literal report their distinct placement sites through the contributor's typed error. No installation callback runs on failure.
- [A second target](../../core/kor/tests/assembly.rs) sums declared costs. A setting, a managed instance and a fallible source of the same Rust type contribute nothing. Neither inspection nor a removal preview reruns the function. `if_removed` tests structural viability. A rebuild can still reject the new set under a contributor's own rule.
- A host can [review its choices](../../core/kor/README.md#review-choices-before-installation) using `build_if`. The [review checks](../../core/kor/tests/review.rs) confirm that the acquired route is visible without acquiring it. A refusal preserves the host's error and prevents installation. Acceptance uses the reviewed settings after a single parse. Plain `build` creates no review snapshot.

[Selection and isolation tests](../../core/kor/tests/assembly.rs) caught two errors during review. Checking every declaration set had marked an unused output as uniquely selected. A setting parser in a nested build had also been able to read the calling application's context. The catalog now keeps validation separate from output selection and runs deployment parsers outside the caller's scope.

In a disposable workspace the tests detected eight regressions. Two reproduced those errors. The others read live evidence before review, attached owners before acceptance, parsed settings twice, leaked a caller's scope into assembly, included runtime providers among declarations or skipped the empty case.

Both operations accept ordinary Rust functions. Their bodies are opaque. Contributors must keep assembly free of external effects. A target owns the mutability of its result, including any interior mutability it chooses to expose. KoR fixes the input list at build. Neither placement nor a positive review grants a request permission.

### F12.2 · Exercise one composition across crates

The [combined host](../../core/kor/tests/extensions/tests/combined.rs) ran the indexer and archive in two concurrent apps. A standalone host selected its local worker and a nested suite explicitly chose a development preview. Both consumed the same command definitions. Their region, destination and public decisions stayed separate. The host read the chosen rows through LinqR with reporting off. With reporting enabled, it rendered the same decision in a `BootSection`.

Removing the archive affected the table without blocking the key command. The actual rebuild lost the path command, kept the key command and left the standalone host unchanged. A separate call chose a deferred destination. The missing development input prevented the command from running. The next local choice succeeded without changing the saved host decisions.

This proves selection and command execution. The sample computes the selected destination and record address. It makes no network delivery or durability claim.

### F12.3 · Remove the contributors

The command owner allows an empty table. Removing the last contributor tests that specific choice.

### F12.3 verification

Rust 1.89.0 and stable 1.100.1 each passed all 270 workspace tests with every feature, including doctests. The external command host passed 14 cases on each compiler with reporting on and off. Both regional configurations, both launch configurations, bootstrap and [subtraction](../../scripts/check_subtraction.py) passed. At this checkpoint the portable build retained only LinqR 0.4.1 with defaults disabled. Stable compiled the library for WebAssembly, i686 and x86-64 Linux musl, and x86-64 FreeBSD. The external commands and consumers also compiled for WebAssembly. Those cross-builds establish compilation only.

In a disposable copy of the [command workspace](../../core/kor/tests/extensions/Cargo.toml), deleting Archive left a runnable one-command table. Deleting Indexer as well yielded an empty table. A separate host could neither clear the private map (`E0616`) nor attach another module after build (`E0599`). Six changes to the external contributors and host failed the intended tests. They bypassed the fixed or deferred development requirement, lost the request region, reported the wrong command origin, erased the second placement site or chose by registration order.

No pillar, driver, runtime or command vocabulary entered the portable library. The foundation leaves request-only facts, posture names and advisory wording with their authors. A conventional host can require explicit opt-ins using typed inputs. An arbitrary Rust body remains opaque.

## From a scope fact to an entity operation

[F7](#f7-verification) transports ordinary facts during work. [F12](#f121-verification) lets a target combine declarations. A ticketing application can filter on a business field and transfer one ticket by changing it. A [separate contributor](delivery.md#m03a-scope-evidence) may explicitly isolate records by branch. In that layout the same ID in two partitions denotes two records. Core has no global model key registry.

[Data](../../pillars/kor-data/src/container.rs) uses contributor decisions to resolve a location for the requested operation. The intended naming path covers every logical table, collection and index, including vector storage. See the [remaining discrepancies](delivery.md#review-before-m04). A plain save upserts in the current scope. An insert requests a new key. A temporary choice can inherit a [transaction](delivery.md#m04d-transaction-boundary) without creating one.

## Watch acceptance cases

A source author and a listener can ask different questions. Start by identifying which answer the listener requested and who owns the subscription. Use these comparisons when reviewing a change.

| Question | What to observe |
| --- | --- |
| What creates demand? | Compare an unused refinement, a first listener, another listener and final release. Measure reads, leases and cleanup. |
| What constitutes a change? | Compare two equal occurrences with one net change to a complete answer. Try a membership change and a field visible to only one projection. |
| When does observation begin? | Change a real source during the initial read and while registering a late listener. Compare each baseline with the subsequent delivered changes. |
| What ends it? | Cancel one operation, revoke one grant or lose continuity. Check the affected listener, the surviving one and any evidence of a gap. A missing or partial answer cannot justify a fabricated departure. |
| Which conclusion can be drawn? | Compare an existing outage, loss of the last eligible route, a quiet interval and positive recovery. Ask whether the owner chose to announce each event. |

The [prototype queue](prototype.md#p6b-current-work-and-live-answers) revisits these questions over stored records. Use the [recurring review](delivery.md#recurring-architectural-review) to challenge the need for each mechanism, the cost of substitution and what a newcomer can predict.
