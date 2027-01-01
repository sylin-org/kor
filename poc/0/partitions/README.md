# One ticket number, two branches

East and West can each have a ticket with the same ID. Both teams call the attachment `report.pdf`. A shared country catalog stays available to a job with no branch.

The [membership contributor](../branches/README.md) knows which branch a person may work in. The [desk](../desk/src/lib.rs) knows which models belong to a branch. Neither has a database or file dependency. The ticket author changes nothing.

## Choose what belongs to a branch

The host installs the declaration once. The [complete example](tests/files.rs) supplies a SQLite database and a file library.

```rust
use kor::{App, prelude::*};
use kor_data::{Manage, Record};
use p1_branches::branches;
use p1_domain::support::Ticket;
use p1_library::{Attach, Attachments};
use std::sync::Arc;

let tickets = Arc::new(db.table::<Ticket>()?);
let app = App::builder()
    .with(branches::<Ticket>())
    .store_shared(tickets.clone())
    .attachments::<Ticket>(library)
    .build()?;

app.scope(tickets.ensure_managed()).await??;
```

The host can verify the schema before anyone signs in. When a request arrives, supply the account and membership established by the application. The [directory](../branches/src/lib.rs) represents an account's approved memberships. Authentication and selection of that directory belong to the host.

```rust
let work = async {
    let ticket = Ticket::require(id).await?;
    let report = Attachments::<Ticket>::read("report.pdf").await?;
    Ok::<_, Box<dyn std::error::Error>>((ticket, report))
};
let (ticket, report) = app.scope(work).with(account).with(membership).await??;
```

[Data](../../../pillars/kor-data/README.md#use-the-subjects-scope) checks the keys on the original read and on a later save. The [library consumer](../library/README.md) resolves the same keys to select an immutable version. The file provider sees only the version. The host keeps the name index in memory. The example verifies the bytes by version after reopening the library.

## Choose the database

Each branch can keep its own store. In the [running host](tests/routes.rs), East keeps its SQLite file while West switches from another file to an already populated PostgreSQL database. Both databases have a ticket with the same ID and revision. A host chooses which binding to use when the operation runs.

```rust
use kor_data::{Manage, Placement, Store, Stores};

const EAST: Store = Store::named("east");
const WEST: Store = Store::named("west");

let east = Arc::new(sqlite.table::<Ticket>()?);
let west = Arc::new(postgres.table::<Ticket>()?);
let tickets = Stores::new()
    .at(EAST, east.clone())
    .at(WEST, west.clone())
    .place(|p| match p.get("branch") {
        Some("East") => Placement::Require(EAST),
        Some("West") => Placement::Require(WEST),
        _ => Placement::Deny,
    });

let app = App::builder()
    .with(branches::<Ticket>())
    .stores(tickets)
    .build()?;
app.scope(east.ensure_managed()).await??;
app.scope(west.ensure_managed()).await??;
```

Inside the caller's established branch, the ticket author still writes `Ticket::require(id).await?` and `ticket.save().await?`. A prior read keeps its source. If West switches while someone is editing, the save refuses and leaves the proposed change available. The host must reconcile or retry on the original binding. A switch never moves the data.

When either store is acceptable, return `Placement::Prefer` instead. An explicit `WEST.scope(work).await??` inside the application then wins for that work. The [choices test](tests/choices.rs) also checks the host default, model default, read-only access and invalid destinations. See the [selection rules](../../../pillars/kor-data/README.md#choose-the-store-for-this-operation).

The [grouped edit](tests/together.rs) saves two models through one transaction. Two files can use the same SQLite adapter and still have separate owners. That split must fail before either opens.

## Open the branch’s recycle bin

Give the same ticket model two independent contributions. The [Archive module](../archive/README.md) has no knowledge of branch membership. Import `p1_archive::*` for the bin and its operations. The order of these two lines makes no difference.

```rust
let app = App::builder()
    .with(branches::<Ticket>())
    .with(archive::<Ticket>())
    .store_shared(tickets.clone())
    .build()?;
```

A writer can call `ticket.archive().await?`. In a scope with `InspectArchive`, ask `Ticket::archived().under(&staff).count().await?`. Including archived records leaves the staff permit and the account and branch intact. Returning a ticket to service takes a separate `Restore` grant.

The [read and write cases](tests/archive.rs) put three tickets ahead of the first visible one. One belongs to another branch, one is archived and one is private. The [staffing cases](tests/archive_capacity.rs) show why visibility cannot answer whether a slot is free. Every live assignment counts. The [queue](../live/tests/archive.rs) follows both lists through a round trip.

[Additional checks](tests/archive_bindings.rs) restrict each statement in a one-key batch, even with repeated IDs. A separate capacity editor honors the child table's retention choice. An owner can verify or change that contract without presenting a branch membership.

[The relationship audit](tests/audit_scope.rs) counts hidden live assignments, excludes archived rows and keeps repeated IDs separate across every scope dimension. [The transfer](tests/managed_handoff.rs) refuses an incomplete inventory, then moves the complete selection between databases. Choosing an archive partition only changes where an operation looks. Archiving a row changes its membership in the current table.

## Change the composition

- [One store](tests/branches.rs) serves East and West concurrently, then repeats East for a different account. The test checks projections, counts, batched reads, nested cancellation, cross-branch edits, missing facts and reopening with and without the contributor.
- [Two writers](tests/staffing.rs) share a staffing rule. The host discovers the desk through the Cargo key `team-kor-desk`. A second host installs the same module explicitly. West cannot borrow an agent or capacity from East.
- [One name](tests/files.rs) resolves to three different immutable versions. Neither a missing account nor a missing membership reaches the file provider.
- [Tenant-wide uniqueness](tests/unique.rs) still applies across branches of that account, including an explicitly unique business key.
- [Conflicting declarations](tests/assembly.rs) stop composition before any work runs.

Run from the repository root.

```sh
cargo test --manifest-path poc/0/Cargo.toml --locked -p p1-partitions
cargo test --manifest-path poc/0/Cargo.toml --locked -p p1-partitions --no-default-features --features sqlite
python -B scripts/check_postgres.py cargo test --manifest-path poc/0/Cargo.toml --locked -p p1-partitions --no-default-features --features postgres
```

The last two commands remove the entire attachment consumer and both Storage crates. Run the [cross-engine switch](../../../docs/plans/delivery.md#m03b-routing-evidence) with both drivers.

```sh
python -B scripts/check_postgres.py cargo test --manifest-path poc/0/Cargo.toml --locked -p p1-partitions --all-features
```
