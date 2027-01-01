# How far can SQLite read ahead?

These are the original single-write results. The [grouped comparison](../provider-execution/flow.md) measures the current provider defaults.

The [outside consumer](../../../poc/0/databases/tests/flow.rs) observed **three uncommitted records at peak** on inputs of 16, 512 and 4,096 records. The destination had executed its first insert when only three rows had left SQLite. The cost of this implementation is one destination session and commit per record.

```rust
let copy = Packet::query(|p| p.id > 0)
    .order_by(|p| p.id)
    .with(HOME)
    .insert()
    .with(COLD);
let confirmed = copy.await?;
```

The query uses `kor_data::WriteQuery`. Awaiting `Packet::all().with(COLD)` directly still requests a vector. [LinqR row consumption](../../../pillars/kor-data/src/rows.rs) lets the [composed write](../../../pillars/kor-data/src/batch.rs) wait for each confirmation before requesting another record. The [synchronous cursor bridge](../../../pillars/kor-data/src/provider/cursor.rs) can hold one queued observation while a third record waits for space.

## Measurement

The test author wraps sessions on two private files through the public relational API. A recursive SQLite statement seeds the source, including an excluded key zero. Both bindings have been provisioned when timing begins. The probe counts each row at the [SQLite scan callback](../../../adapters/kor-data-sqlite/src/lib.rs), before it enters the channel, and subtracts successful native commits. It holds the first commit for 20 ms while the reader can still run. Independent transactions then take exclusive locks on both files and check the row counts, key ranges and contents.

| Selected records | First write reached | Elapsed including stall | Peak records | Peak payload bytes | Observed process peak bytes |
|---:|---:|---:|---:|---:|---:|
| 16 | 5.2 ms | 75 ms | 3 | 12,312 | 10,596,352 |
| 512 | 4.7 ms | 1.76 s | 3 | 12,312 | 12,374,016 |
| 4,096 | 6.3 ms | 12.96 s | 3 | 12,312 | 13,287,424 |

Each scanned record carries an eight-byte key and 4,096 bytes of text. The byte column counts these logical values once per outstanding row. Driver pages, temporary copies, allocator overhead and SQL execution state are outside that measure. The final column samples the entire test process, including setup and verification. On Windows each case ran separately with `--exact` and `--include-ignored`, sampling `Process.PeakWorkingSet64` every two milliseconds. The first-write timing includes polling the gate. These samples establish no latency guarantee or universal byte ceiling. Larger values cost more, and an engine may materialize a sort or other work internally.

## What the faster statement changes

The optional comparison removes the stall. The same filtered keys went to a managed table and to a separate plain export table owned by the test. The latter used one SQLite connection, `ATTACH` and `INSERT … SELECT` ordered by key. Timing includes those operations and excludes table creation. Opening the same number of empty sessions in a separate run measures connection and worker overhead without writes.

| Records | Managed sessions | Managed copy | Plain export | Empty sessions |
|---:|---:|---:|---:|---:|
| 16 | 17 | 61 ms | 2.5 ms | 16 in 6.2 ms |
| 512 | 513 | 1.89 s | 19.8 ms | 512 in 169 ms |

The native export is eligible when the caller owns the schema and requests one statement. With key two occupied, the statement left only key two. A managed insert with a later conflict retained the confirmed prefix. The export also bypasses managed validation, visibility, revisions and attachment handling. Substituting it automatically would break the contract. This experiment supplies an independent export through public sessions. It leaves automatic specialization and equivalence for managed operations open.

## Interruptions and isolation

| Intervention | Observed result |
|---|---|
| Drop before the first row leaves the scan, then separately while the second is held back | Zero and one destination records respectively. Both files admitted exclusive access. |
| Drop while the second write waits at commit | The submitted write finished. Two records persisted and no third write started. |
| Lose the producer before sending row three | Two confirmations followed by `Unavailable`. Only an explicit end marker succeeds. |
| Lose the reply after SQLite committed row two | One confirmation and `UnknownCommit`. Both records existed on disk. |
| Change the default during a fallible stream or continue a cursor on another host using the same file | Both operations stopped. The stream left the new file unopened and the second host received no buffered record. |
| Seal the source to exclude key one and insert into occupied key three | Only key two was confirmed. All five originals remained. |
| Supply an invalid collection member or a stream error | Each stopped after one confirmation. The later valid value stayed absent. |
| Request the managed copy inside a transaction | `SplitTransaction` before opening the destination. |

Dropping demand does not abort an in-progress native call. These tests release the held worker after cancellation. They establish cleanup once the driver returns. They cover SQLite and ordinary text fields. The [cross-provider cases](../../../poc/0/streaming/tests/streaming.rs) exercise different layouts separately.

## Reproduce

Observed on Windows with Rust 1.100.1, bundled SQLite 3.55.0 and LinqR 0.4.2, using the scoped operations working tree over `35db27b`. Use the [fresh target settings](../../../CONTRIBUTING.md#build-artifacts-and-scratch-files) with incremental compilation and debug information disabled.

```sh
cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-databases --test flow -- --include-ignored --nocapture --test-threads=1
cargo clippy --locked --manifest-path poc/0/Cargo.toml -p p1-databases --test flow --no-deps -- -D warnings
```

In a disposable source copy, replacing the single-slot channel with an unbounded channel let the reader finish all 16 records before the first commit. The slow-writer check failed. Moving the confirmation increment before the write reported two acknowledgements instead of one after the lost reply. Treating channel closure as successful exhaustion returned `Ok(2)` for the lost producer. The interruption test caught both faults independently.
