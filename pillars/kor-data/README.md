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

The declaration belongs to one application. An operation uses the policy of the host that owns its running scope. The same allocation can be borrowed by a constructor as `&kor_data::Rules<Order>`. A separate `Arc<Policy<Order>>` supplied for a preview stays independent. A builder that has yet to produce an application cannot supply a checked policy.

## Read and edit a record

`.store(table)` manages that model and binds reads and writes. Use `.read_from(table)` when the host only needs reads. Neither opens a connection during composition. See the [SQLite and PostgreSQL host](../../poc/0/relational/README.md) for provisioning and scope setup.

```rust
use kor_data::Record;
use linqr::Queryable;

#[derive(Queryable)]
struct Order { id: i64, units: i64 }

async fn restock(id: i64) -> Result<(), kor_data::Error> {
    let mut order = Order::require(id).await?;
    order.units += 2;
    order.save().await
}
```

A new value's `save` creates one record. A duplicate returns `Refused` with the original proposal. Use `upsert` to request replacement explicitly. A saved or retrieved `Tracked<T>` edits the observation it came from. A failed edit keeps the caller's changes. An edit cannot move to a different identity, host binding or tenant. `Tenant(i64)` selects a partition, with zero as the default. The caller supplies that choice. It grants no authority.

A whole-row question carries the revision needed for an edit. `select` on a scalar returns the plain value. Select a column before asking for distinct values. A whole-entity `distinct` cannot preserve the required observation.

```compile_fail
use kor_data::Record;
use linqr::{LinqSource, Queryable};

#[derive(Queryable)]
struct Order { id: i64, units: i64 }

let _ = Order::query(|o| o.units > 0).distinct().all();
```

## Supply a store

Implement [`Read<T>`](src/provider.rs) to answer the supplied question. An editable answer needs one observation of the full row and revision. Implement `Write<T>` separately. Data submits a checked proposal. A provider compares its required contract with the application's and changes the record atomically. Only return the new revision after commit. An uncertain outcome needs reconciliation. See the [relational family](../../families/kor-data-relational/README.md) for an implementation.

For [Cargo discovery](../../core/kor/README.md#choose-what-participates) give the library a plain dependency name such as `data`. This library supplies operations and has no automatic module entry point.
