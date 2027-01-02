# Work, outcomes and cleanup

[Founding laws](../../VISION.md#founding-laws) · [Scope and destinations](scope-and-destinations.md) · [Capability graph](capability-graph.md) · [First readings](../study/2026-12-31-blind-api/mismatches.md#modules-and-contributors)

[Data transactions](../../pillars/kor-data/src/transaction.rs) and [temporary partitions](../../pillars/kor-data/src/container.rs) are in progress. This page describes the current source and [transaction examples](../../poc/0/relational/tests/transaction.rs). The [transaction cases](../../poc/0/databases/tests/transaction.rs) exercise rollback and moves on SQLite and PostgreSQL. The stack examples describe a proposed interface.

## Let the operation speak for itself

```rust
let mut order = Order::get(id).require().await?;
order.restock();
order.save().await?;
```

The call expresses the write. In the [Studio example](../../poc/0/studio/README.md) a shop can render proofs without a catalog. Asking to save the original is the point where a missing writer matters.

Resolve the write in the caller's environment. A missing provider, an unavailable destination and an uncertain commit need different answers. Identify the operation, the relevant resource where safe and the cause. After a lost commit reply, preserve the uncertainty and any safe way to reconcile the outcome. Never present a timeout as proof of rollback.

At bootstrap, validate fixed commitments that can already be checked. A host may explicitly require readiness before accepting traffic. An unused path through an ordinary function creates no such obligation. An operation must either fulfill the request or explain what happened.

## A scope can finish work

`with` changes the environment for a block. Leaving the block restores the previous choices on success, failure or cancellation. That is the whole contract. There is no independent outcome to observe and no `with(...).finally(...)` API. Ordinary ownership handles resource cleanup.

The [second interview](../study/2026-12-31-blind-api/second-pass.md#scope-and-destinations) asked where a finalizer would run. A transaction has an outcome to observe, so it owns the handlers below.

## A transaction adds one promise

[ADR-023](observation.md) keeps ordinary sequencing in Rust. `kor_data::atomic` and `kor_data::transaction` both explicitly request the following guarantee. [An independent listener](../../pillars/kor-data/README.md#hear-about-write-outcomes) can receive the terminal decision without changing the business function.

```rust
transaction(async {
    inventory.reserve(items)?;
    inventory.save().await?;
    order.save().await?;
    Ok(())
}).await?;
```

Either both writes commit or neither does. If the order save fails and `?` propagates the error, the transaction attempts rollback and preserves the original error. The caller never has to request that rollback. The transaction covers participating resources. It cannot undo a sent message or restore arbitrary changes to a Rust value. Refuse an operation that cannot join before it affects the other resource.

### One way to ask for one commit

The author chooses `transaction` when several ordinary operations must commit together. An async block can decide what to save next from the result of an earlier read or write. The provider supplies the native transaction. Resolve each request when it runs. If the next write needs another database, refuse before writing there. Propagating the refusal requests rollback of earlier writes. A caller that handles a recoverable refusal can continue with the original database.

[Record saves](../../pillars/kor-data/src/record.rs) borrow a plain value and duplicate its fields at the call. A [managed blob](../../pillars/kor-data/src/blob.rs) can share bytes or a reader. Validation, destination selection and storage wait for execution. A returned value inside the block says nothing about whether the transaction will commit.

Rollback affects participating storage. Your Rust values keep their keys and local edits. Correct and resubmit [drafts](../../poc/0/partitions/tests/drafts.rs) or read again when you need the committed state. A later save takes its destination from the scope where it runs. After a lost commit reply, reconcile the outcome before retrying.

[Moving a record](scope-and-destinations.md#put-this-ticket-in-the-archive) asks for an atomic transfer. The relational family isolates the insert and removal so a caller can handle a failed move and still commit unrelated work without leaving a partial copy.

### A handled error belongs to the application

```rust
if let Err(error) = audit.save().await {
    order.flag_for_review();
    warn!("Audit unavailable: {error}");
}
order.save().await?;
```

An operation can fail while its transaction succeeds. The application decides which errors to handle with ordinary Rust. In this example it can also choose to handle only a specific failure and propagate the others. A handled error never invokes the transaction error handler. If the body succeeds and the transaction remains viable, commit the other changes, run the commit handler and finalize once.

An error propagated out of the body with `?` stops the transaction. Give the error handler a chance to record the cause before rollback. A deliberate rollback follows its own path. A provider that cannot isolate a failed operation must prevent a false success. A savepoint may make recovery possible. Loss of the transaction itself cannot be repaired by catching the error.

An application can choose to stop even when every operation succeeded. It may also have work to do around the outcome.

```rust
let result = transaction(async {
    inventory.reserve(items)?;
    inventory.save().await?;
    if !order.approved() {
        return rollback("Order awaiting approval");
    }
    order.save().await?;
    Ok(())
})
.on_error(|error| report(error))
.on_commit(|| notify_customer())
.on_rollback(|| notify_operator())
.finally(|| release_resources())
.await?;
```

All four handlers are optional. The [example](../../poc/0/relational/tests/transaction.rs) returns `Result<Outcome<T>, kor_data::Error>`. Propagating with `?` leaves the caller with `Outcome::Committed(value)` or `Outcome::RolledBack(reason)`. Use `return rollback(...)` to stop the body deliberately. A caught error has no transaction callback of its own.

```rust
match result {
    Outcome::Committed(()) => show_confirmation(),
    Outcome::RolledBack(reason) => show_reason(&reason),
}
```

| What happened | Observable order with all handlers present |
| --- | --- |
| Work succeeded, including a handled failure, and commit was confirmed | Commit, `on_commit`, `finally` |
| Work returned an error | `on_error`, attempt rollback, `on_rollback` if confirmed, `finally` |
| The author requested rollback | Attempt rollback, `on_rollback` if confirmed, `finally`. The request itself skips `on_error`. |
| Commit failed with a known refusal | `on_error`, attempt rollback, `on_rollback` if confirmed, `finally` |
| Commit acknowledgment was lost | `on_error`, `finally`, return `Error::UnknownCommit`. Neither confirmation handler runs. |
| A synchronous confirmation handler panics | The confirmed database change stands. The panic unwinds through `finally`. |

`on_error` gives the author a chance to record the cause and prepare for rollback. It cannot turn a failed write into a commit. The provider may already have aborted the transaction. The hook cannot depend on a writable connection. A log that must survive rollback needs an independent destination.

Run `on_commit` and `on_rollback` only after the corresponding confirmation. The completed transaction is closed to new work. Preserve the original cause when rollback or cleanup also fails. If rollback cannot be confirmed, report what is known and skip the confirmation callback. Never mask the primary failure with a later one.

### What always means

The current callbacks are synchronous and return `()`. A started transaction calls `finally` once as its last user callback. Dropping an unpolled transaction runs nothing. Dropping an active body closes admission and the SQL worker releases unfinished work. The finalizer does not wait for that worker. A lost acknowledgment or a dropped future after submission cannot prove rollback.

A [failed native rollback](../../pillars/kor-data/src/transaction.rs) retains the original error alongside the rollback error. Callers handle fallible notifications in their own closures. A panic unwinds according to Rust’s normal rules. There is no asynchronous cleanup or callback error aggregation yet. One option for work that must survive process loss is a durable [outbox](../plans/delivery.md#milestone-0--save-a-ticket-and-protect-the-last-slot-m01-to-m07).

A contributor can use those same callbacks for diagnostics or audit. A messaging contributor that promises delivery must arrange durable intent inside the transaction. An `on_commit` callback alone cannot supply that promise.

## Ask the running application

The proposed stack interface would give an operator or another contributor several views over the same inventory.

```text
app.stack.contributors
app.stack.capabilities
app.stack.settings
app.stack.health
```

```text
for contributor in app.stack.contributors {
    println!("{}: {:?}", contributor.name, contributor.health);
}

let has_sqlite = app.stack.contributors
    .query(|c| c.name == "kor-data-sqlite")
    .any()?;

app.stack.contributors
    .watch(|c| c.health == Health::Unhealthy)
    .when(notify_operator);
```

The aim is one inventory with several useful views. As in [existing scope-owned observations](capability-graph.md#who-owns-a-reaction), current matches establish the baseline. Each later transition into the unhealthy set notifies once until the enclosing operation ends. A list, a LinqR query, a watch, the bootstrap logger and an authorized management UI should draw on the same observations. Settings follow the same [redaction rules](open-decisions.md#where-did-this-setting-come-from) as the log. Publishing through REST or MCP is a separate choice.

* **Who participated?** Report each installation. Two installations of the same package can have independent resources and health. Capture available package metadata in its defining crate. Allow an author to override the display name. The local Cargo alias can differ from the package name.
* **What can it do?** Describe declared capabilities and known choices. The contributor owns what it offers and which roles share a resource. Generate routine factory and metadata wiring where possible. Authors should not need to learn the discovery convention to understand an inventory row.
* **How is it doing?** Health belongs to the contributor contract. Supplying evidence is optional. A contributor can have no assessment. Installation, idleness and a successful check are distinct facts. Reading the list never initiates a probe. A monitor may acquire fresh evidence and publish changes. A stack-wide health view projects those observations. Any overall verdict needs an explicit definition of which capabilities this solution needs.
* **What would removal affect?** Explain current dependencies and whether the remaining declared requirements can still be met. Keep the two answers distinct. Ordinary Rust may demand more when it runs. State what inspection cannot establish. A developer need not annotate every function to improve the prediction.

The [current inventory](../../core/kor/src/inventory.rs#L119-L155) is a passive snapshot of module installations. [Prelude's startup report](../../core/kor/src/report.rs) already reuses it. [Contributor roles](../../core/kor/src/roles.rs#L77-L90) already capture package metadata in generated module code. The `stack` sketches and per-contributor health contract describe the target.

## What an author still decides

| Question | Who should have to answer? |
| --- | --- |
| Which optional capability do we want? | The solution owner chooses participation and any meaningful exceptions. Discovery and the inventory handle the routine details. |
| Are these two roles backed by one index? | The contributor knows how to construct and share its index. It should describe the roles once. |
| Which of two listeners is administrative? | The owner names the installations when that distinction matters. A routine call inherits its environment. |
| When does this resource close? | The enclosing scope handles ordinary cleanup. Resource authors describe unusual sharing or asynchronous shutdown when needed. |
| Can we save this order? | Data resolves the actual request in context. An optional readiness check belongs to the host that needs it. |

[The first review](../study/2026-12-31-blind-api/mismatches.md#modules-and-contributors) exposed the cost of making callers understand module factories, repeated binding, deferred choices and leases. Retain explicit controls for authors with those decisions to make. Test the ordinary path without them.
