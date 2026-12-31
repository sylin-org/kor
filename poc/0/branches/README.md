# PoC 0 / P1 branches

Sam works at East and West. Jo works only at West. Each branch keeps its own tickets. The two branches share a catalog.

```rust
use kor::{App, Scope};
use p1_branches::{Account, Directory, Membership, branches, by_tenant};

struct Ticket;
struct Catalog;

let app = App::builder()
    .with(branches::<Ticket>())
    .with(by_tenant::<Catalog>())
    .build()?;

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

The [contributor](src/lib.rs) exports two typed declarations through KoR. Each consumer decides how to use those keys for its subject. No ticket or catalog type appears in the contributor.
