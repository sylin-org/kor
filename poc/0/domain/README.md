# PoC 0 / P1 domain

The same crate can supply the model to a query, a policy author or a host. These tests use in-memory LinqR collections. Building the library needs no running app, driver or store.

Enable `entity` on `kor`. The [package](Cargo.toml) has one dependency. The [declarations](src/lib.rs) use `kor::prelude::*`. To name a LinqR type directly, use `kor::linqr`.

```rust
use kor::prelude::*;
use p1_domain::{Country, Todo};

let todo = new!(Todo { title: "Ship something useful".into(), done: false });
let id: Id<Todo> = todo.id;
let todos = vec![todo];
let pending = Todo::pending();
let found = todos.query(pending.test()).find(id).unwrap();
assert_eq!(found.unwrap().title, "Ship something useful");

let country = Country { code: "BR".into(), name: "Brazil".into() };
assert_eq!(country.key(), "BR");
```

## Constructing a fresh Todo

Supply every domain field. Rust diagnoses the missing field.

```compile_fail,E0063
use kor::prelude::*;
use p1_domain::Todo;

let todo = new!(Todo { title: "Missing done".into() });
```

Use an ordinary literal when the identity is already known.

```compile_fail,E0062
use kor::prelude::*;
use p1_domain::Todo;

let original = new!(Todo { title: "First".into(), done: false });
let copy = new!(Todo { id: original.id, title: "Copy".into(), done: false });
```

A struct update would silently copy any omitted fields.

```compile_fail
use kor::prelude::*;
use p1_domain::Todo;

let original = new!(Todo { title: "First".into(), done: false });
let copy = new!(Todo { title: "Copy".into(), ..original });
```

Each conventional identity belongs to its own model. In [Data](../../../pillars/kor-data/README.md#choose-a-partition), a key identifies a record within the chosen partition.

```compile_fail,E0308
use kor::prelude::*;
use p1_domain::Todo;

#[entity]
pub struct Project { pub name: String }

let project = new!(Project { name: "Open".into() });
let todo = Todo { id: project.id, title: "Ship".into(), done: false };
```

Country has an explicit business key. Construct it with a literal.

```compile_fail,E0277,E0560
use kor::prelude::*;
use p1_domain::Country;

let country = new!(Country { code: "BR".into(), name: "Brazil".into() });
```

An author-defined method named `new_id` cannot opt an explicit key into automatic allocation.

```compile_fail,E0277
use kor::prelude::*;

#[entity]
pub struct Account {
    #[key]
    pub id: String,
}

impl Account {
    pub fn new_id() -> String { "member".into() }
}

let account = new!(Account {});
```

The single-field uniqueness declaration takes no SQL arguments. Declare it once.

```compile_fail
use kor::prelude::*;

#[entity]
struct Customer {
    #[unique]
    #[unique]
    email: String,
}
```

## Keep the field ordinary

The [support model](src/support.rs) declares `Stage`, `Agent` and `Ticket`. [An outside caller](tests/support.rs) assigns a ticket before either record reaches a store. A delivery contributor can ask whether the author marked a field, even when a [nested value](tests/embedded.rs) is absent.

```rust
use kor::prelude::*;
use p1_domain::support::Ticket;

assert!(Ticket::is_protected(&["description"]));
assert!(!Ticket::is_protected(&["subject"]));
```

Mark a field once. The application chooses the replacement text, if any.

```compile_fail
use kor::prelude::*;

#[entity]
struct Customer {
    #[protected]
    #[protected]
    email: String,
}
```

The marker takes no arguments.

```compile_fail
use kor::prelude::*;

#[value]
struct Address {
    #[protected(mask = "private")]
    street: String,
}
```

## Run the checks

From this directory, run the native tests and compile the library for WebAssembly.

```sh
cargo +1.89.0 test --locked --no-default-features
cargo test --locked --no-default-features
cargo build --locked --no-default-features --target wasm32-unknown-unknown
```

The [integration tests](tests/identity.rs) check generated keys, supplied identities, borrowed business keys, composite lookups and the same predicate against one value and a collection. The WebAssembly build checks portability at compile time.

## Choose the fields in a view

The [queue](tests/views.rs) asks for `tickets.select(AttentionItem::project)`. A field uses its own name unless you choose a path with `#[select(draft.summary)]`. Rust catches a missing source field at the declaration.

```compile_fail,E0609
use kor::prelude::*;
use p1_domain::Todo;

#[view(Todo)]
struct Card {
    headline: String,
}
```

A view must preserve the source type, including the possibility of a missing value.

```compile_fail,E0271
use kor::prelude::*;
use p1_domain::{Agent, Ticket};

#[view(Ticket)]
struct Owner {
    assignee: Id<Agent>,
}
```
