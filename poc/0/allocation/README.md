# Resolve a destination and a prefix at sign-in

The solution host installs `tenancy()` once. This example starts after a membership check, with settings supplied by the owner's control plane.

```rust
use p1_allocation::{INHERIT, example::*, sign_in, tenancy};

let app = kor::App::builder().with(tenancy()).build()?;
let session = sign_in("CompanyA", INHERIT, INHERIT, BASELINE, authorized)?;
assert_eq!(session.prefix(), Some("companya"));
let dedicated = sign_in("CompanyC", COMPANY_C, PREMIUM, BASELINE, authorized)?;
assert_eq!(dedicated.source(), &PRIVATE);
assert_eq!(dedicated.prefix(), None);
# Ok::<(), Box<dyn std::error::Error>>(())
```

The [SQLite](../databases/tests/resources.rs) and [MongoDB](../document/tests/resources.rs) hosts run ordinary work with `app.scope(work).with(session).await?`. Both install the same two contributions.

```rust
use kor::Module;
use kor_data::{prefix, source};
use p1_allocation::Allocation;

Module::new()
    .with(source(Allocation::source))
    .with(prefix(999, Allocation::prefix));
```

Each setting takes its first value from the tenant, tier or solution baseline. Company C supplies the store and inherits the dedicated layout from Premium. The owner's `authorized` function checks the resulting company, store and layout together before sign-in succeeds.

A session carries only a configured store name and an optional prefix. Credentials stay with the host. If the chosen store disappears, the operation fails.

The owner assigns case-insensitively unique company codes using ASCII letters and digits. Sign-in checks that syntax for shared stores and lowercases the code. The owner remains responsible for uniqueness.
