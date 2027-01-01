# Can you predict when this runs?

[Original review](README.md) · [Design captured before the test](../../architecture/work-and-outcomes.md) · [Snippets and prompts](second-pass-snippets.md)

**The readers understood the transaction. They placed the log on the wrong side of rollback.** All six readers shown `on_error` predicted rollback first. All three shown `before_rollback_on_error` predicted logging first. Several qualified their guesses. Treat this as a reason to make timing visible if the developer needs it.

## What we tested

Eighteen fresh agent sessions from the same model family read the [snippets](second-pass-snippets.md) without tools, implementation, design notes, conversation history or access to other answers. Letters on this page identify the second review only. Twelve readers saw sketches from the discussion. Six saw a revised transaction, including a group differing by one method name. Follow-up answers are marked separately.

These are the 31 December 2026 follow-up interviews. The question was how much the reader could predict without learning KoR. These are qualitative observations. Shared model training can produce nearly identical replies. The sketches were never compiled, and agreement between agents does not establish human preference or runtime behavior.

## Transaction timing

| Readers | What they saw | First prediction for a failed write | What the design asks for |
| --- | --- | --- | --- |
| A, B, C | Original block with `on_error` | All three put rollback before logging. A and B questioned the callback order. C wanted the database settled first. | Record the failure before attempting rollback. |
| J, K, L | `async` block, named outcome and `before_rollback_on_error` | All three put logging before rollback and operator notification after rollback. | Same as predicted. |
| P, Q, R | Identical to J–L except for `on_error` | All three returned to rollback first. Q explicitly questioned the timing. | Same as A–C. |

The last two groups got the same question. Their contrast matters more than comparing the original block with a revision that also changed the Rust syntax. None of the reviewers saw both spellings on their first pass.

**What came through.** All nine read the operation as one transaction. They placed customer notification after commit, skipped the order save on deliberate rollback and put finalization last. Their first descriptions generally treated approval as a business decision. They did not reliably know what the caller received. A common distinction was that database rollback does not promise to undo an external reservation or an in-memory edit.

**What did not.** All five readers who saw bare `transaction({ … })` blocks in the order examples (A–E) questioned when the block runs or where `?` and `return` exit. Those are real Rust concerns. Changing the order of the chained methods cannot defer evaluation of an ordinary function argument. J–L and P–R saw an `async` block and none raised that objection.

**After clarification.** A and B independently proposed `before_rollback_on_error`. C preferred `on_error_before_rollback`. All three wanted `.await?` to yield a distinguishable business outcome for a deliberate rollback. A and B pointed out that a trailing semicolon discards the decision and suggested a must-use result.

### What each reader would protect

| Reader | Most useful caution or proposal |
| --- | --- |
| A | A returned error can escape the surrounding Rust function before registration. Make the body boundary visible. |
| B | Give the rollback handler a reason. Never announce an undo on an uncertain commit. |
| C | An error callback normally reads as a report on settled work. Keep the early return and give it an `async` boundary. |
| J | An explicit reason suggests a business outcome, but could still mean `Err`. Make the two successful outcomes visible. |
| K | Do not let failed customer notification imply that a committed order was undone. |
| L | Give the operator the cause of rollback. Consider `after_commit` and `after_rollback`. |
| P | A generic failure after sending the order could prompt an expensive retry. |
| Q | Consider symmetric `commit(value)` and `rollback(reason)` when the choice is material. |
| R | Show what reaches the caller with `Committed(value)` and `RolledBack(reason)`. |

**Design judgment.** Keep the short transaction for ordinary use. Reserve an explicit timing word for preparation that truly has to precede a rollback attempt. The longer name resolved the measured ambiguity, but the trial does not settle its spelling. A callback that runs on any error, including a lost commit reply, has a different job. A pre-rollback hook would never run just because the outcome is unknown.

For deliberate rollback, show one call site where the application actually handles the reason. Test whether an explicit outcome can be required only when the author asks for that choice. A committed order with failed notification must remain distinguishable from a failed order. The [lifecycle design](../../architecture/work-and-outcomes.md#a-transaction-adds-one-promise) is the reference. These suggestions leave the Rust types open.

## Scope and destinations

| Readers | First prediction | Where they hesitated | Their suggestions |
| --- | --- | --- | --- |
| D, E | The two saves commit together. `with` selects the archive temporarily. `finally` runs on success and error. | Both expected an unfinished transaction to roll back on cancellation, but were unsure whether cleanup still ran and where a save inside cleanup would go. E also asked which error survives. | D preferred an `async` block. E preferred a closure. Both kept `finally`. |
| H, I | A failed save leaves local changes visible. A move archives the ticket and leaves no partial move. Repeating the same move should do no harm. | Does restocking an order also change inventory? Could retrying credit it twice? | H suggested `archive()` for a fixed domain destination. I wanted a discoverable partition name. Both kept the save and move verbs. |
| M, N | Both correctly predicted the rename, closed copy in cold storage and removal from the original partition, with one commit. | Both worried that saving would either update the original or rebind the object and delete the archive. | M suggested `copy_to` for the inner save. N independently proposed `move_to`. Both wanted a refusal before effects when atomicity is unavailable. |

**After clarification.** D and E were told that the scope owns work and finalizes on cancellation. Asked where a cleanup save should land, both chose the archive. Neither was told which partition to pick.

**Recommendation at the time.** Keep `finally` available for ordinary scopes. Test the rule “finish cleanup before restoring the enclosing environment.” Preserve the distinction between a still-visible partition and a transaction that has already ended. Cancellation after submission can leave an unknown outcome. No callback should invent a rollback.

**Later decision.** The [scope design](../../architecture/work-and-outcomes.md#a-scope-can-finish-work) dropped this recommendation. Leaving `with` restores the enclosing choices. Outcome handlers belong to the transaction.

The two readers shown `move_to` directly predicted a harmless repeat. The two shown the composed version hesitated about which copy would disappear. This supports the direct verb. The interviews cannot establish the correct behavior for every possible destination collision. A repeated move to one's own address and a conflicting record at another address are separate cases. See [source and destination](../../architecture/scope-and-destinations.md#where-the-ticket-came-from-and-where-it-goes).

The restocking objection concerns what the domain method changes. Adding a second declaration of a writer would leave that question unanswered. A one-record save example should choose an edit with just one plausible owner.

## Contributor health and the stack

F, G and O all read `app.stack` as an inventory of the running application. All three recognized the SQLite presence check, interpreted the watch as a transition into an unhealthy state and questioned both initial delivery and listener lifetime. All three wanted borrowing to be evident when iterating. They questioned a fallible local presence check. The sample discarded the answer, which distracted F and G.

| Reader | Specific feedback |
| --- | --- |
| F | Are settings effective values or declarations? What does the callback receive? Consider `exists` to avoid confusing the terminal with Rust's `Iterator::any`. |
| G | A second failure after recovery should trigger a new notification. Try borrowed iteration and a plain `any(predicate)` for a local lookup. |
| O | Does a prolonged unhealthy state trigger repeatedly? Reserve `query` for work whose execution differs from an in-memory check. |

**After clarification.** All three suggested making the owning operation the receiver and naming the transition `on_enter`. They had just been told who owns the observation. That information influenced the suggestions.

**Design judgment.** Keep health on each installation and the stack as a view. Requiring the caller to pass an operation again would reintroduce the very lifetime machinery [scope-owned reactions](../../architecture/capability-graph.md#who-owns-a-reaction) already hide. First show the watch in a real enclosing scope, with this one sentence.

> Existing matches stay quiet. Notify once whenever a contributor becomes unhealthy, until the enclosing operation ends.

A user who wants the current unhealthy list needs a query. A user who wants future entries needs a watch. A user who needs both must not miss a transition between the two. Use the existing observation contract when assessing that combined case.

## What to put in front of the next reader

1. Ask the reader to use the result of a deliberate rollback. Can they distinguish a rejected order from a failed save and a committed order with a failed notification?
2. Put an actual save inside `finally` on a nested partition. Ask where it lands, which transaction it can use and what still runs when the awaiting task is cancelled.
3. Show a watch inside a real service operation with one contributor already unhealthy. Ask what happens now, on recovery, on the next failure and when the operation exits.

Keep the timing and lifetime predictions separate from vocabulary preferences. A good reading can still accompany a poor implementation suggestion.

## Reading the implemented calls

One fresh reader saw the handled audit failure, order save, explicit rollback, archive move and four transaction callbacks together. They also read `with(partition("cold"), ticket.save()).await?` followed by a second save.

They predicted that a failed audit could flag the order, that declining approval would roll back the order, and that the second save would use the original partition. They asked whether recovery really worked and what the caller would receive for a deliberate rollback. Those questions now have [executable answers](../../../poc/0/relational/tests/transaction.rs). A recoverable failure can be handled locally. An explicit rollback skips `on_error` and returns `Outcome::RolledBack(reason)` through `?`. The [native abort case](../../../poc/0/relational/tests/transaction_limits.rs) tests the limit of recovery.

This was one reading. It supports keeping the ordinary Rust branch and showing the outcome in the guide. It does not establish that all readers will predict callback order.
