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

A session carries a configured store name, an optional prefix and the winning layer for each setting. Credentials stay with the host. If the chosen store disappears, the operation fails.

The owner assigns case-insensitively unique company codes using ASCII letters and digits. Sign-in checks that syntax for shared stores and lowercases the code. The owner remains responsible for uniqueness.

## Explain a sign-in

An authorized reader can see where each choice came from even when two layers supplied the same value. Here the tenant pins the store already selected by the solution. A later change to the solution default would leave that pin in effect.

```rust
use p1_allocation::{Change, INHERIT, Origin, Setting, Settings, example::*, sign_in};

let previous = sign_in("CompanyA", INHERIT, INHERIT, BASELINE, authorized)?;
let pin = Settings { store: Some(SHARED), ..INHERIT };
let next = sign_in("CompanyA", pin, INHERIT, BASELINE, authorized)?;
assert_eq!(next.origins().layout, Origin::Solution);
assert!(next.changes_since(&previous).eq([Change {
    setting: Setting::Store,
    from: Origin::Solution,
    to: Origin::Tenant,
    value_changed: false,
}]));
# Ok::<(), Box<dyn std::error::Error>>(())
```

At the first successful sign-in, the host can pass `session.origins()` to an authorized reader. On replacement, compare only assignments that reader may inspect. Pass each `Change` once, outside the scope that holds the full allocation. Neither projection includes store names, prefixes or company codes. Layout compares shared with dedicated. It ignores differences in company codes.

The host owns session identity, audience checks and revocation. These projections carry no grant, retain no previous session and publish nothing on subsequent Data operations. See the [sign-in tests](tests/sign_in.rs).
