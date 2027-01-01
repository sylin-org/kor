# PoC 0 / P1 managed records

**Prelude status.** The examples describe the current source. Run the [provider checks](#run-the-checks) before drawing conclusions about the revised write behavior.

[The transaction test](tests/transaction.rs) handles a failed audit, propagates the same error, requests rollback and loses replies after real database operations. [The limit test](tests/transaction_limits.rs) checks related records at commit. It also exercises SQLite rolling back the whole transaction and a caller dropping a save while its answer waits. [Configured stores](../databases/tests/transaction.rs) add first-use preparation, a second database and moves between partitions.

The [model](../domain/src/lib.rs) knows about a title and a completion flag. The [rule author](../completion/src/lib.rs) knows when a title is required. A different crate decides where the data lives.

The [branch example](tests/branches.rs) filters tickets by the signed-in user’s branch and transfers a ticket by editing a field. It needs no isolation contributor.

The [support queue](tests/tickets.rs) uses a named predicate on the ticket and in both SQL dialects. It reads a three-field view, edits a ticket and retries a refused assignment. [Stage symbols](tests/symbols.rs) keep their declared names and sort order.

```rust
use kor::App;
use kor::prelude::*;
use kor_data::{Manage, Record};
use kor_data_relational::Database;
use p1_domain::Todo;
use std::sync::Arc;

async fn work(db: Database) -> Result<(), Box<dyn std::error::Error>> {
    let table = Arc::new(db.table::<Todo>()?);
    let app = App::builder()
        .store_shared(table.clone())
        .with(p1_completion::rules()?)
        .build()?;
    app.scope(table.ensure()).await??;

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

Reads and saves return ordinary Rust values. `save()` writes the value at its current key in the running scope, even if another writer has changed that row. Choose `insert()` to refuse an existing key. The [comparison test](tests/comparison.rs) uses the caller’s grant to show a proposed title alongside the current one.

A file-backed host calls `work(kor_data_sqlite::sqlite(path)).await?`. A local server host calls `work(kor_data_postgres::postgres(config)).await?`. The [PostgreSQL adapter](../../../adapters/kor-data-postgres/README.md) uses a trusted local server without TLS. Inside the app scope, `table.ensure()` provisions the table with the combined policy. To check an existing store without creating tables, get the assembled policy with `let policy = kor_data::rules::<Todo>()?;` in that scope and call `table.verify_with(&policy).await?`. The [approval test](tests/approval.rs) includes a matching legacy table with no writer agreement. The [writer requirements](../../../families/kor-data-relational/README.md#choose-a-table) still apply to every managed write.

The [task writer](tests/writer.rs) calls `add_task("Print the proof")` in several hosts. Conflicting sources fail at build. An unmanaged model, missing store, read-only binding and unavailable SQLite file each return a distinct reason at save time. After the host provisions the file, the same proposal saves under its original ID.

For read access only, choose `App::builder().read_from(table).build()?`. Use `Todo::records().ask(&Todo::pending().all()).await?` to reuse a question defined by the domain. [Data](../../../pillars/kor-data/README.md) resolves the active host and partition on first poll.

## Reuse a business key

[A Country value](tests/lifetimes.rs) survives deletion and recreation of `"BR"`. An older value can replace the new row with `save()`. A delete requires the supplied contents to match the current row, even after a key has been reused. [Independent processes](tests/delete_process.rs) race an Agent deletion against an assignment. [An offline move](tests/lifetime_handoff.rs) deletes the last row between inventory and retirement. The destination starts without that row and can use the key again.

To stop and start PostgreSQL while the original value remains in memory, run the following test alone. The helper gives the disposable server an anonymous Docker volume and checks that its address remains stable. The test compares the server's actual start times.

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
- [Unique customer addresses](tests/unique.rs) race separate hosts in the compatibility layout and check that independently scoped claims stay separate.
- [Process checks](tests/process.rs) start a creator, two independent editors and a fresh observer. The editors race to insert the same copy. The loser checks that a second insert fails and then replaces the copy with a save.
- [Two writers claiming the last slot](tests/capacity_process.rs) use different keys. A fresh observer checks that only the winning ticket exists.
- [Related edits](tests/capacity.rs) change capacity while assigning a ticket, move an assignment and reopen a resolved ticket. [Adoption](tests/adopt.rs) checks the same rule over earlier data across the partitions in the fixture.
- [Durable transitions](tests/reactions.rs) inspect the typed requests after reopening. The [process race](tests/reaction_process.rs) interrupts a real enqueue and then races two assignments. The observer must find just the winning request.

With both adapters enabled the suite also [moves a store in both directions](tests/handoff.rs), [drains in-flight edits](tests/drain.rs) and [recovers from a failed copy](tests/interrupt.rs). Each scenario owns a separate database on the disposable server.

The [prototype epic](../../../docs/plans/prototype.md#p1-data-dependencies) records what these runs establish and the remaining limits.
