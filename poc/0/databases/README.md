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

[Add a second file](tests/choice.rs) and the owner can name the default. The test gives both files the same record ID and revision. Changing the default leaves the original edit with its author, who can still save it to the original file.

[Add PostgreSQL](tests/providers.rs) and the two providers can compete for the default. The host can choose SQLite, a particular model can prefer PostgreSQL, and a scoped operation can select either.

Run the checks from the repository root. The second command makes PostgreSQL available only to a test helper. The last command needs the [disposable PostgreSQL instance](../../../scripts/check_postgres.py).

```sh
cargo test --manifest-path poc/0/Cargo.toml -p p1-databases
cargo test --manifest-path poc/0/Cargo.toml -p p1-databases --features private-postgres
python -B scripts/check_postgres.py cargo test --manifest-path poc/0/Cargo.toml -p p1-databases --features postgres
```
