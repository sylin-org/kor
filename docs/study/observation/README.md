# Who needs to know that a write finished?

[ADR-023](../../architecture/observation.md) · [Mandates](../../plans/observation.md) · [Failure probes and costs](costs.md) · [Data guide](../../../pillars/kor-data/README.md#hear-about-write-outcomes)

**The application can keep the same call when a listener arrives or leaves.** In the [reservation test](../../../poc/0/databases/tests/atomic_outcomes.rs) the caller chooses between ordinary sequencing and one commit.

```rust
reserve(1, 2).await?;
let decision = atomic(reserve(4, 5)).await?;
```

The first request produces two record outcomes. The second produces one transaction outcome. The business function contains two inserts and no observation code. When the second insert conflicts, an earlier ordinary insert survives. Propagating that error out of an atomic body requests rollback. Handling the error inside a viable transaction allows the other work to commit. A deliberate rollback travels in the returned decision. The caller still needs to handle it.

## One declaration, three questions

The [independent database consumer](../../../poc/0/databases/tests/interests.rs) owns a small Rust declaration. Its example contributor accepts every occurrence it is offered. This deliberately tests the publisher's authority boundary.

1. **What is configured?** Two assemblies read the same visible declarations. One produces a public startup section. One retains the functions and installation IDs for sign-in. The report names the available listeners, including a monitor whose grant will expire. A hidden declaration stays out. Neither SQLite file exists at this point. [Reporting](../../../core/kor/src/report.rs) now includes completed visible assemblies alongside literal sections, in declaration order. [A dormant factory](../../../core/kor/tests/inventory.rs) remains untouched.
2. **What applies now?** The [allocation owner](../../../poc/0/allocation/src/lib.rs) retains independent store and layout origins. An authorized comparison distinguishes a new source of the same value from a changed value at the same source. The [origin tests](../../../poc/0/allocation/tests/sign_in.rs) exercise both. The solution associates the session with active and skipped installation IDs. A configured monitor that cannot subscribe never appears as active. No account code or connection string appears in these receipts.
3. **What happened?** Two concurrent sessions each insert, encounter a conflict and save again. The first listener receives success, failure and success. The second has permission only for failures and sees one failure. Both save again after revocation without producing another delivery. The caller still gets each operation's own result.

This example produces evidence for a host to display or record. It does not automatically log every login. Keep installation IDs within one host. An operator needing durable correlation must supply suitable identifiers. The [bootstrap and login guidance](../../architecture/open-decisions.md#where-did-this-setting-come-from) still applies.

## What Core had to change

An ordinary event source already preserves occurrences, applies LinqR predicates and supports revocation. Two properties make it unsuitable by itself for optional diagnostics. A panicking callback can unwind through the publishing operation. A scoped reaction can interrupt the same work it observes, including when registration fails.

The optional [Diagnostics source](../../../core/kor/src/watch/events.rs) reuses that router and subscription model. It hands consumers a read-only question. Diagnostic reactions still belong to the scope, but an expired registration or a failed handler cannot interrupt that scope. Ask for an explicit subscription to inspect registration failure. [Tests](../../../core/kor/tests/events.rs) also cover ordinary supervised behavior, busy delivery, reentry and listener departure.

The first publisher runs listeners synchronously. A slow handler can delay it. There are zero waiting slots. A concurrent or recursive matching publication can be refused. The missed count measures refused or interrupted publications, including partial delivery. It does not establish how many listeners consumed a message. Unwinding panics are contained. Process aborts and durable delivery remain outside the contract.

**Scope alone cannot isolate listeners.** In a disposable probe, an unrestricted listener registered in session A on a shared stream received B's occurrence while seeing A's facts. The solution creates one source per authorized audience, narrows the question before sharing it and registers callbacks outside the publishing context. This assumes trusted code in the host. A scope fact is available to code executing inside that scope. Keep required effects such as a guaranteed audit entry in the participating operation.

## What the operation knows

| Owner | Evidence and counterexample |
|---|---|
| [Individual write](../../../pillars/kor-data/src/record.rs) | Report one completed or refused request, including a partition move. Count possible exposure only once preparation has succeeded. Cancelling a stalled schema check left zero inputs in doubt. |
| [Composed write](../../../pillars/kor-data/src/batch.rs) | Report the confirmed prefix and the actual uncertain group once. A lost reply after 32 confirmations left three uncertain inputs on a short tail. Native inspection found 35 records after a lost commit reply and 32 after a lost rollback reply. |
| [Explicit transaction](../../../pillars/kor-data/src/transaction.rs) | Report one decision, including rollback, uncertainty or cancellation. Counts measure transactions here. Individual record calls stay provisional. No count identifies keys or certifies delivery of unrelated external effects. |
| [External provider](../../../poc/0/databases/tests/external_group.rs) | An adapter called public `atomic` inside its group. The first implementation leaked both private transactions as extra outcomes. Marking only the destination scope preserved one independent producer write and one batch result. [PostgreSQL](../../../poc/0/databases/tests/postgres_groups.rs) also reported a single failed batch with 32 confirmed records. |
| [Media](../../../poc/0/previews/tests/composition.rs) | A successful PNG or WebP render reports actual dimensions and byte count. Preparation and failed encoding report no success. A reused plan carries its selected encoder and limits. The rendering scope owns the audience. Standalone thumbnail processing needs neither a host nor a diagnostic source. |

## Assessment

Keep the optional publisher and the startup change. Both addressed reproduced failures. The Data and Media wrappers keep publication private. The example's login menu and interest type belong to the solution. No general coordinator, persistent registry, common outcome schema or automatic history was needed. The current observations cannot reconstruct arbitrary Rust control flow, explain every native strategy, or recover individual inputs after process loss. A cancelled future cannot recall a submitted write. A listener whose scope has already ended cannot rely on receiving cancellation.

Compare the [measured costs](costs.md) against the documentation checkpoint `dca1ca6`. With watch enabled, no source added 48 requested bytes per ordinary save and no additional allocation. One and four matching listeners each added one allocation. Timing ranges overlapped. The feature-off allocation counts and sizes matched baseline. Removing a contribution and compiling out a feature are separate checks.

## Verification

These runs cover overlapping suites on Windows. The local stable compiler was Rust 1.100.1. The database consumer uses real files and a disposable PostgreSQL server. No MongoDB observation claim is made here.

| Run | Passed | Ignored in this run |
|---|---:|---:|
| Stable workspace, all features | 371 | 18 |
| Stable workspace, no defaults | 255 | 18 |
| Rust 1.89.0 Core, watch and report | 278 | 1 |
| Allocation, databases and previews on stable and 1.89.0 | 94 each | 5 each |
| Stable database consumer with PostgreSQL enabled | 78 | 4 |
| Stable SQLite flow and cost tests with ignored probes enabled | 18 | 0 |

The launcher's eight tests passed on both compilers. The portable Core builds passed on WebAssembly with no defaults and with watch and reporting enabled. Clippy passed with warnings denied in the workspace and in the three consumer packages. The [subtraction check](../../../scripts/check_subtraction.py) passed. An earlier version overestimated uncertainty while preparing the table. The corrected test pauses before the first write. An independent provider also reproduced two extra outcomes before the destination acquired its own submission scope.

## Reproduce

Use a [fresh target directory and disposable providers](../../../CONTRIBUTING.md#rust-checks). Run the measurements separately with the commands in [costs](costs.md#reproduce).

```sh
cargo test --locked --workspace --all-features
cargo test --locked --workspace --no-default-features
cargo test --locked -p kor --features watch,report --test events --test inventory
cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-allocation -p p1-databases -p p6-previews
python -B scripts/check_postgres.py cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-databases --features postgres
cargo +1.89.0 test --locked --manifest-path poc/0/Cargo.toml -p p1-allocation -p p1-databases -p p6-previews
python -B scripts/check_subtraction.py
```
