# KoR Data in Prelude

An application can collect checks from several authors without asking them to edit the model. A supplier returns an ordinary LinqR `Policy<T>`. The application chooses the models it manages and which declarations to install.

```rust
use kor::App;
use kor_data::{Manage, rules};
use linqr::{Queryable, policy::Policy};

#[derive(Queryable)]
struct Order { id: i64, units: i64 }

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let quantities = Policy::<Order>::new()
    .must("quantity", "Order at least one unit.", |order| order.units > 0)?;

let app = App::builder()
    .manage::<Order>()
    .with(quantities)
    .build()?;

app.run(|| {
    let order = Order { id: 12, units: 0 };
    assert!(rules::<Order>().unwrap().validate(order).is_err());
})?;
# Ok(())
# }
```

This example uses a pre-existing keyed LinqR type. The [outside host](../../poc/0/records/README.md) consumes a separate [`#[entity]` model](../../poc/0/domain/src/lib.rs) and [completion rule](../../poc/0/completion/README.md). It can validate a proposal or use `rules::<Todo>()?.failing()` to select existing violations. A warning leaves a valid submission usable.

## What participates

`manage` collects visible policy values when the application builds. Supply the value with `.with(quantities)`. A constructor that could produce a policy at runtime stays idle. LinqR rejects duplicate codes and predicates at composition. A managed type without contributions has an empty policy. Forgetting to manage the type returns an error when its rules are requested.

The declaration belongs to one application. An operation uses the policy of the host that owns its running scope. The same allocation can be borrowed by a constructor as `&Arc<Policy<Order>>`. A builder that has yet to produce an application cannot supply a checked policy.

This package currently covers rule composition and local validation. The [PoC 0 plan](../../docs/plans/prototype.md#p1a--an-outside-rule-on-a-real-save) tracks persistence and compatibility between writers. For [Cargo discovery](../../core/kor/README.md#choose-what-participates) give the library a plain dependency name such as `data`. This library supplies operations and has no automatic module entry point.
