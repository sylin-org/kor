# Tenancy belongs to the solution

[Law nine](../../VISION.md#open-decisions-in-practice) · [Contributor decisions](open-decisions.md#let-a-session-establish-scope) · [Capability graph](capability-graph.md#from-availability-to-an-operation)

**Recursive composition in Prelude.** A solution owner can offer an [unchanged checklist](../../poc/0/checklist/README.md) to several customers. The [registry contributor](../../poc/0/registry/README.md) connects an operator’s control plane to the environment in which that application runs.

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

## The contributor as a consumer

In [R3](../plans/realignment.md#r3-review), Tenancy hosts its own small KoR application. `Registry::open` takes a database and an identity function. The contributor manages private models for membership, tiers, companies and allocations. It can share infrastructure by explicit choice. A separate `App` establishes an independent root even when the caller has a partition, a database choice and an open transaction. A local module alone would change visibility within one root.

The contributor decides which layers exist. A cell might narrow an allocation in one deployment. Another owner might have no tiers. The control plane can present [a different view of the same configuration](configuration.md). The prototype resolves an ordinary store name and a prefix. Credentials stay with the host.

The precedent is a development experience. Koan’s [TestAuth module](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Connectors/Web/Auth/Test/Initialization/TestAuthModule.cs#L26-L41) participates in the normal authentication path under a development gate. Its test identities do not provide a durable registry. Koan’s [host-scoped tenant records](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Tenancy/ControlPlane/TenantRecord.cs#L8-L28) demonstrate the separate concern of locating control data.

`Registry::development` exists only with the `development` feature. The host must select it explicitly and enroll identities. The membership and assignment checks are shared. Failure of a configured identity function ends sign-in. Removing the contributor removes the need for a registry.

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

The [SQLite host](../../poc/0/databases/tests/isolation.rs) can run with no configuration. The operator can add destinations while it runs. The [ordinary Data setting](../../poc/0/databases/tests/source.rs) is `data.database.store`. A deployment can set it to `pool`. A contributor can supply `private` for one session. Both values name configured resources.

The earlier `tdp` and `tds` pair illustrates the operator's view. The host binds the chosen provider and connection once under a name. The product receives that name. There is no second connection-string resolver or registry client in Data. The [bootstrap graph](open-decisions.md#where-did-this-setting-come-from) identifies the eligible supplier. An operation reports the effective contributor without exposing credentials.

A supplied value replaces the corresponding deployment value or convention in that scope. An omitted override leaves the ordinary setting alone. Other settings, concurrent sessions and the control plane's own connection stay untouched.

**Inheritance ends when the value is resolved.** Data receives one primary destination. If it becomes unavailable, there is no tier lookup to resume. Only a separately authorized replica such as `tds-f` can participate in failover when the provider supports it. Otherwise the operation reports unavailability.

The session retains the resolved choices. Requests inherit them without querying the registry on every save. Resources can open on demand. Usage counters keep changing, and revocation still stops unauthorized work or delivery. A new session or explicit renewal can resolve changed settings. A transaction stays with its selected owner. An active watch must respect its own binding and current authority. A new save uses the environment where it executes, even if the value came from another session.

## What changes underneath a save

Data asks the same [placement questions](open-decisions.md#resolve-placement-for-each-use) for every operation. Which resource should serve it? What is the repository called? Which fields, keys and restrictions apply? The framework composes the table, collection or index name from the applicable contributions. The family maps the operation to that resource. A MongoDB adapter validates the native name and opens the selected collection without knowing why it was selected.

| Customer allocation | What the contributions change |
| --- | --- |
| Shared database and shared collection or table | Supply the discriminator on writes and restrict reads, changes and deletes. Include the dimension in identity, applicable indexes and constraints. |
| Shared database with a private collection or table | Contribute a name component. Verified exclusive use of that container satisfies this dimension. |
| Private database, possibly on a dedicated server | Supply the assigned resource. The operator can use ordinary names and omit a row discriminator. A dedicated deployment may also change computing resources. |

A different URL alone establishes no separation. A [business branch](scope-and-destinations.md#a-branch-is-part-of-the-business) can remain an ordinary ticket field in every layout. An optional History contributor can use an archive partition while inheriting the same assignment. Reads, watches, retries and deferred work must respect the same ownership.

The same session can select a shared object store with a restricted path, a private database, an AI allowance and a Media queue. A database assignment decides none of the other three. Each capability consumes its own contributions without interpreting the customer's subscription.

## Other ways to enter the same application

* **Support.** An authorized operator selects Company A in the solution UI. Tenancy establishes a new scope with the real actor, effective identity, target membership and an impersonation flag. The scope limits work to the access granted for that impersonation. The UI can show who is being represented and offer an exit. Audit can preserve both identities. The flag grants no rights. Exiting closes the assumed scope and restores the operator's environment without redirecting outstanding work.
* **Scheduled work.** A runner asks Tenancy for eligible Free customers under its service authority. Each invocation gets its own authorized scope and runs the same ETL routine. Completion or cancellation releases that scope. Concurrent invocations never change a process-wide customer setting.

## The acceptance test is an unchanged application

The [checklist](../../poc/0/checklist/README.md) is a separate package. The [registry exercise](../../poc/0/registry/tests/registry.rs) runs its existing reads and saves under two concurrent sessions, after a rename and reassignment, and after reopening the registry. [Training exercises](../../poc/0/rehearsal/README.md) use a separate contributor. The two can run together or independently.

The [restart test](../../poc/0/databases/tests/isolation.rs) reads a note and a print setting from the application file, removes Tenancy, then restores it. The baseline file stays the same. A host explicitly configured to use the private file can still read it. The operator controls access. Removal never migrates data.

[SQLite](../../poc/0/databases/tests/resources.rs) and [MongoDB](../../poc/0/document/tests/resources.rs) consume the same [allocation](../../poc/0/allocation/README.md) after sign-in. The control plane demonstration uses SQLite. External identity services, revocation of existing sessions, migration between locations and live credential rotation remain outside this exercise.
