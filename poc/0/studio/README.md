# Render a proof or keep the original

A print shop can show a page without opening a catalog. Give [Poster](../poster/README.md) an in-memory picture and run the future on the shop's executor.

```rust
let page = Poster::new("Market day", picture).render().await?;
```

[Marketing](../marketing/src/lib.rs) can also keep the original. The caller gets the page, the layout and the saved artwork.

```rust
let release = campaign.render_and_save_original(picture).await?;
let id = release.work.id;
```

The [choice belongs to the shop](tests/hosts/choice.rs). With no catalog it can still render a proof. Asking to save the original renders the layout first, then returns `ReleaseError::Save` with `Error::NoSource` and the proposed artwork. The shop can recover the picture and print it again. An application that only renders a proof has no obligation to prepare a catalog.

## Choose what participates

The [manifest](Cargo.toml) adds `p7-marketing` with the `originals` feature. The host chooses a database adapter and binds `Artwork` to a writable table in an existing catalog.

```rust
use kor::App;
use kor_data::Manage;
use kor_media::library::Artwork;

let app = App::builder().store(db.table::<Artwork>()?).build()?;
let release = app.scope(campaign.render_and_save_original(picture)).await??;
```

[Two hosts](tests/hosts/catalog.rs) run the same campaign concurrently with `App::launch` on the caller's executor. The pages match the plain proof. After shutdown, each catalog has its own original and neither contains the other's ID. Reopening with `.read_from(table)` permits reads. Saving another original returns `Error::ReadOnly` and leaves the catalog unchanged.

## Open an approved catalog

When other contributors supply rules, build the host first. Keep the same table to check what this host is about to use.

```rust
use std::sync::Arc;
use kor::App;
use kor_data::{Manage, rules};
use kor_media::library::Artwork;

let catalog = Arc::new(db.table::<Artwork>()?);
let app = App::builder().store_shared(catalog.clone()).build()?;
let policy = app.run(rules::<Artwork>)??;
catalog.verify_with(&policy).await?;
```

Building the app, inspecting it and rendering an in-memory proof open no database sessions. A host that requires readiness can call `verify_with` before accepting work. Verification opens the database, checks the layout and compares the installed writer requirements. A missing SQLite file stays absent and returns `Unavailable`. A missing table in a reachable database returns `Schema`. If an operator approves creation, `catalog.ensure_with(&policy).await?` can install a missing table. Each save rechecks the writer contract.

The examples use inline bytes. For external storage the host also chooses the field, such as `|a| a.image.bytes`, and the libraries. [Changing the library behind a name](../marketing/tests/approval.rs) can leave every column intact and still invalidate the writer.

## Run from the repository root

```sh
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p7-studio --no-default-features
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p7-studio --no-default-features --features originals
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p7-studio
python -B scripts/check_postgres.py cargo test --frozen --manifest-path poc/0/Cargo.toml -p p7-studio --all-features
```

The [first two runs](tests/hosts.rs) omit both database drivers and AI. Only the second includes Marketing. The default run uses two SQLite files. With both drivers one host uses SQLite and the other uses PostgreSQL. With only `postgres` they open separate tables on the same server.
