# PoC 0 / P1 read compiler

Can a question about [Todo](../domain/src/lib.rs) return the revision needed to edit it without adding a revision or tenant to the model?

This experiment uses LinqR 0.4.2 and the SQL compiler in `linqr-store`. It compiles the same questions for SQLite and PostgreSQL. It opens no database. The [Todo-specific mapping](src/lib.rs) belongs here until a reusable relational family replaces it.

```rust
use p1_domain::Todo;
use p1_questions::{text, tracked};

let pending = Todo::pending().order_by(|t| (t.title, t.id)).take(3);
let (edit, _) = tracked(42, &pending.all()).unwrap();
let (titles, _) = text(42, &pending.select(|t| t.title).all()).unwrap();
assert_eq!(edit.mandatory_scope.len(), 1);
assert_eq!(titles.mandatory_scope.len(), 1);
```

The private row puts the tenant and revision first, then the title before the ID. A typed projection maps the public fields by name. The compiler applies the tenant restriction before the user's window. A complete read selects the Todo and revision together. A text projection keeps only the requested value.

The original terminal tells us whether the caller requested a complete row. Applying `distinct` to the entity changes that mode even though the output type still says `Todo`.

```compile_fail,E0277
use p1_domain::Todo;
use p1_questions::tracked;

let question = Todo::pending().distinct().all();
let _ = tracked(42, &question);
```

Run `cargo +1.89.0 test --locked` or `cargo test --locked` here. The [compiler checks](tests/questions.rs) inspect the SQL, parameter values and output types for both dialects. A separate check decodes the selected fields from a Rust value using LinqR's row decoder.

The experiment covers whole-row `all`, `first` and `find`, plus a text projection. The tenant is a supplied input. These checks leave authorization, native driver codecs, transaction isolation, committed stamps and stale writes to tests on real stores.
