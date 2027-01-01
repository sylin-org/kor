# Save a Todo in the database I added

The [application manifest](Cargo.toml) includes the SQLite adapter. The host supplies the file and allows KoR to create missing tables. A single configured database needs no default.

```rust
use kor::prelude::*;
use kor_data::{Database, Record, manage};

#[entity]
struct Todo {
    title: String,
}

let app = kor::app!(using = [manage::<Todo>()])?
    .with(Database::new("sqlite", "todos.sqlite").create_if_missing())
    .build()?;

let todo = new!(Todo { title: "Ship it".into() });
let saved = app.scope(todo.save()).await??;
```

An owner can [prepare an empty location](tests/choice.rs) before the first user arrives. From the app scope, ask `db.at(HOME).make_available::<Todo>().await?`. The owner grants creation per location with `.create_if_missing()`. A check with `db.at(HOME).verify::<Todo>()` always leaves a missing file absent. Both use the model's existing declarations. Neither requires a sample Todo.

[Add a second file](tests/choice.rs) and the owner can name the default. The test gives both files the same record ID and revision. Changing the default leaves the original edit with its author, who can still save it to the original file. With `kor-data/guard`, [comparing the title](../../../pillars/kor-data/README.md#compare-an-edit) requires the same file. If it disappears, the comparison reports the provider error and leaves the file missing.

[Add PostgreSQL](tests/providers.rs) and the two providers can compete for the default. The host can choose SQLite, a particular model can prefer PostgreSQL, and a scoped operation can select either.

[Select a partition](tests/containers.rs) to keep the same ID in several places. The example below runs inside the app scope after saving a note under ID 7 in both places.

```rust
let ordinary = Note::require(7).await?;
let earlier = partition("archive").scope(Note::require(7)).await??;
```

The first `?` on the second line checks the scope. The second checks the read. The application can add a market or language independently. The same test runs one branch declaration against a shared table, separate tables and a [database assigned to one customer](../../../families/kor-data-relational/README.md#assign-an-empty-database). The record operations stay the same.

Run the checks from the repository root. The second command makes PostgreSQL available only to a test helper. The last command needs the [disposable PostgreSQL instance](../../../scripts/check_postgres.py).

```sh
cargo test --manifest-path poc/0/Cargo.toml -p p1-databases
cargo test --manifest-path poc/0/Cargo.toml -p p1-databases --features private-postgres
python -B scripts/check_postgres.py cargo test --manifest-path poc/0/Cargo.toml -p p1-databases --features postgres
```
