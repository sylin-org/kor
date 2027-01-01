# PoC 0 / P1 branches

For a ticket that can move between branches, [store a branch field](../relational/tests/branches.rs). The signed-in user can ask for `Ticket::query(|t| t.branch == user.branch)`. That example has no dependency on this crate.

This experiment tests a stronger requirement. East and West keep independent records, even for identical ticket IDs. Sam works at both branches. Jo works only at West. The two branches share a catalog.

```rust
use kor::{App, Scope};
use p1_branches::{Account, Directory, Membership};

let app = App::builder().build()?;

let directory = Directory::new([("Sam", "East"), ("Sam", "West"), ("Jo", "West")]);
assert!(directory.membership("Jo", "East").is_none());
let east = directory.membership("Sam", "East").unwrap();
let account = Account("Co-op".into());
let work = async {
    assert_eq!(Scope::get::<Account>().unwrap().0, "Co-op");
    assert!(Scope::get::<Membership>().is_ok());
};
# let request = async {
app.scope(work).with(account).with(east).await?;
# Ok::<_, kor::ScopeError>(())
# };
# use std::task::{Context, Poll, Waker};
# let mut cx = Context::from_waker(Waker::noop());
# assert!(matches!(std::pin::pin!(request).poll(&mut cx), Poll::Ready(Ok(()))));
# Ok::<_, kor::CompositionError>(())
```

The caller confirms the account and uses that account's directory to check the person and requested branch. A membership carries the confirmed branch into the operation. The host supplies the account separately.

The [contributor](src/lib.rs) supplies two Data discriminators through `branches::<T>()`. The [desk](../desk/src/lib.rs) chooses which models to isolate. Each operation resolves its confirmed account and membership before it can read or write a record. The shared catalog can omit both. This per-model experiment does not implement the optional [Tenancy contributor](../../../docs/architecture/tenancy.md) that would resolve session choices from the solution owner’s control plane.

Enable `files` to use [`with_attachments::<T>(app, library)`](../partitions/tests/files.rs). It installs the Data mapping and uses the same two functions to select an attachment directory. With the feature off, the contributor needs neither Storage nor an attachment library. Both forms leave the choice of provider to the host.
