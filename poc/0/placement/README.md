# PoC 0 / P2 · One document, two places for the bytes

The [document](src/lib.rs) has a title and a binary field. A writer can edit the title and open the bytes by their immutable object ID. Replacement associates a new object with the same document. The host chooses where the bytes live.

```rust
use kor::{App, prelude::*};
use kor_data::{Manage, Record};
use kor_data_relational::Database;
use p2_placement::Document;

async fn save(db: Database) -> Result<(), Box<dyn std::error::Error>> {
    let documents = db.table::<Document>()?;
    documents.ensure().await?;
    let app = App::builder().store(documents).build()?;

    app.scope(async {
        let draft = new!(Document {
            title: "Notes".into(),
            content: vec![0, 1, 255].into(),
        }).save().await?;
        let mut document = Document::require(draft.id).await?;
        document.title = "Minutes".into();
        document.save().await?;
        assert_eq!(&*document.content.open().await?, &[0, 1, 255]);
        Ok::<_, Box<dyn std::error::Error>>(())
    }).await??;
    Ok(())
}
```

For a file library, enable `storage` and change the host's table declaration. Use a dedicated directory and retain its identity file when moving it.

```rust
# #[cfg(feature = "storage")]
# async fn bind(db: kor_data_relational::Database, directory: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
# use p2_placement::Document;
let library = kor_storage_file::open(directory).await?;
let documents = db.table::<Document>()?.external(|d| d.content, library)?;
# documents.ensure().await?;
# Ok(())
# }
```

The [tests](tests/placement.rs) restart the application between creation, a title edit, a content replacement and the final read. The [observers](tests/observe/mod.rs) delegate to real database sessions and files. They check that a title query and edit leave the payload alone. An explicit `content.open()` reads the bytes for the current reference. Inline writes can join a caller transaction. A table with external files refuses that transaction before it writes a file.

A complete read returns a `Document`. A later `save()` writes that value in the running scope, replacing the row with the same ID if one exists. Use `insert()` to refuse an occupied ID. A projected title is an ordinary string without record operations.

```compile_fail,E0599
use kor::prelude::*;
use kor_data::Record;
use p2_placement::Document;

async fn edit_projection() -> Result<(), kor_data::Error> {
    let title = Document::query(|d| d.title == "Notes")
        .select(|d| d.title).first().await?.unwrap();
    title.save().await?;
    Ok(())
}
```

## What the host supplies

Both placements use `kor` with `entity`, LinqR, and `kor-data` and `kor-data-relational` with `blob`. Choose the [SQLite](../../../adapters/kor-data-sqlite/README.md) or [PostgreSQL](../../../adapters/kor-data-postgres/README.md) adapter. The database records the document’s key, title and a reference to its immutable bytes.

| Host choice | Where the bytes live | Additional dependencies |
| --- | --- | --- |
| Inline | A companion table in the same database. A save commits the bytes and record together. | None |
| External | A file library selected for `Document::content`. The database retains the reference. | `kor-data-relational/storage`, `kor-storage` and `kor-storage-file` |

The [test package](Cargo.toml) reuses [P1's temporary databases](../relational/src/lib.rs) and uses `futures-executor` to run the hosts. A new process opens each binding for each step. Changing the binding can leave titles readable while preventing content access and writes. A failed external save can leave an unreferenced object. [P3](../../../docs/plans/prototype.md#p3--interrupt-a-save-across-two-stores) covers recovery across stores.

## Run the checks

From the repository root, run SQLite alone first. Inspect its dependency tree before enabling the file library.

```sh
cargo test --locked --manifest-path poc/0/Cargo.toml -p p2-placement
cargo tree --locked --manifest-path poc/0/Cargo.toml -p p2-placement
cargo test --locked --manifest-path poc/0/Cargo.toml -p p2-placement --features storage
```

For PostgreSQL, cache the image once. The [helper](../../../scripts/check_postgres.py) creates a fresh server for each command. Disable the default `sqlite` feature to check PostgreSQL alone. The final command exercises both adapters together.

```sh
docker pull postgres:17-alpine
python -B scripts/check_postgres.py cargo test --locked --manifest-path poc/0/Cargo.toml -p p2-placement --no-default-features --features postgres
python -B scripts/check_postgres.py cargo test --locked --manifest-path poc/0/Cargo.toml -p p2-placement --no-default-features --features postgres,storage
python -B scripts/check_postgres.py cargo test --locked --manifest-path poc/0/Cargo.toml -p p2-placement --all-features
```

Run each test command with `cargo +1.89.0 test` as well. [Reused IDs](tests/versions.rs) exercise equal-length content collisions, duplicate inserts and a reference from another partition in the compatibility fixture.

## Interrupt the save or move

Run these with a fresh database and a private temporary directory. Repeat with `cargo +1.89.0 test`. The first run only needs SQLite. The second includes PostgreSQL.

```sh
cargo test --locked --manifest-path poc/0/Cargo.toml -p p2-placement --features storage -- --nocapture
python -B scripts/check_postgres.py cargo test --locked --manifest-path poc/0/Cargo.toml -p p2-placement --all-features -- --nocapture
```

- [Interrupted saves](tests/interruption.rs) exit in the native transaction, after preparing a file and after a committed write. Another case loses the commit reply without exiting.
- [Damaged files](tests/integrity.rs) substitute different bytes of the same length. Another case deletes the file and retries the same object ID with a new owner. Both attempts must leave the original reference unable to return the wrong bytes.
- [Competing owners](tests/reclaim.rs) share one object and remove the owner rows directly through native SQL. This isolates the cleanup test. Managed deletion is still open. The test also pauses an actual writer and checks another partition, a second table and a public file with the same object ID.
- [Final PostgreSQL commit](tests/drain.rs) uses three sessions. One holds the last write after its file guard is gone. A third session observes cleanup waiting for the writer. The newly committed owner still opens its bytes.
- [Relocation](tests/relocate.rs) kills a process before, during and after the switch in both directions. A concurrent title edit changes no bytes. It must still invalidate the captured inventory.

[Measured outcomes](../../../docs/plans/prototype.md#p3-recovery-evidence) apply to a trusted local directory and a single authoritative database. These process exits do not simulate power loss.
