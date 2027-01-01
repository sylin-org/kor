# What can a listener infer from a SQLite write?

A listener can tell how many writes the caller confirmed. It cannot see the database after the reply was lost. The [flow tests](../../../poc/0/databases/tests/flow.rs) use that difference to check the [observation contract](../../architecture/observation.md).

## Hide the reply

The probe uses a private SQLite source and destination. It hides a reply **after** a real commit or rollback, or holds the native worker while the caller drops its future. Once the worker finishes, separate SQLite sessions obtain exclusive locks and check both files, including the selected keys and text. Only the test has this extra evidence.

Each observed copy delivered one outcome, including copies that used several transactions. The table shows records in the destination when the test reopened it. The source retained its originals, including excluded key zero.

| Intervention | Status | Confirmed | Uncertain | On disk |
|---|---|---:|---:|---:|
| Copy 65 rows, with and without an audit trigger | Succeeded | 65 | 0 | 65 |
| Refuse key 35 or lose the producer before delivering it | Failed | 32 | 0 | 32 |
| Hide the second full commit reply, 80 selected | Unknown | 32 | 32 | 64 |
| Hide the last commit reply, 35 selected | Unknown | 32 | 3 | 35 |
| Fail after staging the last three, then hide the rollback reply | Unknown | 32 | 3 | 32 |
| Cancel while reading row 1 | Cancelled | 0 | 0 | 0 |
| Cancel while reading row 36 | Cancelled | 32 | 0 | 32 |
| Cancel with the second full commit paused | Cancelled | 32 | 32 | 64 |
| Cancel with the three-row commit paused | Cancelled | 32 | 3 | 35 |

Limiting submissions to one record reduced uncertainty to one when the second commit lost its reply or the caller cancelled during that commit. Only one prior write was confirmed. In the rollback case the caller still received both the original conflict and the failed rollback. The diagnostic omits private causes.

The listener also received `Cancelled` with both counts zero for a direct insert and a one-element collection dropped while SQLite was checking the table schema. The test captured that report before releasing the worker, then checked that no insert ran and the file contained no record.

## What stayed in memory?

With the first commit held for 20 ms, the observed 65-row copies peaked at 34 records produced by the scan but still uncommitted. The [same bound](../provider-execution/flow.md#hold-the-first-commit) held without a listener. The group holds up to 32, the channel holds one and another can be at the scan callback. At 4,096 bytes of text and an eight-byte key per row, 34 records represent 139,536 logical bytes. This excludes temporary copies and SQLite's own buffers.

The [diagnostic source](../../../core/kor/src/watch/events.rs) reserves zero waiting slots. One publication can run callbacks synchronously. A slow callback can delay its caller. A matching publication during that delivery can be missed. In the [pressure test](../../../core/kor/tests/events.rs) one callback published a second occurrence, then paused while another thread published a third. The listener received only the first and a later fourth. The owner counted two missed publications. A panicking handler in a separate test left its peer running and registered one gap. A diagnostic listener cannot guarantee an audit record.

## Cost per ordinary save

The [timing test](../../../poc/0/databases/tests/observation_costs.rs) updates one counter 64 times in a warm scope, checking the final value after each sample. Each interest matches all writes and adds the confirmed count to its own atomic counter. The test checks 64 confirmations per listener. Four rounds rotate the order. Timing excludes schema creation, scope construction, listener setup and the verification read.

| Build and audience | Allocations per save | Requested bytes per save | Median ms for 64 (range) | Saves/s at median |
|---|---:|---:|---:|---:|
| `dca1ca6`, watch and report off | 109 | 9,241 | 144.2 (116–192) | 444 |
| Working tree, watch and report off | 109 | 9,241 | 149.9 (128–175) | 427 |
| `dca1ca6`, watch and report on | 109 | 9,257 | 122.3 (116–135) | 523 |
| Working tree, no source | 109 | 9,305 | 125.9 (116–141) | 508 |
| Idle source | 109 | 9,305 | 127.8 (117–137) | 501 |
| One listener | 110 | 9,337 | 116.9 (112–127) | 547 |
| Four listeners | 110 | 9,337 | 136.4 (118–152) | 469 |

With the same features enabled, adding observation support cost 48 requested bytes per save even without a source. One or four matching listeners added one allocation and another 32 bytes. All samples had 39 reallocations per save. Disabling watch and report restored the baseline allocation counts and sizes. The time ranges overlap. These samples cannot establish a speedup or a reliable throughput penalty.

Counts cover the instrumented Rust global allocator across the process. Requested bytes include growth on reallocation and exclude SQLite's native allocations. They measure cumulative requests. Total live memory and retained listener state were outside this measurement.

## Reproduce

Run with the [fresh target settings](../../../CONTRIBUTING.md#build-artifacts-and-scratch-files). The observations above used Windows x86-64, Rust 1.100.1, SQLite 3.55.0 and the unoptimized test profile. For the instrumented comparison I overlaid the changed Core and Data code and database tests on copies of `dca1ca6`.

```sh
cargo test --locked -p kor --features watch --test events diagnostics_
cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-databases --test flow --test observation_costs -- --include-ignored --test-threads=1 --nocapture
```

For allocation counts use disposable copies with equal-length paths, as in the [layout probe](../../../scripts/check_layout.py). Add `stats_alloc = "=0.1.10"` to the test package's dev-dependencies only in those copies. Insert the first three lines before `let started` in `sample` and the last two immediately after `let elapsed`.

```rust
#[global_allocator]
static ALLOCATOR: &stats_alloc::StatsAlloc<std::alloc::System> = &stats_alloc::INSTRUMENTED_SYSTEM;
let region = stats_alloc::Region::new(ALLOCATOR);
// ... timed loop ...
let stats = region.change();
eprint!("allocs={} reallocs={} bytes={} ", stats.allocations, stats.reallocations, stats.bytes_allocated);
```

Run the timing test alone, initially omitting `--locked` so Cargo can update the disposable lockfile. For `dca1ca6` and the feature-off comparison, copy in the test through the warm-up save and finish the test with `for _ in 0..4 { block_on(app.scope(sample()))??; } Ok(())`. Use the `dca1ca6` test package manifest for both feature-off samples. For the baseline with both features enabled, add `--features kor-data/watch,kor/report` on the command line.

The tests caught two errors in disposable copies. Reporting the group limit instead of the actual input count on cancellation put 32 in doubt for the three-row tail. Marking the record pending before schema preparation reported one uncertain write before the first insert could run.
