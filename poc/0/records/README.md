# P1 · Which application owns a Todo rule?

The [host tests](tests/rules.rs) use the [domain](../domain/README.md), [completion rule](../completion/README.md) and [Data library](../../../pillars/kor-data/README.md) from separate packages. The model and policy author can both build without the Data library.

```rust
let app = App::builder()
    .manage::<Todo>()
    .with(p1_completion::rules()?)
    .build()?;
```

A generic check asks for `rules::<T>()` inside the running scope. Another caller asks which existing rows fail. Both use the same combined policy. The two-host test checks the same value concurrently under different rules, then nests one host in the other. A call after its scope ends cannot recover the old binding.

The [support ticket](tests/model.rs) has its own assignment invariant. A generic host adds a rank requirement in just one application. Both hosts keep the assignment check, and a duplicate fails the build.

Run from this directory. The second pair removes the completion crate from the build.

```sh
cargo +1.89.0 test --locked
cargo test --locked
cargo +1.89.0 test --locked --no-default-features
cargo test --locked --no-default-features
cargo tree --locked --no-default-features
```

The in-memory tests check which predicate the host bound. [Shared cases](src/lib.rs) take applications prepared by each provider. These cases cover scoped queries, duplicate inserts and a unique-address race. The [MongoDB fixture](../document/README.md) still needs updates before the three providers can be checked together. The tests also save an older Todo from a second host and check that both fields are replaced. The host supplies its executor and inspection steps. The library depends on no driver.
