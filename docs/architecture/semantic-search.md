# KOR-ADR-024 · Rank an authorized selection by meaning

**Accepted direction for exploration, testing and implementation.** Extends [ADR-019](contribution.md), [ADR-020](operations.md), [ADR-021](execution.md) and [ADR-023](observation.md). See the [mandates](../plans/semantic-search.md).

## Start with one question

```rust
use search::Similar;

let results = Todo::query(|t| !t.done)
    .similar_to("preparing for a vacation")
    .take(10)
    .await?;
```

The caller supplies a selection, a comparison and a limit. Keep business predicates such as branch in the selection. Data applies the current authority, allocation and partition. Rank **within** that eligible set before limiting. A private nearest neighbor must never displace a public answer. Define ties. Leave `todo.save().await?` alone.

The solution chooses which records and fields may be processed, which model may receive them, acceptable cost, retention, reuse boundaries and freshness. The search contributor owns text preparation, embedding requirements, comparison and delivery. Try an ordinary Rust extension trait over LinqR, typed functions, Scope and existing composition. A single binding needs no collection step. Try `assemble` and `context_from` for multiple inputs that need a joint decision. Require a failed public consumer before changing Core.

## Recheck the answer

An authorized read can become stale while inference runs. Reopening by unrestricted key loses the selection. Reapply the original restrictions and current authority before exposing any row, identifier, distance, count or diagnostic. Return fresh values. Discard work on a changed binding. If input or membership changed, establish the promised ranking again or report that it could not be confirmed. Define the point of observation. A second read alone cannot promise a transaction spanning an external call.

## Choose the work the caller allowed

* Start with explicitly approved exact comparison over eligible inputs. No mandatory index, write hook or backfill. An empty selection needs no inference.
* Reuse embeddings only for the same effective input, immutable model version, preparation and permitted audience. Treat text and vectors as sensitive. Keep the association with a particular record separate. Two records can share a computation without sharing permissions. A model of the same dimension can be incompatible.
* A vector adapter can accelerate the same question. Resolve placement from applicable resource contributions, with native naming and connection details owned by the adapter. Refuse unsupported mappings. Missing points differ from distant ones. Never quietly relax accuracy, freshness, isolation or model access.
* Durable maintenance requires an explicit obligation. Test [reactions](../../pillars/kor-data/src/reaction.rs) and reconciliation. A diagnostic listener can miss a write. Keep external inference outside database locks. Check eligibility and input again before associating a result. Installation alone requests no historical work.

Treat indexes and caches as derived assets with explicit ownership. Removing the contribution from a fresh app should remove its work and dependencies. Existing assets still require an authorized decision about isolation, rebuilding, export, import and disposal. Compare with Media before generalizing any lifecycle mechanism.
