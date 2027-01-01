# PoC 0 / P1 read compiler

**Compiler experiment only.** Can a saved question about [Todo](../domain/src/lib.rs) keep its filters and ordering when a private SQL layout changes the order of the fields? This example uses a synthetic filter and an extra output column to test the mapping. [Data](../../../pillars/kor-data/README.md#read-and-edit-a-record) returns plain models and accepts a save without those inputs.

The [Todo-specific mapping](src/lib.rs) uses LinqR 0.4.2 and the SQL compiler in `linqr-store`. It compiles the same questions for SQLite and PostgreSQL without opening a database.

```rust
use p1_domain::Todo;
use p1_questions::{text, tracked};

let pending = Todo::pending().order_by(|t| (t.title, t.id)).take(3);
let (edit, _) = tracked(42, &pending.all()).unwrap();
let (titles, _) = text(42, &pending.select(|t| t.title).all()).unwrap();
assert_eq!(edit.mandatory_scope.len(), 1);
assert_eq!(titles.mandatory_scope.len(), 1);
```

In this fixture, `tracked` names the projection that includes the extra column. Both projections map public fields by name and apply the supplied filter before the user's window. The text projection returns only the requested value.

The original terminal tells us whether the caller requested a complete row. Applying `distinct` to the entity changes that mode even though the output type still says `Todo`.

```compile_fail,E0277
use p1_domain::Todo;
use p1_questions::tracked;

let question = Todo::pending().distinct().all();
let _ = tracked(42, &question);
```

Run `cargo +1.89.0 test --locked` or `cargo test --locked` here. The [compiler checks](tests/questions.rs) inspect the SQL, parameter values and output types for both dialects. A separate check decodes the selected fields from a Rust value using LinqR's row decoder.

This experiment covers whole-row `all`, `first` and `find`, plus a text projection. It establishes no behavior for authorization, native driver codecs or writes.
