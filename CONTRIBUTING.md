# Contributing to KoR

**The deliverable is the meta-framework.** Show what an independent author can do with your change after the example is gone. During [Prelude](VISION.md#prelude) a useful contribution can be a few lines of Rust showing where an author has to repeat a decision or where a public API keeps a contributor from reusing a capability.

At the end of each major milestone, run the [architectural review](docs/plans/delivery.md#recurring-architectural-review). Show what a second author can do, what you removed and which infrastructure decisions the caller still has to understand.

## Propose a change

Start with the call you'd like to write and the result you expect. Show where the [current design](docs/architecture/ownership.md) falls short. For instance, if an image can only be resized after it's been saved, show the caller who already has the bytes. Could the existing operation accept them?

Use the [eighth law](VISION.md#make-intent-executable-in-practice) in both directions. Start from a request and write your first guess. Then read the actual call without its implementation and predict the effects. Include any imports, host setup or recovery code you needed to discover. One good counterexample is enough. See the [review of existing APIs](docs/study/2026-12-31-intent/README.md).

For a new convention, show what happens by default and how the author makes a different choice. For a new mechanism, explain what fails when you remove it. Link a small example, compiler result or test when you have one. Be explicit about what remains untested.

Use the [ninth law](docs/architecture/open-decisions.md) to test a new extension. Show the default, the change one independent author can make and the result another author inherits without extra wiring. Reverse the installation order. Remove the contribution. Tell us which dependencies, calls and stored fields disappeared and how existing records stay safe.

Start with the [foundation epic](docs/plans/foundation.md). For a new source, identify the first consumer and the owner that keeps the work alive. Check [law seven](VISION.md#demand-driven-activation-in-practice) with no listener, two compatible listeners and the last one leaving. Include a change that races the initial read. The [LinqR probe notes](docs/study/linqr-watch.md) explain how an apparently working watch can miss it.

If you're adding an adapter, start with the [family's existing behavior](docs/architecture/capability-families.md). What does this provider do differently? Show the inherited tests on the real provider and one case that exercises its particular behavior. If two adapters repeat a decision, try moving it to the family and run both again.

The [documentation index](docs/README.md) explains where to start. Put application stories in `docs/guides/`, proposed designs in `docs/study/` and planned experiments or milestones in `docs/plans/`. Keep related reviews and evidence together in a dated study folder. Update `docs/architecture/` when a decision is adopted. Preserve earlier findings and link to the decision that supersedes them.

## Check a documentation change

From the repository root, run the local link check with Python 3.10 or later. It uses the standard library and works without sibling repositories.

```sh
python -B scripts/check_docs.py
git diff --check
git diff --cached --check
```

Use relative links inside KoR. For evidence in another repository, link to the reviewed commit and exact path. Add a route from the [documentation index](docs/README.md) or the relevant study index so the next reader can find your work.

## Engineering boundaries

Read the [founding laws](VISION.md#founding-laws) and the decisions relevant to the change. Use the [archived ADRs](docs/architecture/decisions.md) only to recover the history of a specific decision. Identify the owner and the requested behavior before promoting any example or regression test into a requirement.

- **Core.** Keep domain declarations, composition and scope portable. Each app owns a root. Definitions stay independent of a running host. Discovery, inspection and health reporting must respect [demand and lifetime](VISION.md#demand-driven-activation-in-practice). Check explicit embedding and Cargo discovery through the same public composition path.
- **Contributors.** A pillar defines the operation. A family shares conventions and implementation across providers. Adapters translate resolved choices and run native operations. For example, Data resolves table, collection and index names through contributions. Drivers handle identifier limits, escaping and execution. Trace preparation, verification, reads and writes with the same inputs. Include a changed contribution and its removal.
- **Rust.** Set `unsafe_code = "forbid"` and `#![forbid(unsafe_code)]` in every crate. Avoid mutable global macro state and linker registration. Use public traits for cross-crate extension. Keep executors, native libraries and database drivers out of the portable build. Run the [subtraction check](scripts/check_subtraction.py) when changing feature or dependency boundaries.
- **Queries.** Use LinqR’s public question, rule and compiler interfaces. KoR owns database adapters. Keep LinqR database adapters out of implementation and proofs. Koi and S² remain optional consumers. Verify field preservation across storage, queries and permitted output. Report unsupported operations honestly. Never silently fall back to client filtering or weaken a requested transaction.
- **Evidence.** For changes to the graph, update the [capability graph](docs/architecture/capability-graph.md) and the relevant [development plan](docs/plans/delivery.md). Name the caller, effect and smallest counterexample. Use real components for provider claims. Check both inherited behavior and native overrides. Keep private details out of diagnostics and follow [security reporting](SECURITY.md).

When dividing a review, the coordinator owns the dependency graph, scope and integration. Give implementors bounded changes with observable outcomes. An independent reviewer can challenge whether a behavior belongs in KoR at all. Show a fresh reader the public call before explaining its purpose. Their first prediction measures comprehension. Evaluate their proposed solution separately. One person can do these checks in sequence.

## Build artifacts and scratch files

The [workspace](Cargo.toml) contains the unpublished [`kor` library](core/kor/Cargo.toml) and its optional [discovery macro](core/kor-macros/Cargo.toml). Keep `Cargo.lock` under version control. The [workspace plan](docs/plans/delivery.md#2-cargo-workspace-topology) explains when to introduce another crate.

Put one-off compiler probes, logs, benchmarks, and temporary SQLite files in a fresh subdirectory of `target/` or `.tmp/`, and clean up that run's directory on both success and failure. Run Python helper scripts with `python -B` so bytecode caches never pollute the tree.

Point `CARGO_TARGET_DIR` at one fresh absolute directory per verification batch and share it across the root and nested workspaces. For bulk checks, use `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_DEV_DEBUG=0` and `CARGO_PROFILE_TEST_DEBUG=0` unless a check depends on those settings. Keep settings local to those commands. After all processes finish, clean only that batch. Use a separate disposable copy for checks that change source or need isolation.

## Rust checks

Use Rust 1.89 or later. For the portable build, install the WebAssembly target with `rustup target add wasm32-unknown-unknown`. Run these commands at the repository root. The [Rust workflow](.github/workflows/rust.yml) tests the minimum compiler on native Rust and builds for WebAssembly on stable. The portable tree outside host-side procedural macros contains only `kor` and `linqr` with default features off.

```sh
cargo tree --locked -p kor --no-default-features --target all --edges normal,build
cargo build --locked -p kor --no-default-features
cargo build --locked -p kor --no-default-features --target wasm32-unknown-unknown
cargo build --locked -p kor --features watch --target wasm32-unknown-unknown
cargo +1.89.0 test --locked -p kor --features report
cargo +1.89.0 test --locked -p kor --features watch
cargo fmt --all -- --check
cargo test --locked --workspace --no-default-features
cargo test --locked --workspace --all-features
RUSTFLAGS=-Dwarnings cargo build --locked --workspace --all-targets
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
RUSTDOCFLAGS=-Dwarnings cargo doc --locked --workspace --all-features --no-deps
cargo audit
```

Run the following checks for both the [regional host](core/kor/tests/regions/Cargo.toml) and the [command host](core/kor/tests/extensions/Cargo.toml). Each has a separate workspace and lockfile. Set `manifest=core/kor/tests/extensions/Cargo.toml` for the second run. Its optional feature turns on reporting.

```sh
manifest=core/kor/tests/regions/Cargo.toml
cargo fmt --manifest-path "$manifest" --all -- --check
cargo +1.89.0 test --locked --manifest-path "$manifest" --workspace
cargo +1.89.0 test --locked --manifest-path "$manifest" --workspace --all-features
cargo test --locked --manifest-path "$manifest" --workspace
cargo test --locked --manifest-path "$manifest" --workspace --all-features
cargo clippy --locked --manifest-path "$manifest" --workspace --all-targets --all-features -- -D warnings
cargo build --locked --manifest-path "$manifest" --workspace --target wasm32-unknown-unknown
cargo build --locked --manifest-path "$manifest" --workspace --all-features --target wasm32-unknown-unknown
```

For [application startup](docs/plans/foundation.md#f71-verification), run the [manifest changes](scripts/check_bootstrap.py) after the all-features build has populated Cargo's cache. The script creates its own disposable workspace under `target/` and runs Cargo offline. The [launcher workspace](core/kor/tests/launch/Cargo.toml) exercises real binaries, including a service waiting on stdin. Test it with and without the independently authored console contributor.

```sh
cargo +1.89.0 test --locked --workspace --all-features
cargo build --locked -p kor --features discovery --target wasm32-unknown-unknown
rustup run 1.89.0 python -B scripts/check_bootstrap.py
python -B scripts/check_bootstrap.py
python -B scripts/check_conventions.py
manifest=core/kor/tests/launch/Cargo.toml
cargo fmt --manifest-path "$manifest" --all -- --check
cargo +1.89.0 test --locked --manifest-path "$manifest" --workspace
cargo +1.89.0 test --locked --manifest-path "$manifest" --workspace --all-features
cargo test --locked --manifest-path "$manifest" --workspace
cargo test --locked --manifest-path "$manifest" --workspace --all-features
cargo clippy --locked --manifest-path "$manifest" --workspace --all-targets --all-features -- -D warnings
```

Check [recursive composition](docs/plans/realignment.md#r3-review) with and without development identity. The second command also exercises the independent contributor and unchanged application.

```sh
cargo test --locked --manifest-path poc/0/Cargo.toml -p p3-registry --no-default-features
cargo test --locked --manifest-path poc/0/Cargo.toml -p p3-registry -p p3-rehearsal -p p1-checklist -p p1-allocation --all-features
```

For a [save](pillars/kor-data/README.md#resolve-a-save-when-it-runs), compare the [studio checks](poc/0/studio/README.md#run-from-the-repository-root) with and without the contributor. The [prototype script](scripts/check_prototype.py) exercises ordinary saves, permissions, transactions and provider boundaries in a reduced workspace. Pass `--mutate` to challenge the named observations with deliberate faults. Set `KOR_CHECK_ROOT` to place disposable check workspaces under a chosen batch directory and `CARGO_TARGET_DIR` for shared build artifacts.

For [F11](docs/plans/foundation.md#f11-verification), [run the same program](scripts/subtraction/retained.rs) against a disposable copy of the library with the examples omitted. [The check](scripts/check_subtraction.py) tests the renderer as an independent Cargo package and removes optional sources only inside that copy. It verifies the target dependency tree at each step. Run after the all-features build.

```sh
rustfmt --edition 2024 --check scripts/subtraction/retained.rs
rustup run 1.89.0 python -B scripts/check_subtraction.py
python -B scripts/check_subtraction.py
```

Run `cargo test --locked -p kor --features entity` for [identity replay](core/kor/tests/identity.rs). Run `cargo test --locked -p kor-media` from the root, then add `--no-default-features` to check the pixel operations without PNG.

### Test P1 without a database

The [model](poc/0/domain/README.md), [rule author](poc/0/completion/README.md), [record host](poc/0/records/README.md) and [query compiler](poc/0/questions/README.md) share a [workspace](poc/0/Cargo.toml) with the relational tests. Select each package separately to keep the native drivers out of these builds. Run the following from the repository root in a POSIX shell.

```sh
manifest=poc/0/Cargo.toml
cargo fmt --manifest-path "$manifest" --all -- --check
for package in p1-domain p1-completion p1-records p1-questions; do
  cargo +1.89.0 test --locked --manifest-path "$manifest" -p "$package"
  cargo test --locked --manifest-path "$manifest" -p "$package"
  cargo clippy --locked --manifest-path "$manifest" -p "$package" --all-targets -- -D warnings
done
cargo test --locked --manifest-path "$manifest" -p p1-records --no-default-features
cargo build --locked --manifest-path "$manifest" -p p1-domain --target wasm32-unknown-unknown
cargo build --locked --manifest-path "$manifest" -p p1-completion --target wasm32-unknown-unknown
cargo clippy --locked --manifest-path "$manifest" -p p1-staffing --all-targets -- -D warnings
cargo build --locked --manifest-path "$manifest" -p p1-staffing --target wasm32-unknown-unknown
```

### Test the relational adapters

The [relational workspace member](poc/0/relational/Cargo.toml) uses a temporary SQLite file by default. Run it independently on a machine without Docker.

```sh
cargo +1.89.0 test --locked --manifest-path poc/0/Cargo.toml -p p1-relational
cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-relational
```

For PostgreSQL, start local Docker and pull the image once. The [test helper](scripts/check_postgres.py) requires a local copy. It starts a fresh server on a random loopback port for each command, passes `KOR_TEST_POSTGRES` to that command and removes the container when it exits. Use this disposable server because the tests create tables and change write rules.

```sh
docker pull postgres:17-alpine
python -B scripts/check_postgres.py cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-relational --no-default-features --features postgres
python -B scripts/check_postgres.py cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-relational --all-features
cargo clippy --locked --manifest-path poc/0/Cargo.toml -p p1-relational --all-targets --all-features -- -D warnings
```

The first helper command builds PostgreSQL alone. The second builds both adapters. CI repeats each test command with `cargo +1.89.0 test` and checks which drivers Cargo selected. The same [session](poc/0/relational/tests/session.rs), [record](poc/0/relational/tests/records.rs) and [process](poc/0/relational/tests/process.rs) tests run on both engines. Two independent editors load the original Todo before either saves. A fresh process verifies which edit persisted.

### Test the document family

Use the [MongoDB fixture](poc/0/document/README.md#run-the-checks). The driver needs a replica set for managed writes. The helper supplies one on a disposable local server. The application cases in [p1-records](poc/0/records/src/lib.rs) run unchanged here and on both relational engines. Keep `p1-document` free of SQL dependencies. Check the provider's native operations separately.

### Test immutable objects

Run the [copy checks](poc/0/storage/README.md) and `cargo test --locked -p kor-storage-file` with and without `--no-default-features`. A real directory is enough. Keep both the caller and provider independent of Data.

### Test a record with binary content

Run the [placement checks](poc/0/placement/README.md#run-the-checks) with the inline host, with Storage and with both engines. Keep the default dependency tree free of Storage. Reuse the same document declaration and run each phase in a fresh process.

The same Storage builds include the [process interruption tests](poc/0/placement/README.md#interrupt-the-save-or-move). Run the file adapter's tests with both feature sets as well. Keep the temporary database, directory and all child processes private to the test.

### Test owned pictures and catalog entries

Run the [asset tests](poc/0/assets/README.md) and `cargo test --locked -p kor-media --features library`. Check the tree of `kor-media` separately. The library feature needs Data. Placement and a concrete database belong to the host.

Use `python -B scripts/measure_recipe.py --storage` to repeat the [image measurements](poc/0/assets/recipe.md). Run the [standalone attachment](poc/0/attachments/README.md) before adding the [preview worker](poc/0/previews/README.md) and [live answer](poc/0/live/README.md). Both consumers use the attachment rule. Removing one must leave the other operable.

Run the [gallery](poc/0/colors/README.md#run-the-two-configurations) once on stock PostgreSQL and once with `--vector`. Only the second run should need pgvector. Compare its results with direct distances over the same permitted pictures. The [caption exercise](poc/0/captions/README.md#run-locally) also needs two local models. Record model failures and missed searches separately.

### Other checks

The [P0 comparisons](poc/0/direct/README.md#run-the-comparison) have their own workspace and lockfile. Run those checks separately when changing a baseline or its observable requirements.

`cargo audit` requires `cargo-audit`. Test [setting resolution](core/kor/tests/settings.rs) without a reader and the [real file cases](core/kor/tests/settings_file.rs) with `toml` enabled. Keep examples, compiler diagnostics and conformance tests in the same change as the behavior they describe. The [project principles](AGENTS.md) apply to every crate. As domain, pillar and adapter capabilities arrive, exercise the cases that apply.

- Pure domain builds (`kor` with `--no-default-features`) must check cleanly for `wasm32-unknown-unknown` without pulling in async runtimes, web servers, or database drivers.
- For each new operator, scope rule or adapter, deliberately break one requested behavior in a disposable copy. Show that the relevant consumer detects the failure. Remove the optional contributor and check the ordinary case too.
- Test complete reads and projections against a real store. Exercise ordinary saves in two scopes and verify the persisted values independently. Test any explicitly requested conflict policy separately. An app without one should need no concurrency field or special entity type.
- Test [developer sovereignty](VISION.md#developer-sovereignty-in-practice) on an ordinary `#[protected]` string. [ADR-003 is deprecated](docs/architecture/developer-sovereignty.md#adr-003-is-deprecated). When evaluating the proposed REST binding, verify the default mask without field read access. Have application code supply a replacement and then the original value. Each must reach the intended audience unchanged. Other fields and audiences retain their defaults. Caller input alone cannot grant access.
- Verify that required and optional fields survive unrelated edits. For derived work, identify the inputs and publication conditions its owner actually declared. Vary each independently and check that unchanged public answers stay silent.
- For a watch with revocable access, revoke it before refresh and again in a separate case between read and delivery. Total revocation must stop the stream without synthetic exits.
- For a declared relationship, race child creation or restore against parent deletion. Check the final state under the chosen lifecycle across the paths that claim to support it. If the deployment requires compatibility with older writers, test those writers separately.
- Check compiler diagnostics for the macro under review. Pair a minimal accepted example with an invalid input and verify that the error points to the author’s declaration. Label planned syntax separately from the [implemented attributes](core/kor-macros/src/lib.rs).

## Security and licensing

All contributions are dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE). Report suspected vulnerabilities [privately](SECURITY.md).
