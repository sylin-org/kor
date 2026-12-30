# Contributing to KoR

KoR is in [Prelude](VISION.md#prelude). A useful contribution today can be a few lines of Rust showing where an application author has to repeat a decision, or an example of something an outside crate can't do through the public API.

## Propose a change

Start with the call you'd like to write and the result you expect. Show where the [current design](docs/architecture/decisions.md) falls short. For instance, if an image can only be resized after it's been saved, show the caller who already has the bytes. Could the existing operation accept them?

For a new convention, show what happens by default and how the author makes a different choice. For a new mechanism, explain what fails when you remove it. Link a small example, compiler result or test when you have one. Be explicit about what remains untested.

The [documentation index](docs/README.md) explains where to start. Put application stories in `docs/guides/`, proposed designs in `docs/study/` and planned experiments or milestones in `docs/plans/`. Keep related reviews and evidence together in a dated study folder. Update `docs/architecture/` when a decision is adopted. Preserve earlier findings and link to the decision that supersedes them.

## Check a documentation change

From the repository root, run the local link check with Python 3.10 or later. It uses the standard library and works without sibling repositories.

```sh
python -B scripts/check_docs.py
git diff --check
git diff --cached --check
```

Use relative links inside KoR. For evidence in another repository, link to the reviewed commit and exact path. Add a route from the [documentation index](docs/README.md) or the relevant study index so the next reader can find your work.

## Build artifacts and scratch files

There is no Rust workspace yet. Once `Cargo.toml` lands in [Milestone 0](docs/plans/delivery.md#m0-acceptance-cases), run Cargo from the root and share the root `target/` directory across crates and examples.

Put one-off compiler probes, logs, benchmarks, and temporary SQLite files in a fresh subdirectory of `target/` or `.tmp/`, and clean up that run's directory on both success and failure. Run Python helper scripts with `python -B` so bytecode caches never pollute the tree.

## Checks for future Rust changes

Keep examples, compiler diagnostics and conformance tests in the same change as the behavior they describe. The [engineering rules](AGENTS.md) apply to every crate. The planned workspace checks use the following commands from the repository root.

```sh
cargo tree -p kor -e normal --no-default-features
cargo check --locked --workspace --no-default-features
cargo test --locked --workspace
cargo test --locked --doc --workspace
RUSTFLAGS=-Dwarnings cargo build --locked --workspace --all-targets
cargo clippy --locked --workspace --all-targets -- -D warnings
RUSTDOCFLAGS=-Dwarnings cargo doc --locked --workspace --no-deps
cargo audit
```

For domain, pillar and adapter changes, exercise the cases that apply.

- Pure domain builds (`kor` with `--no-default-features`) must check cleanly for `wasm32-unknown-unknown` without pulling in async runtimes, web servers, or database drivers.
- Every pillar and storage adapter must pass `kor-conformance` mutant certification. Include cases that detect dropped scope dimensions, skipped parent serialization, escaped provisional stamps and reused revisions after hard deletion and recreation.
- For managed reads, test a complete entity and a projection against a real store. Verify that the entity and stamp share a snapshot and the projection carries no stamp. Add a compile-fail case for managed `.distinct()` returning untracked entities.
- Test [developer sovereignty](VISION.md#developer-sovereignty-in-practice) on an ordinary `#[protected]` string. [ADR-003 is deprecated](docs/architecture/developer-sovereignty.md#adr-003-is-deprecated). Verify the default REST mask without field read access. Have application code supply a replacement and then the original value. Each must reach the intended audience unchanged. Other fields and audiences retain their defaults. Caller input alone cannot grant access.
- Verify that required and optional fields survive unrelated edits. A change outside a public view must invalidate stale work while leaving the unchanged view silent.
- Revoke a watch before refresh and again in a separate case between read and delivery. Total revocation must stop the stream without synthetic exits.
- For enforced relationships, race child creation or restore against parent deletion. Check the final state under the declared scope and lifecycle across all write paths. Change a required store contract while an older writer remains connected and verify that it cannot commit an incompatible write.
- Compiler diagnostics on macro inputs (`#[entity]`, `#[value]`, `#[view]`, `#[prompt]`, `#[event]`, `#[command]`, `#[must]`) are part of the public API and are verified through UI tests.

## Security and licensing

All contributions are dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE). Report suspected vulnerabilities [privately](SECURITY.md).
