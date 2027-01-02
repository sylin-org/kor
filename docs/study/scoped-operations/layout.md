# How often does a configured family render a name?

**R1 and R3 follow-up.** The [current probe](../../../scripts/layout.rs) runs the same one-input scope construction on an empty host and a two-provider host. Both recorded 500,000 allocations, zero reallocations and 22,500,000 cumulative bytes for 100,000 scopes on Windows. The root shares immutable host facts. Operation inputs and snapshot results stay local. For each provider five writes used one project read and two renders. Inspection opened neither provider. SQLite opened seven connections during the writes. MongoDB created one client. The timing observations below describe the earlier implementation.

Five saves used **two physical names** on each of SQLite and MongoDB. The application saved twice in one session, twice in a nested partition and once back in the session. A language change accompanied the second save. Preparing the existing location, verifying its contract and reading both records added zero renders.

The [prefix probe](../../../poc/0/databases/tests/particles.rs) makes one lookup followed by 100,000 repeats. Without the contributor no reader runs. The ordinary [snapshot](../../plans/realignment.md#r1-review) reads once. A reader explicitly marked `.live()` reads 100,001 times. Within each run the physical name stays the same.

## Where the result lives

The [configured instance](../../../pillars/kor-data/src/databases.rs) owns a binding per model and encoded set of physical coordinates. First use serializes binding for that key. The family gets a shape with the residual row values removed. The [table](../../../families/kor-data-relational/src/mapping.rs) and [collection](../../../families/kor-data-document/src/lib.rs) keep the resolved layout, including the name and key definitions. Explicitly constructed handles can still serve multiple partitions.

An independent family can compare [`Partition::same_layout`](../../../pillars/kor-data/src/container.rs) before reusing a layout for the same model and instance. The comparison covers encoded name coordinates and ordered residual field names. Relational execution also checks retention. Families implementing `provider::Database::catalog` now accept an `Arc<Self::Binding<T>>` and return an `Arc<dyn Catalog<T>>` on success. This lets [administration](../../../pillars/kor-data/src/databases/catalog.rs) inspect the same binding without cloning a driver or repeating the mapping.

Each operation resolves its effective setting and its declared layout. The [independent index consumer](../../../poc/0/databases/tests/resources.rs) follows the selected store and model to SQLite's native primary index. The [MongoDB check](../../../poc/0/document/tests/resources.rs) inspects BSON and unique keys. Both exercise separate prefixes, a dedicated store without a prefix and a retired store. [Two contributors](../../../poc/0/databases/tests/particles.rs) can supply the same prefix while the current receipt identifies a different declaration. A changing setting changes the next save. An author can supply a snapshot locally and get the earlier record.

## Probe

Run from the repository root with Python 3.11 or later, Docker and a local `mongo:9.0` image. The [helper](../../../scripts/check_layout.py) adds counters at `Partition::identifier`, SQLite connection open and MongoDB client creation in a disposable copy. The [two-adapter program](../../../scripts/layout.rs) uses `stats_alloc` 0.1.10 only in that copy. MongoDB clients own pools, so client counts do not measure sockets.

```sh
python -B scripts/check_mongodb.py python -B scripts/check_layout.py
python -B scripts/check_mongodb.py cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-databases -p p1-document
cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-databases --test particles -- --include-ignored --nocapture
```

Observed on Windows with Rust 1.100.1, bundled SQLite 3.55.0 and MongoDB 9.0.9. Compared commit `35db27b` with the working tree implementing scoped operations. The original code failed the two-render assertion on SQLite. Repeating with the observed baseline counts in the disposable copy let both providers finish the five saves and subsequent checks.

| Count per adapter | Original | With retained layouts |
|---|---:|---:|
| Prefix reads for five saves | 5 | 5 |
| Identifier calls through five saves | 11 | 2 |
| Identifier calls including administration and reads | 19 | 2 |
| SQLite opens through saves / through reads | 7 / 11 | 7 / 11 |
| MongoDB client creations through saves / through reads | 1 / 1 | 1 / 1 |

One unoptimized run with incremental compilation and debug information disabled gave the following costs. A separate prefix kept the preflight measurements independent of the five saves. No preflight opened a provider.

| Operation | Original elapsed | New elapsed | New allocations / reallocations | New bytes allocated |
|---|---:|---:|---:|---:|
| Construct and drop 100,000 scopes with one fact | 191 ms | 188 ms | 500,000 / 100,000 | 35,300,000 |
| First SQLite resource | 705 µs | 854 µs | 85 / 6 | 5,504 |
| First MongoDB resource | 121 µs | 165 µs | 63 / 7 | 4,092 |
| 100,000 repeated SQLite resources | 618 ms | 650 ms | 800,000 / 100,000 | 29,700,000 |
| 100,000 repeated MongoDB resources | 647 ms | 636 ms | 800,000 / 100,000 | 29,700,000 |

Both first uses cost three extra allocations. Repeated inspection kept the same allocation count. The existing uninstrumented SQLite timing probe took 361 ms without the contributor and 531 ms with it. These samples include scheduling noise and establish no latency improvement. The full instrumented process peaked at 21,499,904 bytes of working set.

After the adapter identity checks changed, a second run with identical inputs produced the same counts of renders, readers, opens and allocations. First-use bytes were 5,512 on SQLite and 4,100 on MongoDB. Warm requests allocated 29,700,000 bytes per 100,000 inspections on either engine. The process peak was 21,639,168 bytes.

## Lifetime and failure

Eight simultaneous first inspections with a new prefix caused one render. A sibling session reused the earlier layout. Two attempts at an overlong identifier both reached validation and neither opened SQLite. Weak references showed that all 1,000 distinct partition names survived session exit and none remained strongly held after store retirement. The probe reports how many names remain before retirement and requires the retired instance to release them all. The instance has no eviction limit. Even a failed binding can leave an empty slot until retirement.

In a disposable copy, removing `.rev()` from [`Scope::get`](../../../core/kor/src/scope.rs) let an outer fact outrank an invalid inner prefix. The snapshot test failed at the expected refusal. The unmodified test passed and recovered the original values. The probe does not interrupt a driver during initialization or establish durable ownership across differently configured hosts. No Core dependency tracking or general caching of effectful readers was needed for these layout decisions.
