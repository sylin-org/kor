# F0 · App and the root scope

[Foundation epic](foundation.md#f0--establish-the-root-scope) · [Host and module roles](../architecture/capability-graph.md#app-establishes-the-root-scope) · [Nine founding laws](../../VISION.md#nine-founding-laws)

Can a team use Accounting on its own, then put it inside an ERP without changing Accounting or accidentally starting another host?

Each `App` establishes one root scope. The [current library](../../core/kor/README.md) implements F0 and [F1](foundation.md#f1--retain-declarations-and-their-owners). See [what the implementation proved](#what-the-implementation-proved) for the checks and limits.

### The first thing an author should try

Under [law eight](../../VISION.md#make-intent-executable-in-practice), start with “run my function” or “reuse Accounting in this app.” Give the author a function or a reusable definition. Show the root and installation path when the question changes to “which Accounting did this call use?” Building a second host must never switch the first caller's active application. The [foundation review](foundation.md#revisit-the-foundation-from-the-call-site) repeats this question with scopes, asynchronous work and independent contributors.

### What a nested consumer inherits

An independent author adds a fiscal calendar to Accounting. In a second project, the same team puts Accounting inside an ERP. Why would the ERP author have to know that Invoicing also reads that calendar?

[Open decisions, inherited composition](../architecture/open-decisions.md) gives Accounting responsibility for its calendar convention and the public way to supply another one. F0 provides the owner and path for each installation. [Later stages](foundation.md#open-decisions-across-the-foundation) determine which inputs are visible, who chooses among them and when a caller supplies a value.

Use this as an outside review case. The original F0 tests cover ownership and traversal. The calendar variations below still need an independent consumer.

| Reuse | Evidence to require |
| --- | --- |
| F0.0 to F0.3 | Build the ordinary definition and its conventional calendar without an ERP, a calendar extension or a running host. The optional crate adds no obligation when absent. |
| F0.4 to F0.6 | Add an outside calendar to one Accounting installation. A nested invoice and a report both inherit it through Accounting. Adding the report requires no second registration. A sibling keeps its convention. |
| F0.7 to F0.9 | Run the same paths in a second host. Check which owner supplied each result, drop either host, then remove the extension. The surviving host keeps its own calendar. The rebuilt host resumes its convention. |

A path identifies a placement in that host. Keep calendar names, priorities and business dates with their author. Adding a new calendar to a running contributor's own inventory should leave the host's installation tree intact. The [review before M0.4](delivery.md#review-before-m04) asks the same question of named stores.

## F0.0 Portable workspace

At F0.0 the [virtual workspace](../../Cargo.toml) named one [library](../../core/kor/Cargo.toml). Rust 1.89, edition 2024 and resolver 3 match LinqR's baseline. The [crate root](../../core/kor/src/lib.rs) forbids unsafe code. At F0.0 the library exported no operations and had no dependencies. F0.8 added LinqR 0.4.1 for structural inspection.

The first local run used the F0.0 working tree on top of `a8b201f`. The observations in this table describe that initial baseline.

| Check | Observation |
| --- | --- |
| `cargo +1.89.0 build --locked -p kor --no-default-features` and the same build on stable 1.100.1 | Both compiled for native Windows. Stable also built `--target wasm32-unknown-unknown`. |
| `cargo build --frozen -p kor --no-default-features --target <triple>` on stable | The library also cross-compiled for `i686-unknown-linux-musl`, `x86_64-unknown-linux-musl` and `x86_64-unknown-freebsd`. These were compile checks only. |
| Independent consumer | A temporary library with its own `[workspace]` and lockfile depended on `kor` by path with `default-features = false`. Its `pub use kor;` compiled offline on both native compilers and on stable WebAssembly. |
| [Dependency check](../../.github/workflows/rust.yml) | `cargo tree` with `--target all --edges normal,build` showed only `kor`. After adding a Unix-only path dependency to a disposable copy, Windows and WebAssembly still compiled. Running the workflow's tree check locally rejected that copy. |

The first [permanent consumer](../../core/kor/tests/ownership.rs) arrived alongside the first public operation. Each integration test compiles as a separate crate. Use an independent Cargo manifest when the case depends on downstream feature selection.

## Dependency graph

Each arrow points from a prerequisite to the step it enables. An empty host and a reusable definition can be developed independently. They meet at installation.

```mermaid
flowchart TD
    S["F0.0 Portable Rust baseline"] --> A["F0.1 Empty App and root"]
    S --> V["F0.2 Ordinary owned value"]
    V --> M["F0.3 Reusable module definition"]
    M --> C["F0.4 Compose without a host"]
    M --> I["F0.5 Install under a root"]
    A --> I
    C --> N["F0.6 Inherit through nesting"]
    I --> N
    N --> T["F0.7 Isolate two hosts"]
    N --> Q["F0.8 Inspect structure with LinqR"]
    T --> R["F0.9 Remove unnecessary machinery"]
    Q --> R
```

The shortest path to a useful call joins F0.1 and F0.3 at F0.5. Prove that path before generalizing how nested modules participate. F0.4 can proceed alongside installation. F0.7 and F0.8 exercise the same result independently.

## Work packages

| Step | Needs | Work and exit proof |
| --- | --- | --- |
| F0.0 | None | [Verified locally](#f00-portable-workspace). Build the portable library and consume it from a separate project on native Rust and `wasm32-unknown-unknown` without a runtime or drivers. |
| F0.1 | F0.0 | Construct, move and drop two empty hosts in one process in either order. Each `App::new()` establishes its own root without asking for a name or starting work. F0.5 makes that ownership observable through a value. |
| F0.2 | F0.0 | Start with a value such as `struct Caption(String)` and a function that borrows it. Move it into an ordinary Rust owner. Keep this direct version for comparison. Require no `Clone`, serialization, query derive or framework lifecycle method on the value. |
| F0.3 | F0.2 | Supply the value from a reusable definition. Try an ordinary function or factory first. Produce two fresh contributions using the same definition. Neither can capture an implicit current application. Record any need for a framework type or trait. |
| F0.4 | F0.3 | Compose two children and place that composition inside another. Do this before creating any app. Preserve parentage and ownership through moves. Constructing the tree must not create any scope. |
| F0.5 | F0.1, F0.3 | Install one contribution. Borrow its value in a synchronous call, end the borrow and move the app. Repeat the call. The same host still owns the value. An unrelated app cannot resolve it by type or name. |
| F0.6 | F0.4, F0.5 | Install the nested composition through the same public operation. Verify the path through the enclosing modules. All descendants inherit the root scope by default. |
| F0.7 | F0.6 | Run the two-host cases below in both construction and destruction orders. Show that identical definitions and paths in separate apps have independent owners. |
| F0.8 | F0.6 | Expose a read-only description of the installed structure. Query it with LinqR and compare it with direct traversal. Inspection must leave the caller's current scope unchanged and create no live observation. |
| F0.9 | F0.7, F0.8 | Remove the example modules. Re-run the retained cases with unrelated Rust values through the same public surface. Account for each remaining abstraction by the specific failure that returns without it. Compare the result with F0.2. |

## Two hosts, one definition

Use the [Accounting example](../architecture/capability-graph.md#app-establishes-the-root-scope). Give the two installations different caption values through ordinary Rust construction. The labels below help a reader follow the paths. KoR can distinguish owners through ordinary Rust ownership without requiring global IDs or inferring names from local variables.

| Installation path | Depth | Effective scope | Example value |
| --- | ---: | --- | --- |
| `standalone / Accounting / Invoicing` | 2 | `standalone` root | `Invoice` |
| `suite / ERP / Accounting / Invoicing` | 3 | `suite` root | `Sales invoice` |

Exercise these cases through public operations. A synchronous borrow is enough to test the relationship. Leave the mechanism for carrying context across `await` to F7.

1. **Construction during a call.** While working in the first app, create and inspect the second. Read the first caption again. Any change exposes an implicit switch to the most recently constructed host.
2. **Deliberate entry.** From the first call, invoke the second installation. It sees its own caption. Return an error from the inner operation. The outer call still sees the first caption. Repeat with a successful return.
3. **Regrouping.** Install Accounting directly and under a wrapper in separate runs. In each run compare the effective scope of Invoicing to its own host's root. The path grows by one level while the scope remains the root. Counting roots alone would miss an unnecessary child scope.
4. **Release.** Drop one host and use the other. Check that each owned value drops once with its owner. Rebuild the first app using the same names. Nothing from the prior installation should reappear.

## First structural question

Which installations are nested below another module in this app? Import `kor::LinqSource` to query a detached snapshot.

```rust
let nested = suite.structure().query(|m| m.depth > 1).count()?;
```

For this experiment, count installations and exclude the host. Direct children have depth one. With ERP containing Accounting and Inventory, and Accounting containing Invoicing and Taxation, `suite` has five installations, four nested. The standalone app has three installations, two nested. Each app has one effective scope throughout this example.

`structure()` includes ordinary values. Use `modules()` for the [module inventory](../../core/kor/src/inventory.rs) added in F7.1. Only the description needs LinqR's query contract. A snapshot contains child positions, depth, an optional name and a diagnostic type name. It owns no contribution or live registration. For the actual scope, source location and borrowed value, use `app.installations()`.

## What the implementation proved

The [plain Rust comparison](../../core/kor/tests/ownership.rs) still works without KoR. The same factory creates a non-`Clone` value and the same reader borrows it after installation. The borrow checker rejects dropping an app before the last use of a borrowed value.

| What stays | Why it stays |
| --- | --- |
| [`App` and a borrowed installation](../../core/kor/src/lib.rs) | A single value is enough for a direct call. Repeated siblings need a path and identical paths in two hosts need an owner. A borrow of the owning app supplies the root, even after an earlier move. No global current app or root ID is needed. |
| [`Module` and its ordered children](../../core/kor/src/module.rs) | A flat list of values alone cannot describe parentage. A group can move between definitions before installation. The same traversal supplies typed reads and inspection. Paths are computed on the walk. |
| `Any + Send + Sync` | One collection can hold unrelated concrete types. A caller can move the app to a worker or share it by reference. The cost is a box per child and a `'static` bound. Borrowed local data and thread-local types such as `Rc` cannot be installed directly. |
| `InstallationInfo` and LinqR | [Inspection](../../core/kor/tests/inspection.rs) works on ordinary values with no query derives. A detached snapshot stays usable after the host drops while the installed channel disconnects. |
| Declaration metadata in F1 | [A single type can occur twice](../../core/kor/tests/declarations.rs). The parent records each optional name and call site. A diagnostic type name never decides a match. |

The [composition tests](../../core/kor/tests/composition.rs) checked both construction and release orders, success and failure across hosts, and the 3/2 and 5/4 counts above. The independent path expectations in the [inspection tests](../../core/kor/tests/inspection.rs) use only standard library values. They catch traversal mistakes that comparing two views of the same walk could miss.

On the F0/F1 working tree based on `a8b201f`, the [Rust checks](../../CONTRIBUTING.md#rust-checks) and `cargo +1.89.0 test --frozen -p kor --no-default-features` exercised the public API. In disposable copies, `cargo +1.89.0 test --frozen -p kor --test <suite> <case> -- --exact` rejected seven deliberate changes. A new scope under a group broke owner equality. Selecting the newest host returned `Sales invoice` in the first app. Incorrect depth and shifted child positions broke separate checks. Accepting duplicate names, picking the first match and losing caller locations each broke a declaration test.

An independent project with its own lockfile and just `kor` as a dependency compiled on Windows and WebAssembly and ran its native test. It composed two named groups and queried the snapshot through `kor::LinqSource`. The library also cross-compiled on stable for the three Unix targets listed above. Only Windows ran the tests. The [current dependency check](../../.github/workflows/rust.yml) allows LinqR with no enabled features outside the host-side procedural macro tree. A Unix-only extra dependency failed it.

These findings cover synchronous ownership and inspection. They establish no ambient scope across `await`. Configuration starts in F2. Capability selection and plan validation belong to F3 and F4. F5 introduces operational demand. F7 extends the synchronous scope boundary across asynchronous work. F8 applies the same ownership model to subscriptions.
