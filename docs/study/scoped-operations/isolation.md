# Who can reopen the same SQLite file?

The [restart test](../../../poc/0/databases/tests/isolation.rs) found that **a dedicated database kept its owner when the workspace contributor disappeared**. The ordinary host kept its own data and print setting. Both hosts resolved the same store name, table names and keys.

## What survives a restart

The solution owner assigns an empty file with `dedicate("workspace", "north")`. The [relational family](../../../families/kor-data-relational/src/ownership.rs) records that assignment inside the file and checks it on each new session. The host declares the expected assignment with `dedicated_to`. The optional workspace module reads a grant from scope and contributes a required source and a discriminator for each of two models. The [Data binding](../../../pillars/kor-data/src/databases.rs) checks that the grant agrees with the declaration before relying on database-level separation.

The application stores a note and a print override. Its settings reader loads the authorized override into a [Deployment](../../../core/kor/src/settings.rs) and resolves `Setting::new("print.dpi", 72)`. Only an absent override permits the convention. An error opening the database reaches the caller.

## Observations

Each row ran in a fresh process. Both files used `notes` with key 7 and `overrides` with key `print.dpi`.

| Composition | Result |
| --- | --- |
| Ordinary file and assigned file, each populated from empty | The initial setting used the convention. The ordinary host saved 96 DPI and the north workspace saved 300 DPI alongside distinct notes. |
| Remove only the unrelated integer encoder | North recovered its note and 300 DPI. |
| Omit the workspace module and assignment declaration | The ordinary host recovered its note and 96 DPI. Pointing its default at the assigned file, even with creation rights, refused the note read, override read and replacement save. The same operations failed for a south declaration and grant against the north file, and for a north declaration and grant against an unassigned file. |
| Restore the north composition without creation rights | North recovered its note and 300 DPI. Later calls without a grant failed even after binding reuse. A south grant failed against the north declaration. |

The parent compared both SQLite files byte for byte with the populated copies after every subsequent process. Both stayed unchanged. A process-local name map could not establish ownership in these fresh hosts. Treating every installed contribution as part of the owner would also make removing an unrelated encoder disruptive.

## Limits and reproduction

This tests [mandate 5](../../plans/operations.md#5-prove-isolation-and-explicit-removal) for dedicated SQLite files. It trusts the solution to issue grants and protect native file access. It does not establish ownership for prefixes within a shared database, for independently stored configuration files or for other providers. The solution chose to keep the override in the assigned database. A separate settings store would need its own durable ownership check.

Passed on Windows with Rust 1.100.1 and bundled SQLite 3.55.0 in the scoped operations working tree based on `35db27b`.

```sh
cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-databases --test isolation
cargo clippy --locked --manifest-path poc/0/Cargo.toml -p p1-databases --test isolation -- -D warnings
```
