# Revision 7 findings · One edit, three different answers

A worker is writing a reply to ticket 43. The customer corrects only the private description. The correction must survive the next edit, the outdated reply must fail, and the supervisor's queue should stay quiet. Which single comparison would answer all three questions?

[Revision 7 decisions](kor-revision-7-record.md#6-revision-7-decision-ledger) · [Specialist review](kor-revision-6-review.md) · [Prior decisions](kor-revision-6-record.md) · [Next review](kor-revision-7-review-prompt.md)

## What the fifth law asks us to separate

| Question after the correction | Authoritative evidence | Expected result |
| --- | --- | --- |
| Is the worker still editing the version it read? | The committed record and its scoped revision | No. The old observation is stale. |
| Did the ticket enter the urgent queue? | The predicate over the original and final queryable values | No. Membership never changed. |
| Has the supervisor's answer changed? | Current authority and the permitted `AttentionItem` before and after | No. The ID, subject and priority are unchanged. |
| Can a subsequent priority edit discard the correction? | A complete load or a storage mechanism proven to preserve the protected value | No. Reload the authorized content and compare it with the correction. |

This proves the decisions differ. It leaves the number of data structures open. A basic Todo might use the same value for storage and querying. A protected Ticket needs a way to preserve information that general queries cannot extract. A permit can change while every stored byte stays the same. Treat the permitted result as a decision for this operation and recipient.

## What changed since Revision 6

| Area | Decision | Evidence still needed |
| --- | --- | --- |
| Construction, ADRs 007 and 012 | Adopt `new!` for fresh conventional identities. Keep explicit IDs and business keys as ordinary literals. | The allocator must issue distinct IDs and replay the same sequence on retry. |
| Reads, ADRs 002, 004 and 005 | Complete, identity-preserving managed reads carry `Tracked<T>`. Projections remain plain. Pursue a native LinqR execution family. | Real provider hydration, pagination and watches. |
| Relationships, ADRs 008 and 010 | Verify live, scoped parents at commit. Restrict removal by default for live enforced links. | A parent-only writer against the same database must enforce the same contract or refuse. |
| Policies, ADR 009 | Bind concrete checks and merge registered contributions, independently of endpoint discovery. Retire the blanket empty fallback upstream. | No omitted checks across modules, crates and partial registrations. |
| Privacy, ADRs 003, 014, 015 and 016 | Keep protected values out of general scalar access. A private change still advances the revision. A hidden conflict returns `Unavailable`. | Exercise the full read, edit, save, reload and delivery cycle. |
| Index advice, ADR 017 | Report candidate indexes from the real bound workload. Verify their use separately. | Check the provider plan against the actual emitted predicates. |

## Construction

The specialist's [first-save argument](kor-revision-6-review.md#1-the-first-save-and-construction-syntax-kor-adr-001-kor-adr-007-kor-adr-012) convinced us that repeating an ID initializer distributes framework work across applications. Restricting the helper to fresh IDs removes the need to parse arbitrary struct expressions.

```rust
// Stand-in for the generated key and the shared allocator. No replay in this probe.
mod domain {
    pub struct TodoId(pub u128);
    pub struct Todo { pub id: TodoId, pub title: String, pub done: bool }
}
fn next_id() -> domain::TodoId { domain::TodoId(7) }

macro_rules! new {
    ($($ty:ident)::+ { $($field:ident $(: $value:expr)?),* $(,)? }) => {
        $($ty)::+ { id: $crate::next_id(), $($field $(: $value)?),* }
    }
}

fn main() {
    use domain::Todo;
    let title = String::from("Trial");
    let _ = new!(domain::Todo { title, done: false });
    let _ = new!(Todo { title: "Hello".into(), done: false });
}
```

Rust 1.89.0 and 1.100.1 accepted shorthand and module-qualified paths. Adding required `priority: u8` triggered `E0063`. Supplying `id` again produced `E0062`. A `..base` update did not match. The fixed ID above isolates syntax. The real helper must accept only eligible generated keys and call the same frame-aware allocator as the generated constructor. See M0 case 25.

## Tracked results

The [prior example](kor-revision-6-record.md#what-the-application-example-covered) left the result of `.all()` unspecified. If it yields plain entities, a subsequent save tries to create an existing row. Returning observed entities fixes the ordinary edit loop. It also requires a reliable way to identify complete results.

In LinqR 0.4.0 at `50987378`, [`AsyncExecutor`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/query/source.rs#L573) fetches the chosen `Out`. The [standard adapter](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec/adapter.rs#L277) fixes the result to `Vec<Out>`. A Rust 1.89.0 probe assigning that output to `Vec<Tracked<Todo>>` failed with `E0308`. The same assignment to `Vec<Todo>` compiled.

A custom [`Answer` family](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec.rs#L213) follows the [stream adapter's precedent](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-stream/src/fold.rs#L227). This is a compile-only reproduction. Empty results isolate dispatch. No data, authorization or stamps are read.

```rust
use linqr::{exec::{AllOp, Answer, FirstOp}, prelude::*};
use std::{future::{ready, Ready}, marker::PhantomData};

#[derive(Queryable)]
struct Todo { id: u64, done: bool }
struct Tracked<T>(T, u64);
struct Data<T>(PhantomData<T>);
struct Managed;

impl<T: Queryable> LinqSource for Data<T> {
    type Entity = T;
    type Family = Managed;
}

impl<T: Queryable> Answer<Data<T>, Question<T, AllOp<T, WholeRow>>, Managed> for () {
    type Output = Ready<Result<Vec<Tracked<T>>, ()>>;
    fn answer(self, _: Data<T>, _: Question<T, AllOp<T, WholeRow>>) -> Self::Output {
        ready(Ok(vec![]))
    }
}

impl<T: Queryable, U> Answer<Data<T>, Question<T, AllOp<U, Projected>>, Managed> for () {
    type Output = Ready<Result<Vec<U>, ()>>;
    fn answer(self, _: Data<T>, _: Question<T, AllOp<U, Projected>>) -> Self::Output {
        ready(Ok(vec![]))
    }
}

impl<T: Queryable> Answer<Data<T>, Question<T, FirstOp<T, WholeRow>>, Managed> for () {
    type Output = Ready<Result<Option<Tracked<T>>, ()>>;
    fn answer(self, _: Data<T>, _: Question<T, FirstOp<T, WholeRow>>) -> Self::Output {
        ready(Ok(None))
    }
}

fn source() -> Data<Todo> { Data(PhantomData) }

async fn result_types() -> Result<(), ()> {
    let _: Vec<Tracked<Todo>> = source().query(|t| !t.done).all().await?;
    let _: Option<Tracked<Todo>> = source().query(|t| !t.done).first().await?;
    let _: Option<Tracked<Todo>> = source().query(|t| !t.done).find(1u64).await?;
    let _: Vec<u64> = source().query(|t| !t.done).select(|t| t.id).all().await?;
    let _: Vec<Todo> = source().query(|t| !t.done).distinct().all().await?;
    Ok(())
}

fn main() {
    fn same_type<T>(_: T, _: T) {}
    let whole = Todo::plan().seek_after(None, 5);
    let distinct = source().query(|t| !t.done).distinct().plan().seek_after(None, 5);
    same_type(whole, distinct);
}
```

The final call deliberately compiles. [`.distinct()`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/query/source.rs#L511) can retain the output type while switching to projected mode. [`SeekOp<Out>`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/exec.rs#L378) loses that distinction at the type level. Determine whether preserving the mode at the terminal is the smallest upstream fix. Do not infer editability from `Out` or an ID column. The dispatch hook is public but hidden from the generated docs. Check stability before depending on it.

## Protected storage and private edits

The [specialist](kor-revision-6-review.md#4-plaintext-access-and-sealed-storage-for-piit-kor-adr-003-m0-case-16) reports a SQLite round trip using a private companion row. A full managed read still needs to prove the following properties.

- [Skipped fields](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr-macros/src/derive/struct_derive.rs#L219) are initialized during both decoding and duplication. In the tested declaration, `Pii<String>` without a default failed with `E0277`. Filling in an empty string would let an unrelated save erase data. Test every path that copies or reconstructs a value.
- The [SQLite catalog](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/adapters/linqr-sqlite/src/catalog.rs#L125) validates the mapping. Show how the public plan reaches the right physical columns. A generated private name alone cannot restrict downstream callbacks or decoders. Identify which code receives plaintext and how the capability stays there.
- [`Delta::matching`](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/ir/plan.rs#L177) compares queryable fields. A protected-only edit can be invisible to that comparison. Keep the store's revision check independent from queue membership and the subscriber's selection.
- Gate conflict diagnostics through the current read permit. A previously authorized handle supplies no continuing right to inspect a hidden record. Test revocation while a watch and a reaction are active.

## Relationships and binding

The [specialist's join probes](kor-revision-6-review.md#2-one-key-spelling-and-cross-crate-inverse-joins-kor-adr-007-kor-adr-008) report that optional joins, left joins, semi-joins and anti-joins worked on vectors and managed SQLite with `is_some_and`. Use the parent's proxy key for names such as `Country.code`. The evidence covers those operations. It does not establish that every nullable qualification or composite key works.

A link to a shared catalog, a tenant-owned department and historical attribution can have different obligations. Validate the target's scope and the role's lifecycle against the final transaction state. A writer that registered only the parent might see an empty inverse list while another application owns live child rows. A parent lock alone cannot supply a missing dependency.

Retiring the [blanket policy fallback](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/policy.rs#L192) is an upstream design decision. The [existing policy combiner](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/core/linqr/src/policy.rs#L320) can detect duplicate declarations. In a separate compiler check, an inherent `impl <domain::Ticket as HasProxy>::Proxy` failed with `E0118` on both compilers. The concrete path `impl domain::TicketProxy` compiled. Neither spelling adds inherent methods to another crate's type. Compose cross-crate contributions through explicit modules.

## Index advice

The [advisor](https://github.com/sylin-org/LinqR/blob/50987378027fc9f9a2c9c3369c6a391656bdfc83/storage/linqr-store/src/sql/advisor.rs#L369) suggests DDL without connecting to the database. The specialist's Boolean example motivated a separate SQLite 3.53.1 in-memory check with a triage ticket and a resolved ticket, both priority 9. With tenant and deletion filters held constant, `assigned = 0` selected both. `stage = 'Triage'` selected only the first. The planner used the Boolean partial index for the first predicate and scanned for the second until a matching stage index existed.

This was a small SQL experiment, independent of KoR's eventual physical layout. [Provider case 26](../../plans/delivery.md#case-26-index-advice) requires checking actual generated SQL, representative data and planner evidence. A recommendation never applies a migration.

## Next proof

Start with [M0 cases 22–25](../../plans/delivery.md#m0-acceptance-cases) and the [independent review brief](kor-revision-7-review-prompt.md). The central question is how much existing Rust, LinqR and storage machinery can supply those guarantees while the application still declares one Ticket.
