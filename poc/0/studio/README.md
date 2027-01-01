# Render a proof or keep the original

A print shop can show a page without opening a catalog. Give [Poster](../poster/README.md) an in-memory picture and run the future on the shop's executor.

```rust
let page = Poster::new("Market day", picture).render().await?;
```

[Marketing](../marketing/src/lib.rs) also offers to keep originals. The caller sees what will survive the call.

```rust
let release = campaign.render_and_save_original(picture).await?;
let id = release.work.id;
```

The host can promise this operation before it starts accepting work. Marketing supplies one declaration.

```rust
pub fn module() -> kor::Module {
    kor_data::writes::<Artwork>(Campaign::render_and_save_original).package(kor::package!())
}
```

Pass the method itself. Its Rust type gives the host a useful name when a store is missing or ambiguous. Converting it to a function pointer first loses that name. KoR checks the declared input without running the future. Direct Rust calls remain available without registration.

## Choose what participates

The [manifest](Cargo.toml) enables `kor/discovery`. The optional dependency `kor-marketing` names the `p7-marketing` package. The `originals` feature includes it. With that feature active, pick one of these paths.

```rust
use kor::App;
use kor_data::Manage;
use kor_media::library::Artwork;

let app = App::builder()
    .with(kor_marketing::module())
    .store(db.table::<Artwork>()?)
    .build()?;
```

With discovery, the same host can accept the participating dependency.

```rust
let app = kor::app!()?.store(db.table::<Artwork>()?).build()?;
```

The explicit path works without discovery. The application chooses the adapter and supplies `db`. Both paths take a single writable table. `.manage::<Artwork>()` collects rules and `.read_from(table)` provides reads. Neither can save the original. [The two hosts](tests/hosts/catalog.rs) use `App::launch` on the caller's executor. After shutdown, each catalog has its own original and neither contains the other's ID.

For a proof, `kor::app!(without = ["kor-marketing"])?` leaves Marketing callable and removes its startup requirement. The [choice example](tests/hosts/choice.rs) goes one step further. It offers a proof and `requires_writer::<Artwork>(Edition::SaveOriginal)` as named alternatives. With no writer, a proof still works. Selecting the original fails before rendering. This chooses an operation within a host. The host still has one store per model.

## Open an approved catalog

When other contributors supply rules, build the host first. Keep the same table to check what this host is about to use.

```rust
use std::sync::Arc;
use kor_data::{Manage, rules};
use kor_media::library::Artwork;

let catalog = Arc::new(db.table::<Artwork>()?);
let app = kor::app!()?.store_shared(catalog.clone()).build()?;
let policy = app.run(rules::<Artwork>)??;
catalog.verify_with(&policy).await?;
```

Building and inspecting the app open no database sessions. Verification opens the database, checks the layout and compares the installed writer requirements. A missing SQLite file stays absent and returns `Unavailable`. A missing table in a reachable database returns `Schema`. If an operator approves creation, `catalog.ensure_with(&policy).await?` can install a missing table. A failed check leaves provisioning or migration up to the host. Each save rechecks the writer contract.

The examples use inline bytes. For external storage the host also chooses the field, such as `|a| a.image.bytes`, and the libraries. [Changing the library behind a name](../marketing/tests/approval.rs) can leave every column intact and still invalidate the writer. Discovery does not grant access to a model, start inference or publish the page.

## Run from the repository root

```sh
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p7-studio --no-default-features
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p7-studio --no-default-features --features originals
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p7-studio
python -B scripts/check_postgres.py cargo test --frozen --manifest-path poc/0/Cargo.toml -p p7-studio --all-features
```

The [first two runs](tests/hosts.rs) omit both database drivers and AI. Only the second includes Marketing. The default run uses two SQLite files. With both drivers one host uses SQLite and the other uses PostgreSQL. With only `postgres` they open separate tables on the same server.
