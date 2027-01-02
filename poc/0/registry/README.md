# Give the same checklist to two customers

The [checklist](../checklist/README.md) owns `add` and `pending`. Its Cargo manifest, models and operations stay the same for a personal copy and a hosted service. The solution adds [Tenancy](../allocation/README.md) to the product host. Its [registry](src/lib.rs) runs in a separate KoR application.

```rust,ignore
let customers = app()?.with(pool).with(tenancy()).build()?;
let owner = Registry::open(control, identify).await?;
let session = owner.login(proof).await?;
session.run(&customers, add("Order paper")).await??;
```

The operator first registers resources, creates tiers and enrolls members. `pool` is the host’s configured database named `pool`. `control` is the registry database. A session supplies the ordinary [database setting](../../../docs/architecture/configuration.md) and may add a prefix. The registry decides who can sign in. An unscoped call runs with the host’s ordinary choices, so the solution must admit the caller before starting customer work.

Company IDs start at zero. The registry checks the ID when enrolling a company, reserving a resource and resolving a session. A negative ID in a saved membership fails sign-in before it can become a shared storage prefix.

The [exercise](tests/registry.rs) starts with an empty SQLite registry. Two customers share a database. A rename leaves the tables unchanged. A change of plan selects a private file for new sessions. An existing session keeps its earlier choices. The test tries a missing destination, then a registered file on an unavailable volume. Restoring the volume lets the same session retry. Neither failure redirects the write. `resume(company)` resolves current settings for a job authorized by the operator. Moving records and terminating existing sessions are separate operator decisions.

A sign-in may fail. `Registry::development` accepts a supplied name only when the host has enabled the `development` feature and explicitly chosen this constructor. It still checks membership and allocation. The ordinary constructor requires an identity function and never substitutes a development identity.

[Training exercises](../rehearsal/README.md) can run in a customer session or on a personal copy. Neither contributor imports the other in its implementation.
