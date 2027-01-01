# PoC 0 / P1 managed records

The [model](../domain/src/lib.rs) knows about a title and a completion flag. The [rule author](../completion/src/lib.rs) knows when a title is required. A different crate decides where the data lives.

The [support queue](tests/tickets.rs) uses a named predicate on the ticket and in both SQL dialects. It reads a three-field view, edits a tracked ticket and retries a refused assignment. [Stage symbols](tests/symbols.rs) keep their declared names and sort order.

```rust
use kor::App;
use kor::prelude::*;
use kor_data::{Manage, Record};
use kor_data_relational::Database;
use p1_domain::Todo;

async fn work(db: Database) -> Result<(), Box<dyn std::error::Error>> {
    let table = db.table::<Todo>()?;
    let completion = p1_completion::rules()?;
    table.ensure_with(&completion).await?;
    let app = App::builder().store(table).with(completion).build()?;

    app.scope(async {
        let mut todo = new!(Todo {
            title: "Check the proofs".into(),
            done: false,
        }).save().await?;
        todo.done = true;
        todo.save().await?;
        assert!(Todo::require(todo.id).await?.done);
        Ok::<_, Box<dyn std::error::Error>>(())
    }).await??;
    Ok(())
}
```

A file-backed host calls `work(kor_data_sqlite::sqlite(path)).await?`. A local server host calls `work(kor_data_postgres::postgres(config)).await?`. The [PostgreSQL adapter](../../../adapters/kor-data-postgres/README.md) uses a trusted local server without TLS. Provisioning is explicit. A process opening a provisioned store can call `table.verify_with(&completion).await?` to check it without creating tables. The [approval test](tests/approval.rs) includes a matching legacy table with no writer agreement. The [writer requirements](../../../families/kor-data-relational/README.md#choose-a-table) still apply to every managed write.

The [task writer](tests/writer.rs) declares `kor_data::writes::<Todo>(add_task)`. Omitting the store or supplying two writers names `add_task` and `Todo` before SQLite creates a file.

For read access only, choose `App::builder().read_from(table).build()?`. Use `Todo::records().ask(&Todo::pending().all()).await?` to reuse a question defined by the domain. [Data](../../../pillars/kor-data/README.md) resolves the active host and tenant on first poll.

## Reuse a business key

[An old Country handle](tests/lifetimes.rs) survives deletion and recreation of `"BR"`. Its edits and a stale deletion both fail. [Independent processes](tests/delete_process.rs) race an Agent deletion against an assignment. [An offline move](tests/lifetime_handoff.rs) deletes the last row between inventory and retirement. The destination still knows which revisions to avoid.

To stop and start PostgreSQL while the original handle remains in memory, run the following test alone. The helper gives the disposable server an anonymous Docker volume and checks that its address remains stable. The test compares the server's actual start times.

```sh
python -B scripts/check_postgres.py --restart cargo test --frozen --manifest-path poc/0/Cargo.toml -p p1-relational --no-default-features --features postgres --test lifetimes -- --exact postgres
```

## Run the checks

From the repository root, the default uses only a temporary SQLite file.

```sh
cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-relational
```

For a disposable PostgreSQL server, first cache `postgres:17-alpine` in Docker. The [test helper](../../../scripts/check_postgres.py) exposes a private test database on loopback to one command and removes the container on exit. Run the same tests with and without the SQLite dependency.

```sh
python -B scripts/check_postgres.py cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-relational --no-default-features --features postgres
python -B scripts/check_postgres.py cargo test --locked --manifest-path poc/0/Cargo.toml -p p1-relational --all-features
```

- [Session checks](tests/session.rs) inspect the catalog, submit a rollback and reopen the store.
- [Record checks](tests/records.rs) exercise unchanged application code on both engines, including policy upgrades, audit, partition selection, projections, binary data and competing edits.
- [Restricted reads](tests/permit.rs) reuse the same saved question under different permissions and preserve both the partition and the caller's restriction before a limit.
- [Ordered lookups](tests/batch.rs) compare one set query with individual key lookups. [Snapshot checks](tests/snapshot.rs) change a price and add a missing one while the read is in progress.
- [Unique customer addresses](tests/unique.rs) race separate hosts on one tenant and verify independent claims across tenants.
- [Process checks](tests/process.rs) start a creator, two independent editors and a fresh observer. The loser retries the stale edit after the winner has committed.
- [Two writers claiming the last slot](tests/capacity_process.rs) use different keys. A fresh observer checks that only the winning ticket exists.
- [Related edits](tests/capacity.rs) change capacity while assigning a ticket, move an assignment and reopen a resolved ticket. [Adoption](tests/adopt.rs) checks the same rule over older rows in multiple tenants.
- [Durable transitions](tests/reactions.rs) inspect the typed requests after reopening. The [process race](tests/reaction_process.rs) interrupts a real enqueue and then races two assignments. The observer must find just the winning request.

With both adapters enabled the suite also [moves a store in both directions](tests/handoff.rs), [drains in-flight edits](tests/drain.rs) and [recovers from a failed copy](tests/interrupt.rs). Each scenario owns a separate database on the disposable server.

The [prototype epic](../../../docs/plans/prototype.md#p1-data-dependencies) records what these runs establish and the remaining limits.
