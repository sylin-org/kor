# PoC 0 · Direct Rust comparison

These two programs give [P0](../../../docs/plans/prototype.md#p0--establish-the-cost-of-doing-it-directly) a baseline. Each has one source file and one native integration test file. Neither depends on KoR or LinqR. Keep this workspace separate so the example cannot supply a missing framework capability.

Run these commands in `poc/0/direct`. The examples use the current directory for the database and output files. Choose unused names and supply your own `input.png` for the thumbnail.

```sh
cargo run --locked -p p0-document -- library.sqlite create draft "First draft" README.md
cargo run --locked -p p0-document -- library.sqlite read draft copy.md
cargo run --locked -p p0-document -- library.sqlite rename draft 1 "Revised draft"
cargo run --locked -p p0-thumbnail -- input.png preview.png 320
```

## A titled document

The [caller](document/src/main.rs) supplies a database path, a business key, a title and the bytes to keep. This stand-alone program chooses a conditional rename. The first number printed by `read` identifies the state the caller wants to rename. The command refuses a change if another writer has already renamed the document.

The [test](document/tests/document.rs) launches a fresh process for each step. Two readers obtain the same number. Two writers use it, one succeeds and one reports a conflict. A fresh read checks the winning title and original bytes. This is a choice made by this SQLite program. KoR’s [ordinary save](../../../pillars/kor-data/README.md#read-and-edit-a-record) replaces the value in the selected partition.

## A smaller copy

The [image caller](thumbnail/src/main.rs) decodes a PNG and passes the pixels and a positive maximum side length to a function. A second function encodes the result to a new file. The caller prints the new dimensions. The [test](thumbnail/tests/thumbnail.rs) checks portrait and landscape inputs, color and alpha in distinct regions, every pixel of a small image, invalid bounds, damaged input and refusal to overwrite either file.

Both programs read the source into memory. A new output file can be incomplete after a write error. These examples do not implement crash recovery, large input limits, schema evolution or authorization.

## Run the comparison

```sh
cargo +1.89.0 test --locked --workspace -- --nocapture
cargo test --locked --workspace
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo tree --locked -p p0-document --edges normal,build
cargo tree --locked -p p0-thumbnail --edges normal,build
cargo audit --file Cargo.lock
```

The tests use `tempfile` under this workspace's `target/` directory. See [the comparison notes](../../../docs/study/p0-direct-rust.md) for what to count when repeating these changes with KoR.
