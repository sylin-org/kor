# Who decides?

Use this page to assign a responsibility in KoR. The [founding laws](../../VISION.md#founding-laws) explain why. These are design requirements. Check the source and provider tests for what Prelude can do today.

## Who asked for this behavior?

Start with the Rust an author would try. Ask which part of the request would stop working if you took a mechanism away.

```rust
let mut ticket = Ticket::get(id).require().await?;
ticket.subject = "Delivery delayed".into();
ticket.save().await?;
```

The author asked to load a ticket, change the subject and save the ticket. The read yields an ordinary `Ticket`. Saving writes by key at the destination chosen for that call. A missing record is created and an existing one is replaced. A caller who needs creation to fail on duplicates can ask for `insert`.

A collaborative editor might allow a replacement only while the last-edit ID still matches what the author saw. That application can define an expected last-edit ID and ask for a conditional write. The condition and change must take effect together. A separate read before an unconditional write would leave a race. A suitable adapter could execute a native conditional write without knowing what a draft is. This is an example of an application requirement. KoR has no settled conditional-write API. The application that never asked for this behavior needs no extra field, read or comparison.

Apply that test whenever a proposal starts with “what if.” A credible failure matters when it violates something the operation promises. A test can demonstrate that failure. The test alone cannot choose the promise.

The rule applies recursively. A [Tenancy contributor](tenancy.md#the-contributor-as-a-consumer) that needs a registry is a Data consumer. Give the registry its own root and owner-supplied settings. A membership lookup must succeed before it can supply customer settings. A bot or scheduler can use the same composition without learning about tiers.

## What changed?

| The author’s intent | Whose decision is it? |
| --- | --- |
| Transfer ticket 42 from West to East. | The application changes `ticket.area` and saves. It still has one ticket. Branch, region and the signed-in user’s claims can also be ordinary filter inputs. |
| Keep a copy in the archive partition. | The caller selects the destination for the save. Two partitions can each contain a different record with key 42. Saving in one leaves the other alone. |
| Move a ticket. | The caller asks for a transfer. Data can compose the destination write and source removal in one transaction where both participate. |
| Save an edited image. | Storage identifies the new bytes. Media gives the new image its own identity and metadata. The original and its previews keep theirs. The application decides which image a poster references. |
| Remember every edit or retain deleted records. | A history or archive contributor owns the extra work and can reuse partitioning. An ordinary application incurs none of it. |
| Listen for urgent events. | The author supplies a predicate. LinqR can match occurrences. Interest starts work and the enclosing scope owns the listener. A feed can run without Data. |

A transaction groups the requested database effects. It has no power to undo changes to a Rust value or a message already delivered. See [work and outcomes](work-and-outcomes.md) for failure handling and [destinations](scope-and-destinations.md) for an example.

## Follow the same choice all the way down

Consider a contributor that places an archive in a different collection. What should a second contributor have to learn to search it?

1. **The application** asks to archive a ticket. It can also state a domain rule or supply a deliberate override.
2. **The host and scope** make the active contributions and ordinary settings available. An optional [tenancy contributor](tenancy.md) can resolve resource settings at sign-in. A single-user tool has no tenant to look up, synthesize or store.
3. **Data** asks the relevant contributors for the connection, destination, names, fields and restrictions that apply to this use. Built-in partitioning participates the same way. Each decision can have a default. This describes who supplies an answer. It does not require repeating a lookup for every row.
4. **A family** supplies shared conventions and translation. For example, the relational family can propose table and index names. The framework resolves them through contributions. A document family can do the same for collections.
5. **An adapter** binds parameters, encodes values, quotes resolved identifiers, checks native limits and executes the requested operations. It reports provider failures in terms the caller can use.

Follow a name through creation, verification, migration, query, write, deletion and search. A vector index belongs in that exercise too. If one path invents its own name, a contributor cannot reliably change it. A provider that generates an internal identifier can keep it internal. No one else should have to predict that identifier.

The rule applies recursively. A contributor that uses Storage inherits Storage’s decisions. It can offer defaults where it has knowledge and let a caller choose differently. A schema, route registry or callback interface shared by every pillar needs its own demonstrated use.

## What counts as evidence?

Try the ordinary application, one changed decision, an independent consumer and the same application with the optional contribution omitted. Check the resulting behavior, including real provider failures where relevant. [Existing assets](operations.md#keep-assets-with-their-governing-configuration) remain with their governing configuration. Transfer them only on an authorized request. Fresh applications should carry no trace of the omitted concern.

Keep [proposed work](../plans/delivery.md), observed behavior and [historical decisions](decisions.md) distinct. If they disagree, describe the discrepancy before implementing a fix.
