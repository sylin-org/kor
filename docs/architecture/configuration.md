# KOR-ADR-025 · Configuration is a composable capability

**Decision.** A capability declares the settings it consumes, their meaning and its conventions. A control plane can present an orthogonal representation of that same surface. Its author can offer a dashboard, a registry or a command line. The product and the capability need no knowledge of that representation.

## One choice, several representations

```rust
let tenancy = Module::new()
    .with(DATABASE.from(|a: &Allocation| Some(a.store.clone())))
    .with(prefix(Allocation::prefix));
```

[Data](../../pillars/kor-data/README.md#contribute-a-destination-or-a-name) offers `DATABASE`. A deployment can supply `data.database.store`. The operator can present the same choice as a tier, a customer assignment, or a drop-down of available destinations. The setting identifies a configured resource. Host credentials stay out of session facts. The contributor translates its own representation once when establishing the session.

A job runner could set the same key from a job description. It would need no knowledge of tiers or memberships. Core needs no knowledge of either contributor’s decision process.

An explicit operation address wins. Otherwise Data uses the [effective setting](../../core/kor/README.md#let-a-contributor-supply-a-scoped-value), the model preference, the host default or the adapter convention. Adding a location at runtime leaves an established default alone. The owner can change that default separately or pin the setting. A second uncoordinated supplier at the same level is ambiguous. Combine their choices in the module that knows their meaning.

## Install, use and remove

The [restart exercise](../../poc/0/databases/tests/isolation.rs) runs four processes against the same directory. The [registry](../../poc/0/registry/README.md) exercises the same choices with stored memberships.

| Moment | Effective SQLite file | Why |
| --- | --- | --- |
| TenancyApp starts without configuration | `TenancyApp.sqlite` | The executable supplies the conventional name. |
| Tenancy is available without a configured control plane | `TenancyApp.sqlite` | No contribution applies. |
| Company A signs in | `shared.sqlite` | The session supplies a destination and a table prefix. |
| Company C signs in | `private.sqlite` | The session supplies a different destination and needs no prefix. |
| The session ends or the contributor is removed | `TenancyApp.sqlite` | The enclosing choice remains intact. |
| The owner explicitly chooses `private.sqlite` | `private.sqlite` | The configured file is an ordinary SQLite database. |

A missing contribution leaves the previous choice in place. If the selected destination cannot be opened, report that failure. Reopening the baseline after a failed connection would send a write somewhere else. A refused sign-in never starts product work.

The owner chooses who can open a database. KoR does not write ownership markers or require a second tenancy declaration at the destination. A deployment can enforce access through its infrastructure. A contributor can supply additional checks for a specific operation. Preserve transaction boundaries, native schema validation and declared writer requirements.

Removing a contributor removes its influence on future choices. It never moves, renames or erases records. Existing deployments that used an older physical layout need an explicit transition.
