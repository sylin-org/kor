# Tenancy belongs to the solution

[Law nine](../../VISION.md#open-decisions-in-practice) · [Contributor decisions](open-decisions.md#let-a-session-establish-scope) · [Capability graph](capability-graph.md#from-availability-to-an-operation)

**Design target with a focused placement proof.** A solution owner can offer an existing application to several customers without asking its author to change anything. The optional Tenancy contributor integrates the solution's control plane with the environment in which the application runs.

```rust
todo.save().await?;
```

The same application can serve one person, customers on shared infrastructure and a customer with a dedicated deployment. Its Cargo manifest, features, configuration, startup, entities, queries, entry points, jobs and tests stay unchanged. There is no tenant field to declare, membership check to write, tenant argument to pass or provider to select. Every tenancy decision reaches the work through contributions.

The solution host supplies the installed contributors and adapters. Its composition, deployment and resources can differ. A standalone solution needs no registry, tenant identity, tenant column or tenant filter. A solution that requires membership must establish it before admitting the work. A failed sign-in can never produce standalone access.

## Who owns what

| Participant | Responsibility |
| --- | --- |
| Solution owner | Administer available resources, provisioning, tiers, subscriptions, membership, grants and allocations as data. Delegate administration by role. |
| Tenancy contributor | Integrate with that control plane. At sign-in, establish who may act for whom and contribute the effective choices for this session. |
| KoR scope | Carry the environment for the lifetime of the work. Core needs no vocabulary for customers, plans or impersonation. |
| Capability contributors | Apply the choices at the point of use. Data, Storage, Media and AI each own their resource conventions and operations. |
| Baseline application | Express the work. Its author can write and test it without knowing whether the solution offers tenancy. |

### Before the first tenant

The owner signs in to administer the solution even when it has zero customers. Its control plane has its own models and an independently reachable store. The solution host can reach that store before any tenant is known. An owner who also uses the product as an employee enters an ordinary customer session for that work.

| Example key | Meaning | Used by |
| --- | --- | --- |
| `sdp`, `sds` | Solution data provider and storage for the registry | The control plane and Tenancy, outside customer routing |
| `tdp`, `tds` | Tenant data provider and storage for product records | Tenancy resolves the assignment. Data uses the resulting binding. |

These are example names in the owner's model. They impose no configuration format on applications. Reading a membership must never require the very tenant binding that the lookup will establish.

In this example the host knows which provider kinds are installed and which resources it can use or provision. The owner can add another MongoDB destination, offer a choice of eligible providers, allow email self-service on Free or allocate a private deployment. These changes require no customer list in the executable. Provisioning establishes what is available. Sign-in establishes what this session can use.

## A Company A employee signs in

The identity contributor authenticates the employee. Tenancy consults the control plane, verifies membership and, if necessary, accepts a choice among authorized memberships. For this solution the owner chooses the following precedence. Tenancy resolves each setting independently, taking the first defined value.

1. The tenant's own assignment
2. The tier the tenant subscribes to
3. The solution's baseline for tenants

Here is one possible set of owner-defined values. “Inherit” means the owner left the key absent at that level.

| Setting | Solution baseline | Premium tier | Company A | Effective value |
| --- | --- | --- | --- | --- |
| `tdp` | `sqlite` | `mongodb` | Inherit | `mongodb` |
| `tds` | `tenant.sqlite` | `premium.mongodb.com` | `company-a.atlas.mongodb.com` | `company-a.atlas.mongodb.com` |
| `tds-f` | Unset | Unset | `company-a-failover.atlas.mongodb.com` | `company-a-failover.atlas.mongodb.com` |
| `ai.inference.threshold` | 128,000 tokens per 10 minutes | 256,000 tokens per 10 minutes | Inherit | 256,000 tokens per 10 minutes |

A Free customer can inherit the baseline. Another Premium customer without a `tds` assignment inherits `premium.mongodb.com`. Company A's lookup for `tds` ends at Company A. Validate the effective provider, destination and grant together. An incompatible combination needs correction. An existing allocation stays with its owner until a verified transfer.

## Data reads its ordinary settings

The goal is a working application with no configuration when conventions suffice. The current [database example](../../poc/0/databases/tests/transaction.rs) explicitly selects a model and supplies connection and creation settings. A deployment can supply settings in TOML. [Any contributor](open-decisions.md#supply-an-ordinary-setting-in-scope) can supply the same settings for its scope, even when no file exists. Tenancy happens to supply them at sign-in.

The solution can describe Tenancy's contribution in one sentence.

> `TenancyContributor` can override `data.database.provider` and `data.database.connectionString` for the current session.

That declaration belongs to the contributor. It gives the solution owner a way to see which settings may change. The application author writes nothing. At sign-in the contributor supplies the values resolved from the owner's registry. The [bootstrap log](open-decisions.md#where-did-this-setting-come-from) can list possible overrides. The sign-in log can identify the actual source while redacting the connection string.

| Setting Data already understands | What Company A's session supplies |
| --- | --- |
| `data.database.provider` | `mongodb` from Premium's `tdp` |
| `data.database.connectionString` | The connection string for `company-a.atlas.mongodb.com` from Company A's `tds` |

The owner can use these full setting names directly in the registry. The short names above are just shorthand. Data asks which provider to use by default and how to connect. It gets the same answer it would have received from equivalent deployment settings. It never reads a membership, tier, registry record or source label to make that choice.

A supplied value replaces the corresponding deployment value or convention in that scope. An omitted override leaves the ordinary setting alone. Other settings, concurrent sessions and the control plane's own connection stay untouched.

**Inheritance ends when the value is resolved.** Data receives one primary destination. If it becomes unavailable, there is no tier lookup to resume. Only a separately authorized replica such as `tds-f` can participate in failover when the provider supports it. Otherwise the operation reports unavailability.

The session retains the resolved choices. Requests inherit them without querying the registry on every save. Resources can open on demand. Usage counters keep changing, and revocation still stops unauthorized work or delivery. A new session or explicit renewal can resolve changed settings. A transaction stays with its selected owner. An active watch must respect its own binding and current authority. A new save uses the environment where it executes, even if the value came from another session.

## What changes underneath a save

Data asks the same [placement questions](open-decisions.md#resolve-placement-for-each-use) for every operation. Which resource should serve it? What is the repository called? Which fields, keys and restrictions apply? The framework composes the table, collection or index name from the applicable contributions. The family maps the operation to that resource. A MongoDB adapter validates the native name and opens the selected collection without knowing why it was selected.

| Customer allocation | What the contributions change |
| --- | --- |
| Shared database and shared collection or table | Supply the discriminator on writes and restrict reads, changes and deletes. Include the dimension in identity, applicable indexes and constraints. |
| Shared database with a private collection or table | Contribute a name component. Verified exclusive use of that container satisfies this dimension. |
| Private database, possibly on a dedicated server | Select the assigned resource. Verified exclusive ownership permits ordinary names without a redundant tenant column. A dedicated deployment can also constrain ingress and workers. |

A different URL alone establishes no separation. A [business branch](scope-and-destinations.md#a-branch-is-part-of-the-business) can remain an ordinary ticket field in every layout. An optional History contributor can use an archive partition while inheriting the same assignment. Reads, watches, retries and deferred work must respect the same ownership.

The same session can select a shared object store with a restricted path, a private database, an AI allowance and a Media queue. A database assignment decides none of the other three. Each capability consumes its own contributions without interpreting the customer's subscription.

## Other ways to enter the same application

* **Support.** An authorized operator selects Company A in the solution UI. Tenancy establishes a new scope with the real actor, effective identity, target membership and an impersonation flag. The scope limits work to the access granted for that impersonation. The UI can show who is being represented and offer an exit. Audit can preserve both identities. The flag grants no rights. Exiting closes the assumed scope and restores the operator's environment without redirecting outstanding work.
* **Scheduled work.** A runner asks Tenancy for eligible Free customers under its service authority. Each invocation gets its own authorized scope and runs the same ETL routine. Completion or cancellation releases that scope. Concurrent invocations never change a process-wide customer setting.

## The acceptance test is an unchanged application

Freeze the baseline application, including its manifest, settings and tests. Change only solution composition and control-plane data. Run it standalone, serve concurrent customers with different allocations, then run it standalone again on fresh storage. The application diff must be empty. Inspect the resulting stores and operations to prove isolation and the absence of any tenancy work when omitted. Removing a contributor never makes previously scoped records public. Existing data requires an explicit handoff before changing its ownership.

[Prelude settings](../../core/kor/README.md#resolve-a-setting) already work without TOML. Supplying those same settings from sign-in is a design requirement. The keys above illustrate the contract.

The [allocation crate](../../poc/0/allocation/README.md) exercises part of this contract on [SQLite](../../poc/0/databases/tests/resources.rs) and [MongoDB](../../poc/0/document/tests/resources.rs). It starts after membership verification. The solution resolves a store and layout independently, checks the effective assignment and supplies a scoped destination and optional prefix. The host owns the connection details. The same models and saves run without the module. Provisioning a real control plane, changing live credentials and freezing a whole application remain outside that proof.

[SQL placement](../../poc/0/databases/tests/containers.rs) and [document partitions](../../poc/0/document/tests/partitions.rs) exercise explicit choices. The [branch example](../../poc/0/branches/src/lib.rs) still wires requirements per model. [Data](../../pillars/kor-data/src/record.rs) and [Vector](../../families/kor-data-vector/src/lib.rs) retain legacy tenant assumptions that need removal. The [delivery plan](../plans/delivery.md#milestone-5--add-identity-storage-and-optional-integrations) calls for a separate demonstration of control-plane integration and a fully unchanged application.
