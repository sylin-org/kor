# KOR-ADR-024 · Rank an authorized selection by meaning

**Accepted direction for exploration, testing and implementation.** Extends [ADR-019](contribution.md), [ADR-020](operations.md), [ADR-021](execution.md) and [ADR-023](observation.md). This revision applies [law eleven](../../VISION.md#low-cognitive-load-in-practice). The [delivery experiment](../study/semantic-search/delivery.md) distinguishes the proposed Rust boundary from the [first implementation](../study/semantic-search/README.md).

## Start with one question

```rust
use search::Similar;

let results = Todo::query(|t| !t.done)
    .similar_to("preparing for a vacation")
    .take(10)
    .await?;
```

The caller supplies a selection, a comparison and a limit. Keep business predicates such as branch in the selection. Data applies the current authority, allocation and partition. Rank **within** that eligible set before limiting. A private nearest neighbor must never displace a public answer. Define ties. Leave `todo.save().await?` alone.

The solution chooses which records and fields may be processed, which model may receive them, acceptable cost, retention, reuse boundaries and freshness. Try an ordinary Rust extension trait over LinqR, typed functions, Scope and existing composition. The [search prototype](../../poc/0/search/README.md) assembles its visible text and engine declarations at build. The source carries the caller’s permit. Require a failed public consumer before changing Core.

## Search contributes rank. Data delivers records.

`.take(10)` means **up to ten**. Rank the eligible candidates observed by the operation. A closer arrival or an edit to a losing candidate does not invalidate the ranking. Neither a full page, automatic refill, repeat inference nor an unchanged candidate set follows from a limit. Require a named consumer before introducing stronger guarantees.

* **Search** owns input preparation, model requirements, comparison, tie breaking and which inputs a score still describes. It can hand off ordered identities and privately retain the corresponding ranking inputs. A key alone cannot establish that a score still applies.
* **Data** owns delivery within the original selection. Honor the binding, retention, sealed restrictions, business predicates and any window. Preserve the supplied order. A missing or newly ineligible record leaves a gap. Never replace the question with an unrestricted key lookup. Appending a restriction after a window can differ from applying it before the window.
* **Each owner** checks the authority it understands. A change of audience, binding or model can invalidate the operation. For current-row delivery, omit a winner whose input changed and use the delivered row for other fields. A provider failure cannot masquerade as an empty page. Before disclosing a diagnostic influenced by protected inputs, establish permission to disclose it or report a safe failure.

The app chooses the model and declares the expression it can receive with `search::text::<Todo>(|t| t.title)`. Ranking orders the selection. A restricted selection therefore requires `ColumnUsage::Sort` for the inputs to that expression. [The contact test](../../poc/0/search/tests/selection.rs) separates a typed read, a masked presentation and a refused rank. A mask alone cannot determine the application’s disclosure policy.

The observation point belongs to the applicable contract. A provider can deliver in one operation when authorized to do so. A separate ranker can request just the winners from Data. Neither strategy inherently needs a second materialization of every eligible record. The [mandates](../plans/semantic-search.md) describe the tests. [R2](../plans/realignment.md#r2-review) ranks a frozen key and text projection. `FindMany::within` reads only winning identities inside the original window. Evaluating the saved projection on each returned row checks the input at delivery. Inference holds no database snapshot open.

## Choose the work the caller allowed

* Start with explicitly approved exact comparison over eligible inputs. No mandatory index, write hook or backfill. An empty selection needs no inference.
* Reuse embeddings only for the same effective input, immutable model version, preparation and permitted audience. Treat text and vectors as sensitive. Keep the association with a particular record separate. Two records can share a computation without sharing permissions. A model of the same dimension can be incompatible.
* A vector adapter can accelerate the same question. Search uses the contributed resource name. The [vector family](../../families/kor-data-vector/src/lib.rs) derives the index name. The adapter validates and qualifies it and manages the connection. Refuse unsupported mappings. Missing points differ from distant ones. Never quietly relax accuracy, freshness, isolation or model access.
* Durable maintenance requires an explicit obligation. Test [reactions](../../pillars/kor-data/src/reaction.rs) and reconciliation. A diagnostic listener can miss a write. Keep external inference outside database locks. Check eligibility and input again before associating a result. Installation alone requests no historical work.

Treat indexes and caches as derived assets with explicit ownership. Removing the contribution from a fresh app should remove its work and dependencies. Existing assets still require an authorized decision about isolation, rebuilding, export, import and disposal. Compare with Media before generalizing any lifecycle mechanism.
