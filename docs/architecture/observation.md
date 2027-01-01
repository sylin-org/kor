# KOR-ADR-023 · Let contributors express interest in outcomes

**Accepted direction for exploration, testing and implementation.** Extends [ADR-021](execution.md) and [ADR-022](understanding.md). See the [mandates](../plans/observation.md).

## The application expresses the work

The ordinary call remains `place_order(&order, &inventory).await?`. Rust supplies sequencing and propagation. Scope supplies context and owns resources. Successive effects can complete independently. An arbitrary future may depend on the visibility of the preceding write. Grouping work or observing it gives no permission to delay visibility, repeat the body or compensate for it.

Use `atomic(place_order(&order, &inventory)).await?` when the caller requires participating Data effects to commit together. The [first implementation](../study/observation/README.md) exports `kor_data::atomic` as the existing transaction function. Preserve [transaction outcomes](work-and-outcomes.md) including deliberate rollback, refusal to split a transaction and uncertainty after a lost reply. An unrelated external effect never becomes atomic through proximity. No general work wrapper or application call to `observe` is required.

## Who has the facts?

* **The interested contributor** declares what it wants to receive and what it will do. Try an ordinary value or function, assembly and a LinqR question over typed occurrences. Give the consumer only the ability to listen.
* **The decision owner** can explain which applicable input won at the point of resolution. Preserve its origin there. Reusing an identical cached answer does not prove that the same contributor supplied it.
* **The operation owner** reports what it knows. A successful write inside a transaction remains provisional. Only the transaction owner knows the final outcome. A grouped copy can have confirmed groups, unsubmitted inputs and a submitted group with a lost reply. An interruption cannot prove rollback. A resource owner reports its own changes in availability.
* **The information owner** limits the audience and payload before delivery. A listener's scope controls its lifetime and callback context. It cannot by itself isolate a shared source. Never require a consumer to remember an authorization predicate. Keep credentials, private values and hidden routes out of public evidence.

## Report implications where they become true

At bootstrap describe visible declarations, origins, fixed decisions and possible overrides. The launcher can print a report before activation. At login report changes to applicable decisions and interests once, in the authorized context. Distinguish concurrent sessions. At execution distinguish eligibility, confirmed effects and uncertainty. Preserve enough identity to connect related facts without presenting host-local installation numbers as durable identifiers. Don't open a store, run the operation twice or enumerate every model just to explain a choice.

Observation is optional. Missing, full, revoked or failing diagnostic listeners must not turn a confirmed change into a failed save. Make gaps visible to the observer's owner. A required audit record or guaranteed recovery obligation needs real participation with an explicit failure contract. An in-memory listener cannot promise durable delivery.

Start with existing composition, [Events](../../core/kor/src/watch/events.rs), [Scope](../../core/kor/src/scope.rs) and [startup reporting](../../core/kor/src/report.rs). Demonstrate the unmet author need before extending Core. Avoid a universal event schema, automatic history of every call or a mandatory observation dependency.
