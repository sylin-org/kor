# Save a Todo in the database I added

**Prelude host experiment.** The [restart test](tests/isolation.rs) runs this convention in a process named `TenancyApp`.

The [application manifest](Cargo.toml) includes SQLite. Without a configured location the adapter chooses `<binary>.sqlite` in the working directory. Building the host leaves the file absent. First use prepares it.

```rust
use kor::prelude::*;
use kor_data::{Record, manage};

#[entity]
struct Todo {
    title: String,
}

let app = kor::app!(using = [manage::<Todo>()])?.build()?;

let todo = new!(Todo { title: "Ship it".into() });
let saved = app.scope(todo.save()).await??;
```

An owner can [prepare an empty location](tests/choice.rs) before the first user arrives. From the app scope, ask `db.at(HOME).make_available::<Todo>().await?`. The owner grants creation per location with `.create_if_missing()`. A check with `db.at(HOME).verify::<Todo>()` always leaves a missing file absent. Both use the model's existing declarations. Neither requires a sample Todo.

The host chooses its default once from the startup inventory. [Adding another file](tests/choice.rs) leaves an established default intact. The owner can select a new one with `db.set_default(name)?`. With the same key in both files, changing the default sends the next save to the newly selected file. The first file keeps its earlier value. With `kor-data/guard`, [comparing the title](../../../pillars/kor-data/README.md#compare-an-edit) also uses the current selection. Losing a prepared file returns an error and leaves the file missing.

[Add PostgreSQL](tests/providers.rs) and the two providers can compete for the default. The host can choose SQLite, a particular model can prefer PostgreSQL, and a scoped operation can select either.

[Select a partition](tests/containers.rs) to keep the same ID in several places. The example below runs inside the app scope after saving a note under ID 7 in both places.

```rust
use kor_data::{partition, with};

let ordinary = Note::require(7).await?;
let earlier = with(partition("archive"), Note::require(7)).await?;
```

`with` selects the partition for the read and restores the outer context afterwards. The [transaction example](tests/transaction.rs) saves the same ID in a second partition. A save there can replace an existing value. Use `insert` to reject a collision.

A deployment contributor can add a market or language independently. The container test uses one mapping across a shared table, separate tables and a [database assigned to one customer](../../../families/kor-data-relational/README.md#choose-a-database). Those choices belong to the host in this prototype.

The [layout probe](../../../docs/study/scoped-operations/layout.md) counts physical name renders, reader calls and provider opens across saves, preparation and verification on SQLite and MongoDB.

## Install the adapters explicitly

An embedder can [choose the same two adapters](tests/providers.rs) without Cargo discovery. Give each model the bundle before converting it to a module. The bundle includes Data, so install it once.

```rust,ignore
use kor::{App, Module};
use kor_data::{Database, Store, adapters, manage};

let providers = adapters(kor_data_sqlite::module()).and(kor_data_postgres::module());
let mut reminders = manage::<Reminder>();
let mut bulletins = manage::<Bulletin>().prefer(Store::named("postgres"));
reminders.accept(&providers);
bulletins.accept(&providers);

let builder = App::builder().with(Module::from(providers));
let builder = reminders.install(builder);
let app = bulletins.install(builder)
    .with(Database::new("sqlite", "local.sqlite").create_if_missing())
    .with(Database::new("postgres", config).create_if_missing())
    .build()?;
```

## Keep work with the saved record

The [SQLite example](tests/reactions.rs) installs `Module::new().with(on_enter("announce", Notice::rule(|n| n.ready)))` on a configured host. A second module asks for work on exit. An explicit host can reopen the file with those modules in reverse order and read the same requests through `db.at(LOCAL).pending::<Notice>().await?` in its app scope. This read leaves a missing database absent.

Duplicate recipient names fail at build. An [unsupported adapter](tests/external_group.rs) refuses the selected binding before creating storage. Module reactions apply to configured models. If you supply a [prebuilt SQL table](../../../families/kor-data-relational/README.md#commit-work-with-the-record), attach the reactions to that table yourself.

## Run the checks

Run the checks from the repository root. The second command makes PostgreSQL available only to a test helper. The last command needs the [disposable PostgreSQL instance](../../../scripts/check_postgres.py).

```sh
cargo test --manifest-path poc/0/Cargo.toml -p p1-databases
cargo test --manifest-path poc/0/Cargo.toml -p p1-databases --features private-postgres
python -B scripts/check_postgres.py cargo test --manifest-path poc/0/Cargo.toml -p p1-databases --features postgres
```
