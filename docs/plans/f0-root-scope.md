# F0 · App and the root scope

[Current architecture review](../study/2027-01-01-architecture-review/README.md) · [Foundation epic](foundation.md#f0--establish-the-root-scope) · [Host and module roles](../architecture/capability-graph.md#app-establishes-the-root-scope) · [Ten founding laws](../../VISION.md#ten-founding-laws)

Can a team use Accounting on its own, then put it inside an ERP without changing Accounting or accidentally starting another host?

The [host builder](../../core/kor/src/lib.rs) establishes one root. The F0 examples used `App::new()`, which now returns an `AppBuilder`. New compositions start with `App::builder()` and use `build()` to obtain the validated `App`. See the [F7.1 record](foundation.md#f71-verification) for discovery and inventory. These are historical experiments. The current work is [paused](delivery.md#working-goal).

### The first thing an author should try

Can an author call an ordinary function, reuse the same Accounting definition in another host and explain which installation each call used? Try the function directly before adding a host. The [foundation review](foundation.md#revisit-the-foundation-from-the-call-site) repeats this question for asynchronous work and independent contributors.

### What a nested consumer inherits

Imagine Accounting offers a conventional fiscal calendar. An independent contributor supplies a replacement to one installation inside an ERP. An invoice and a report both need the same result. A sibling should still get its own convention. Ask a newcomer to predict both choices, then remove the contribution and compare the outcome. This is a [composition question](../architecture/open-decisions.md) for an outside consumer. The original F0 experiments established ownership and traversal only.

A path identifies a placement inside one host. The calendar author owns business dates and the meaning of a default. [Later stages](foundation.md#open-decisions-across-the-foundation) explore which inputs are visible, who chooses among them and when a caller supplies a value.

## F0.0 Portable workspace

At F0.0 the [virtual workspace](../../Cargo.toml) named one [library](../../core/kor/Cargo.toml). Rust 1.89, edition 2024 and resolver 3 match LinqR's baseline. The [crate root](../../core/kor/src/lib.rs) forbids unsafe code. At F0.0 the library exported no operations and had no dependencies. F0.8 added LinqR 0.4.1 for structural inspection. The [later migration](delivery.md#m03d-evidence) moved to 0.4.2.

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

## Work packages

F0.1 and F0.3 met at installation in F0.5. One experiment built a nested definition before creating a host. Another borrowed an installed value, moved the host once that borrow ended and borrowed the value again. F0.6 joined the two. F0.7 checked ownership across two hosts. F0.8 introduced a detached query and F0.9 replaced the domain types with standard library values.

## Two hosts, one definition

The [composition cases](../../core/kor/tests/composition.rs) gave the two installations different captions through ordinary Rust construction. These names describe the example. The actual paths use child positions.

| Installation path | Depth | Effective scope | Example value |
| --- | ---: | --- | --- |
| `standalone / Accounting / Invoicing` | 2 | `standalone` root | `Invoice` |
| `suite / ERP / Accounting / Invoicing` | 3 | `suite` root | `Sales invoice` |

An inner call could fail or succeed without changing the outer caption. Moving Accounting under a wrapper increased the path depth by one and kept the same root. Releasing either host dropped each of its values once. A new host could reuse the path without recovering the previous value.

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
