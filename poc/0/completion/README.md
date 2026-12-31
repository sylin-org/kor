# PoC 0 / P1 completion rule

A draft can have an empty title. A completed Todo needs a title. Only the empty string fails this rule, so a space counts as a title.

This crate depends on [the domain](../domain/src/lib.rs) and LinqR. A caller can use [one rule](src/lib.rs) to check a proposed edit and audit existing rows.

```rust
use linqr::prelude::LinqSource;
use p1_domain::{Todo, TodoId};

let policy = p1_completion::rules().unwrap();
let mut draft = Todo { id: TodoId::fresh(), title: String::new(), done: false };
assert!(policy.validate(&draft).is_ok());

draft.done = true;
assert!(policy.validate(&draft).is_err());

let existing = vec![draft];
let failures = existing.audit(&policy).unwrap();
assert_eq!(failures[0].1[0].code, "completed_title");
```

Run `cargo test --locked` here to check validation, audit and [recovery of an owned proposal](tests/completion.rs). These checks use in-memory values. A host chooses where to apply the policy.
