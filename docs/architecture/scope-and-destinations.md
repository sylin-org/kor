# What belongs in scope?

[Founding laws](../../VISION.md#founding-laws) · [Contributor decisions](open-decisions.md) · [Blind review](../study/2026-12-31-blind-api/mismatches.md#application-and-host)

**Adopted direction.** Scope carries the environment for the executing operation. Each capability resolves its own defaults and applicable contributions there. The examples describe work in progress. Check the implementation and its tests before relying on a provider.

The [next operation experiments](../plans/operations.md) apply [KOR-ADR-020](operations.md) to individual reads and writes. The block examples below establish the behavior an operation-local choice should preserve.

## A branch is part of the business

An agent asks for tickets in their area. East and West are values of a business property. In the [branch example](../../poc/0/relational/tests/branches.rs), a ticket has a `branch` field.

```rust
Ticket::query(|t| t.branch == user.branch)
```

Changing ticket 42 from East to West edits one ticket. It leaves the East answer and joins the West answer. A supervisor can ask about both. Whether the supervisor may see those answers is a separate application decision.

In a different application, the owner might choose **independent partitions**. Now ticket 42 in East and ticket 42 in West can represent two different tickets. An operation addresses the key in the partition where it runs. Filtering a shared table by a business field alone gives no such guarantee.

A solution can add [Tenancy](tenancy.md) to either application. At sign-in it can establish an environment for each company, including companies that both call an area East. Data and Storage each consume the decisions that apply to them. The application can use a fact like country to calculate tax while another contributor uses the same fact to choose an AI endpoint.

## Retire the per-model key mechanism

Core carries [ordinary facts](../../core/kor/README.md#run-work-in-context) and owns their lifetime. A nested operation inherits its environment and can change a choice for its duration. There is no per-model key registry in Core. A field called `branch` implies no storage layout, identity or grant.

The earlier [Branches experiment](../../poc/0/branches/src/lib.rs) requested separation by confirmed account and membership. The same two functions supplied [Data discriminators](../../pillars/kor-data/src/container.rs) and selected a [directory of attachment names](../../poc/0/partitions/tests/files.rs). When that contributor is omitted, [existing tables](../../poc/0/partitions/tests/branches.rs) must stay isolated. Restoring an authorized mapping can make them accessible again.

## Put this ticket in the archive

A [record read](../../pillars/kor-data/src/record.rs) returns a plain entity. To keep a copy in an archive partition, execute a save there.

```rust
let ticket = Ticket::get(id).require().await?;
with(partition("archive"), async {
    ticket.save().await?;
    Ok(())
}).await?;
```

The value supplies the fields and key. The executing scope supplies the destination. The archive can already contain a different ticket under that key. `.save()` creates or replaces the live value there, subject to the destination's rules. Use `.insert()` for a strict copy that fails on a collision. Neither request removes the source.

To transfer the ticket, [ask for a move](../../poc/0/databases/tests/transaction.rs) from the current partition.

```rust
let moved = ticket.move_to(partition("archive")).await?;
```

The move requests one atomic operation. The current implementation looks up the source by key in the executing scope, inserts the proposed value at the destination and removes the source. An existing destination key prevents the move. A failed removal must leave no partial copy, even when the application handles that failure inside a larger [transaction](work-and-outcomes.md#a-transaction-adds-one-promise). Selecting the same address leaves storage unchanged.

The [current transfer path](../../pillars/kor-data/src/record.rs) requires a change of partition path within one configured database. The [relational implementation](../../families/kor-data-relational/src/write.rs) has additional limits, including retained records. A partition called `archive` supplies a name. Retention needs a separate decision.

### Where the ticket came from and where it goes

| Request | Effect |
| --- | --- |
| Save after reading ticket 42 in East and entering an independent West partition | Write the proposed value under West's key 42. East stays unchanged. |
| Read an archived copy, leave that scope and call `.upsert()` | Same behavior as `.save()` in the restored scope. The archived copy remains. |
| Move to the archive | Transfer from the current partition as one operation. The returned value is still a plain ticket. A later save uses the scope where that save executes. |
| Reject an edit if someone else changed the ticket | The application or a contributor must choose a condition and arrange enforcement at the writer. A GUIDv7 `last_updated` field could supply the value to compare. No conditional write API has been chosen. |

[Temporary selection](../../pillars/kor-data/src/container.rs) preserves an enclosing transaction and restores the previous choice on success, failure or cancellation. A change of destination confers no permission. A save carries no hidden source address or concurrency check.

## Review the experience first

Give a fresh reader the task before showing the API. Ask what they would write, what the proposed expression does and what feels odd. Treat a wrong prediction as evidence about comprehension. Evaluate the proposed alternative separately.

The developer who wants a move should never have to discover the recipe for one. The framework author should be able to build that verb from existing capabilities. Both are deliverables. A smaller implementation earns its place when it preserves that experience.
