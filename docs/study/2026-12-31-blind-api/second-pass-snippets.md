# Second blind review materials

[Predictions and feedback](second-pass.md) · [Original method](readings.md#how-to-run-the-test-again)

Each letter identifies a new agent session, isolated from the design discussion. Give a reader only the prompt and blocks assigned to their group. No tools, files, repository or external context. Collect first impressions before disclosing intent. Group headings and comparisons below are for the coordinator.

The code blocks reproduce the stimuli. The inventory example shows the original discarded query result. The [architecture page](../../architecture/work-and-outcomes.md#ask-the-running-application) now names that result. The shared instructions below consolidate small differences in wording and length limits. The two revised groups saw identical prompts except for the reader label. The replies in the report are summaries.

> You're a fresh Rust developer encountering a new meta-framework. Assume you don't need to learn anything new about the framework, and your code should read as a direct expression of your intent (think Active Record). Treat the syntax as a sketch. Give your first reading before suggestions. Point to the expression that led you there. What do you think happens? Where did you hesitate? Is anything odd? As the architect, what would you change, if anything, and what would you leave alone?

## A, B, C

Ask what happens in order for the different paths and what changes if one step fails.

```text
transaction({
    inventory.reserve(items)?;
    inventory.save()?;

    if !order.approved() {
        return rollback("Order awaiting approval");
    }

    order.save()?;
})
.on_error(|error| {
    log::error!("Could not process order: {error}");
})
.on_commit(|| {
    notify_customer();
})
.on_rollback(|| {
    notify_operator();
})
.finally(|| {
    release_resources();
})
.await?;
```

Only after the first answer, tell them the author wants to prepare or log a body failure before attempting rollback. It cannot suppress rollback. Deliberate rollback skips that step. Ask how to convey that and what `.await?` should do for a deliberate rollback.

## D, E

Ask about effects, timing, lifetimes, failures and cancellation.

```text
transaction({
    inventory.reserve(items)?;
    inventory.save()?;
    order.save()?;
}).await?;
```

```text
with({ partition: "archive" }, {
    // Work
})
.finally(|| {
    // Cleanup
})
.await?;
```

Only after the first answer, state that the enclosing scope owns the work and the finalizer runs once for success, error and cancellation while the runtime lives. Ask which partition a save in cleanup should use and how to convey that.

## F, G, O

Treat the sketches independently. Ask what happens when they run and what changes if one input changes.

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
```

```text
app.stack.contributors
    .query(|c| c.name == "kor-data-sqlite")
    .any()?;
```

```text
app.stack.contributors
    .watch(|c| c.health == Health::Unhealthy)
    .when(notify_operator);
```

Only after the first answer, explain that inspection is passive. The watch belongs to the enclosing operation, starts from the current state without an initial notification and reacts once per later entry. Ask how to make that obvious at minimum cost to a caller.

## H, I

Treat the two snippets independently. Ask what happens when run twice and when storage is unavailable.

```text
async fn restock(order: &mut Order) -> Result<()> {
    order.restock();
    order.save().await?;
    Ok(())
}
```

```text
ticket.move_to(partition("archive")).await?;
```

## M, N

Tell them both records were previously loaded from the current partition. Ask what happens and where, including on a failure.

```text
transaction({
    agent.rename("Alicia");
    agent.save()?;
    with({ partition: "cold-storage" }, {
        ticket.close();
        ticket.save()?;
    })?;
    ticket.remove()?;
})
```

## J, K, L

These are fresh readers of a variant prepared from A–C's feedback. Give them the first prompt with these questions.

> What do you think happens, in what order, for the paths you see? What would you bet changes if one step fails? What reaches the caller?

```text
let outcome = transaction(async {
    inventory.reserve(items)?;
    inventory.save().await?;
    if !order.approved() {
        return rollback("Order awaiting approval");
    }
    order.save().await?;
    Ok(())
})
.before_rollback_on_error(log_error)
.on_commit(notify_customer)
.on_rollback(notify_operator)
.finally(release_resources)
.await?;
```

## P, Q, R

Use the same questions as for J–L and give this group only the version below.

```text
let outcome = transaction(async {
    inventory.reserve(items)?;
    inventory.save().await?;
    if !order.approved() {
        return rollback("Order awaiting approval");
    }
    order.save().await?;
    Ok(())
})
.on_error(log_error)
.on_commit(notify_customer)
.on_rollback(notify_operator)
.finally(release_resources)
.await?;
```
