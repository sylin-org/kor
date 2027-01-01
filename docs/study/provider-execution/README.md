# Who asked for 512 commits?

[ADR-021](../../architecture/execution.md) · [Mandates](../../plans/execution.md) · [Measurement and failure probes](flow.md) · [Data guide](../../../pillars/kor-data/README.md#compose-a-read-and-a-write)

**The caller asked to save one selection.** The caller never requested a commit for each record. At `6ceb05d` the writer discarded that distinction before the destination could act. The first implementation of ADR-021 keeps the call unchanged.

```rust
Todo::query(|t| t.completed)
    .with(partition("prep_for_cold"))
    .save()
    .with(store("cold_storage"))
    .await?;
```

In the [controlled SQLite comparison](flow.md), 512 records went from **513 sessions to 17**, including the reader. Writer commits fell from 512 to 16. The local time fell from 1,088 ms to 46–82 ms. A stalled writer let the reader get 34 records ahead, up from three. The new bound cost another 31 outstanding records and let one missing acknowledgement affect up to 32 inputs. These are the tradeoffs of the selected default. No rule promises 32 or a particular latency.

## How the choice is made

1. [Data](../../../pillars/kor-data/src/batch.rs) retains the original LinqR question until execution. It resolves each endpoint in its own scope, checks separation and asks about grouping **before the first pull**. It refuses an unsupported surrounding transaction. An empty selection needs no destination provisioning.
2. A [source adapter](../../../pillars/kor-data/src/databases.rs) can declare `.read_ahead()` if the next item can arrive independently of previous writes. SQLite and MongoDB do. An unchanged adapter, arbitrary iterator or independent stream keeps one acknowledgement per write. Even a managed cursor could wait for downstream progress. [An independent stream](../../../poc/0/databases/tests/composed.rs) reads the preceding destination key to compute its next item.
3. The selected [writer](../../../pillars/kor-data/src/provider.rs) can offer a [group](../../../pillars/kor-data/src/provider/group.rs) for this destination partition, intent and retention choice. The first draft passed a copy of the source predicate to the destination. Neither implementation needed it. Keeping the question with the source prevents disclosure before inspection authority is checked. LinqR still drives selection and ordering. The source applies mandatory filters, membership and authorization.
4. The operation waits for a complete group or a clean end of input. It checks every proposal in the destination scope, including placement, policy and the pinned binding. It submits one group and awaits confirmation before submitting another. A producer or validation error discards the unsubmitted remainder. A provider error stops execution. There is no second attempt through the fallback.
5. The [relational family](../../../families/kor-data-relational/src/write/group.rs) declines grouping for retention, parent limits, managed content and reactions. An internal transaction must never let a compensating edit turn a refused individual model change into an accepted one. Content retains its existing ownership checks.

| Eligible destination | Provider decision | Evidence |
|---|---|---|
| SQLite, ordinary insert or replace | Up to 32 checked proposals in one native `VALUES` statement. Wide layouts can reduce that limit. Verify the actual schema and locked writer contract inside the transaction. Bind each proposal and check every returned revision. | [Measured sessions, statements and commits](flow.md) |
| SQLite with a trigger or foreign key | Ordered statements in the same bounded transaction. Verify the contract again before the next row. | [Contract change and repeated keys](../../../poc/0/databases/tests/native_group.rs) · [foreign keys](../../../poc/0/databases/tests/eligibility.rs) |
| PostgreSQL | Existing Data transaction and relational worker, with ordinary enlisted writes. Key 34 conflicted. Keys 1–32 remained and key 33 rolled back, verified on another connection. | [SQLite to PostgreSQL](../../../poc/0/databases/tests/postgres_groups.rs) |
| MongoDB | Ordinary managed writes. A late source error left 37 confirmations. On the return trip SQLite confirmed 32 before a conflict in the next group. | [Both directions](../../../poc/0/streaming/tests/streaming.rs) |

The PostgreSQL adapter only establishes separation across distinct storage engines. Two PostgreSQL connection strings provide insufficient evidence. This work adds no PostgreSQL streaming reader. Session and commit counts above were instrumented on SQLite.

## Who can change it?

An independent solution supplied a recovery budget using existing assembly and Scope. Its input is the number of uncertain records the operator can reconcile. The [complete example](../../../poc/0/databases/tests/eligibility.rs) assembles the smallest supplied budget into a `GroupLimit` and installs it with `context_from`. No change to the selection, caller or adapters was required.

| Input 34 conflicts | Confirmed | Uncertain |
|---|---:|---:|
| No budget or 64 | 32 | 0 |
| Budgets of 10 and 16, either order | 30 | 0 |
| Budget of one | 33 | 0 |

The effective scoped ceiling can narrow an offer or select individual execution. It cannot enable a declined strategy or raise a provider's maximum. Like other scoped values, a nested value replaces the inherited one. Assemble mandatory restrictions together. An application requiring a separate action after each confirmation should await each write explicitly.

An independent adapter author can also enable bounded execution by declaring an independent cursor on an existing adapter binding. With the same [decorated SQLite source](../../../poc/0/databases/tests/native_group.rs), a repeated third key left two confirmations without that declaration and zero when the whole group rolled back. An unchanged writer needs no new method. A writer author can supply a checked native submission with `Group::new` or request existing transaction machinery with `Group::transactional` when every proposal enlists. These are provider commitments. KoR cannot prove a dishonest provider's atomicity.

## Where a different commit boundary matters

* A native SQLite statement can accept a child before the parent in the same `VALUES` list. An immediate reference rejects that order under ordered statements. A reference explicitly declared `DEFERRABLE INITIALLY DEFERRED` is checked at commit by its owner's choice. Our [two schema tests](../../../poc/0/databases/tests/eligibility.rs) show the effect. With the deferred reference both records can succeed as a group while the first fails alone. The application cannot rely on an unspecified group to keep related records together. An atomic requirement needs an explicit supported transaction.
* Repeated keys must retain input order for an ordered source. A managed replacement advanced the destination revision twice. A suppressed update at the revision limit refused the group, leaving earlier revisions unchanged. An archive kept a hidden key occupied and declined grouping.
* [Losing a commit reply](flow.md#what-can-the-caller-recover) after 32 confirmations left 32 uncertain inputs in a full second group, or three in a short tail. Losing a rollback reply retained both failures. A count describes submissions in this execution. It grants no authority to delete a source record and cannot identify keys after restarting an unordered query. The [independent removal job](../scoped-operations/removal.md) retains its separate confirmations.
* The original fast `INSERT … SELECT` benchmark remains an owner-controlled export. Its rollback boundary is acceptable for ordinary inserts. Its missing managed checks are decisive. Automatic source-to-destination SQL translation, MongoDB bulk writes, cross-provider atomicity and arbitrary third-party replacement of a managed writer remain outside this implementation.

## Architectural assessment

Keep the operation as the unit of intent. Keep strategy selection close to the participant capable of proving eligibility. There is no new Core API, LinqR fork, global strategy registry, connection pool or stored progress field. The solution's contribution specializes a bound. The destination owns actual execution. An opaque whole-query handoff needs stronger evidence that both source and destination policies survive translation.

The next useful measurement is sensitivity to row width, commit latency and concurrent writers. Compare alternative provider ceilings under a fixed recovery budget. A record limit alone provides no fixed byte ceiling. A separate investigation could measure whether retaining a writer session across groups pays for its lifetime and cancellation complexity.

## Reproduce

The working tree started at `6ceb05d`. See the [provider prerequisites and fresh target settings](../../../CONTRIBUTING.md#rust-checks) and [SQLite timings](flow.md). The production call and probes use only public contracts.

```sh
cargo test --locked --workspace --no-default-features
cargo test --locked --workspace --all-features
cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-databases --test eligibility --test native_group --test composed
python -B scripts/check_postgres.py cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-databases --features postgres
python -B scripts/check_mongodb.py cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-document -p p1-streaming
```

Repeat the provider commands with `cargo +1.89.0 test` for the minimum compiler.
