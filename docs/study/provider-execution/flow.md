# How much work did SQLite do?

The [copy probe](../../../poc/0/databases/tests/flow.rs) moved 512 records with **16 writer sessions, 16 managed inserts and 16 commits**. The [previous implementation](../scoped-operations/flow.md) needed 512 of each. A trigger changed the statement count back to 512 while the writer and commit counts stayed at 16.

```rust
Packet::query(|p| p.id > 0)
    .order_by(|p| p.id)
    .with(HOME)
    .insert()
    .with(COLD)
    .await?;
```

## Compare the same selection

The test provisioned two private files before starting the timer. Each source record carried an eight-byte key and 4,096 bytes of text. The filter excluded key zero. The probe wrapped real SQLite sessions, counted each writer at its first `INSERT INTO "packets"`, counted each such statement separately and credited its returned rows only after native commit. Each managed run also opened one source session.

| Input | Execution | Writers | Managed inserts | Commits | Elapsed |
|---:|---|---:|---:|---:|---:|
| 16 | `6ceb05d` | 16 | 16 | 16 | 34.1 ms |
| 16 | Managed `VALUES` | 1 | 1 | 1 | 3.4–5.8 ms |
| 16 | Audit trigger | 1 | 16 | 1 | 4.1–10.3 ms |
| 512 | `6ceb05d` | 512 | 512 | 512 | 1,088 ms |
| 512 | Managed `VALUES` | 16 | 16 | 16 | 46–82 ms |
| 512 | Audit trigger | 16 | 512 | 16 | 89–156 ms |

The baseline used the same counters on the old code. The ranges show two local runs of the new comparison. The [relational family](../../../families/kor-data-relational/src/write/group.rs) chose groups of up to 32 here. With an audit trigger it ran ordered statements in each transaction. The probe verified each inserted key in the audit table. The extra audit work affects timing. The statement counts exclude SQL inside the trigger, contract checks and transaction control.

A separate plain export used one SQLite session, `ATTACH` and one `INSERT … SELECT`. It took 7–16 ms for 512 rows in the same two runs. It skipped managed validation and revision handling. Occupying key two caused the whole statement to fail. Repeating 512 empty session opens alone took 86–164 ms. These samples establish no latency guarantee.

## Hold the first commit

The worker paused for 20 ms after the first managed insert group had executed, before committing. On 65 inserts, 512 saves and 4,096 inserts, **34 records had reached the scan callback** by the end of the pause. The peak number produced minus committed also stayed at 34. That covers one group of 32, a channel slot and the row at the callback. In one run the worker reached the first pause after 2.5, 3.5 and 4.9 ms respectively.

That peak represents 139,536 logical bytes. The original 16, 512 and 4,096 record runs peaked at three outstanding records or 12,312 logical bytes. A scoped `GroupLimit` of one reproduced the three-record peak on 16 inputs. The count excludes copies, SQL execution state and driver buffers. Larger records cost more. These observations cover this SQLite mapping.

## What can the caller recover?

The failure probes use ordered keys starting at one. After releasing the workers, independent sessions took exclusive locks on both files and checked counts, key ranges and bodies. The source retained every original, including zero.

| Interruption | Confirmed | Uncertain | Destination records |
|---|---:|---:|---:|
| Producer disappeared before delivering row 3 | 0 | 0 | 0 |
| Producer disappeared before delivering row 35 | 32 | 0 | 32 |
| Destination policy refused key 35 | 32 | 0 | 32 |
| Lost reply after first commit | 0 | 32 | 32 |
| Lost reply after second full commit | 32 | 32 | 64 |
| Lost reply after final three-record commit | 32 | 3 | 35 |
| Synthetic conflict after staging three rows, then lost rollback reply | 32 | 3 | 32 |

The probe hid replies after SQLite had acted. The caller saw `UnknownCommit` on a lost commit reply. The lost rollback reply preserved both the conflict and the provider error in `RollbackFailed`. The probe counted two submissions and one commit in that case. No uncertain submission was repeated. In a disposable copy, changing [acknowledgement accounting](../../../pillars/kor-data/src/batch.rs) to always report one uncertain record made the lost-reply test fail on the first full group.

Dropping the future while reading row 1 or 36 left zero or 32 records respectively. Dropping it with the first or second commit held left 32 or 64 once the worker resumed. A submitted write can finish after cancellation.

In a separate conflict case, mandatory visibility excluded key one. Keys 2 through 33 committed. Occupied key 35 stopped the next group, leaving 34 and 36 absent. Saving the same selection then succeeded for all 35 visible inputs. [ADR-021](../../architecture/execution.md) leaves the group size to the eligible provider. An author who must act after each acknowledgement can await each record directly.

## Reproduce

Windows, bundled SQLite 3.55.0, LinqR 0.4.2, test profile with the [fresh target settings](../../../CONTRIBUTING.md#build-artifacts-and-scratch-files). The timing samples used Rust 1.100.1. All 15 tests passed on 1.100.1 and 1.89.0, including the two normally ignored measurements.

```sh
cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-databases --test flow -- --include-ignored --nocapture --test-threads=1
cargo +1.89.0 test --locked --manifest-path poc/0/Cargo.toml -p p1-databases --test flow -- --include-ignored --test-threads=1
cargo clippy --locked --manifest-path poc/0/Cargo.toml -p p1-databases --test flow -- -D warnings
```
