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

The last two commands remove the entire attachment consumer and both Storage crates. [M0.3b](../../../docs/plans/delivery.md#composition-in-m03) will test selecting different stores within one running host.
