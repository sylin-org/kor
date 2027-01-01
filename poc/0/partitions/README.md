# One ticket number in two independent partitions

A branch on a ticket can be [ordinary business data](../relational/tests/branches.rs). Ask for `Ticket::query(|t| t.branch == user.branch)` to filter one list. A supervisor can ask about all branches. To transfer the ticket, edit its `branch` and save it.

This deployment experiment separately requires isolation. East and West can each have a ticket with the same ID. Both teams call the attachment `report.pdf`. A shared country catalog stays available to a job with no branch.

The fixture calls these independent partitions branches. The [membership contributor](../branches/README.md) knows which branch a person may work in. The [desk](../desk/src/lib.rs) knows which models need isolation. The ticket author changes nothing. This per-model wiring is a prototype. The [Tenancy design](../../../docs/architecture/tenancy.md) lets a solution supply session choices without changing the application.

## Use the same partition for records and attachments

Enable the `files` feature on `p1-branches` for both records and attachments. The [complete example](tests/files.rs) supplies a SQLite database and a file library.

```rust
use kor::{App, prelude::*};
use kor_data::{Manage, Record};
use p1_branches::with_attachments;
use p1_domain::support::Ticket;
use p1_library::Attachments;
use std::sync::Arc;

let tickets = Arc::new(db.table::<Ticket>()?);
let app = with_attachments::<Ticket>(App::builder(), library)
    .store_shared(tickets.clone())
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

The contributor reads the confirmed account and membership from scope and supplies [Data](../../../pillars/kor-data/README.md#use-the-subjects-scope) with the mapping for this operation. The [library consumer](../library/README.md) uses those same facts to select a directory of names. Each name points to immutable bytes. The file provider sees only an object ID. The host keeps the name index in memory. The example verifies the bytes by ID after reopening the library.

## Choose the database

In this fixture the names East and West identify separate storage partitions. In the [test host](tests/routes.rs), East keeps its SQLite file while West switches from another file to an already populated PostgreSQL database. Both databases have a ticket with the same ID. A host chooses which binding to use when the operation runs.

```rust
use kor_data::{Manage, Placement, Store, Stores};
use p1_branches::branches;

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

Inside the caller's selected partition, the ticket author still writes `Ticket::require(id).await?` and `ticket.save().await?`. The result of a read is a plain `Ticket`. If West switches while someone is editing, saving writes to West’s newly selected database. It creates a missing ticket or replaces a live ticket with the same ID there. The original database stays unchanged. Use `ticket.insert().await?` when the key must be new.

When either store is acceptable, return `Placement::Prefer` instead. An explicit `WEST.scope(work).await??` inside the application then wins for that work. The [choices test](tests/choices.rs) also checks the host default, model default, read-only access and invalid destinations. See the [selection rules](../../../pillars/kor-data/README.md#choose-the-store-for-this-operation).

The [transaction](tests/together.rs) saves two models with ordinary calls to `save`. Two files on the same SQLite adapter still have separate owners. The first write can proceed. A request for the second file fails before it opens. Propagating that error rolls back the first write. Choosing one store lets the caller insert a new agent and update a ticket together. [New drafts](tests/drafts.rs) retain their IDs for correction and retry.

## Open the partition’s recycle bin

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
- [One name](tests/files.rs) resolves to three different objects. Neither a missing account nor a missing membership reaches the file provider.
- [A declared uniqueness rule](tests/unique.rs) covers all branches of one account in this fixture. It includes a business key explicitly marked unique. Ordinary identity stays local to the selected partition.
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
