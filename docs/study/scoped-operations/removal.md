# When can a completed Todo leave home?

The [independent SQLite job](../../../poc/0/databases/tests/removal.rs) answers [mandate 5](../../plans/operations.md#5-prove-isolation-and-explicit-removal) for a pair of owner-approved files. **Only a confirmed insert into cold storage permits an attempt to remove that exact observation from the live source.** Each write commits separately. The [existing atomic move](../../../poc/0/databases/tests/transaction.rs) remains available when a single provider can commit both edits together.

## What the operator chose

```rust
let mut effects = Vec::new();
let result = job.move_completed_incrementally(async |step| effects.push(step)).await;
```

The job runs a filtered, ordered LinqR cursor in `HOME`. For each record, it awaits `row.insert().with(COLD)`, reports `InsertCold(id, generation)`, then awaits `row.delete()` back in the source scope. A successful delete reports `RemoveLiveSource(id, generation)`. The caller chooses whether to keep those confirmations. This example collects them for assertions. On the first failure the job returns the attempted step and cause.

The application owns three prerequisites.

* The file paths stay fixed for the job's lifetime. The host checks file identity before opening either database and enables WAL on the source so the reader can retain a snapshot during writes. A hard link under another name failed before the empty file changed.
* The destination keeps confirmed copies. A separate writer that can overwrite or delete them between commits would invalidate this promise. The job has no distributed lock.
* Writers give every new state of a key a fresh generation, including after deletion and recreation. The [relational comparison](../../../families/kor-data-relational/src/write.rs) includes that ordinary field in the deletion or retention predicate. Without this convention, recreating the identical values could fool a full-row comparison. The example supplies generations directly. KoR does not assign them or enforce their uniqueness.

## What survived interruption

| Experiment | Observation |
| --- | --- |
| Finish the scan while another completed row arrives | Native queries found keys 1 and 3 in cold storage. The unfinished 2 and newly inserted 4 remained at home. |
| Occupy key 3 before starting | The job confirmed both steps for key 1, stopped at the conflict on 3 and left all remaining source rows intact. |
| Edit or recreate key 1 after the insert | Removal returned `UnsavedChanges`. Home kept generation 11 and cold kept 10. |
| Install [retention](../../../poc/0/archive/src/lib.rs) | The source disappeared from live reads and an authorized archive lookup recovered it. |
| Refuse deletion with a SQLite trigger or cancel during the insert confirmation callback | Both copies remained. Cancellation here precedes submission of the removal. |
| Suppress the reply after a native `COMMIT` | Losing the insert reply reported `UnknownCommit` and zero confirmations. Both copies remained. Losing the removal reply confirmed only the insert, though the source was gone. |
| Exit the child process after confirming the insert | A fresh host retried the job. Even an identical occupied record produced a conflict and zero new confirmations. Both copies remained. |

## Reconciliation

For an ambiguous write or a retry conflict, inspect the reported key and generation in both authorized stores, including retained membership if applicable. Preserve a newer source. An absent destination requires a new confirmed insert before any removal. If both copies match, verify the destination belongs to the intended job before separately authorizing conditional removal. A duplicate alone cannot establish who inserted it. After a crash without receipts, the owner must inventory both sides to reconstruct progress. This proof has no durable job ledger or automatic resumption.

Neither a trailing `.delete()` nor `.then_delete()` would convey the source comparison, the treatment of duplicate keys or the recovery decision. Keeping those choices in this job added no transfer fields to ordinary records and no new Core or Data verb. This experiment covers only these SQLite mappings and scalar fields.

## Checks

Passed on Windows in the scoped operations working tree based on `35db27b`, with bundled SQLite 3.55.0. Rust 1.89.0 and 1.100.1 passed nine removal and four transaction tests. Stable Clippy passed.

```sh
cargo +1.89.0 test --locked --manifest-path poc/0/Cargo.toml -p p1-databases --test removal --test transaction
cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-databases --test removal --test transaction
cargo clippy --locked --manifest-path poc/0/Cargo.toml -p p1-databases --test removal -- -D warnings
```

In a disposable copy, treating an unknown insert commit as success made `lost_commit_replies_are_never_counted` fail with an unexpected `Ok(())`. In a second run, fetching the current source by key before deleting it made `never_delete_an_edit_or_a_recreated_key` detect a false removal confirmation.
