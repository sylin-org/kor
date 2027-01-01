# Developer sovereignty in KoR

[Ten founding laws](../../VISION.md#ten-founding-laws) · [Who decides?](ownership.md) · [Independent review brief](../study/2026-12-29-preliminary/kor-sixth-law-review-prompt.md) · [Study index](../study/2026-12-29-preliminary/README.md)

**Adopted as law six.** Conventions fill the gaps left by developer intent. They never supersede it. The application author decides what the application does. KoR supplies defaults, explains their effects and honors the guarantees the author has chosen.

The examples describe design expectations. [The review below](#all-18-decisions) uses the Revision 8 identifiers to ask where authors have control today. The [decision ledger](decisions.md) records the history.

## One field, several legitimate answers

```rust
#[entity]
pub struct Customer {
    pub name: String,
    #[protected]
    pub phone: String,
}
```

A branch needs a customer profile, a partner directory and a support assistant. All three use the same phone number differently. The application can still normalize it and save it.

```rust
customer.phone = normalize(&customer.phone);
customer.save().await?;
```

Suppose the application publishes a REST resource including a phone field. Once the caller has access to the resource, the following choices are independent.

| Who decides the value? | Expected answer |
| --- | --- |
| Conventional REST, field readable | The number. |
| Conventional REST, field unreadable | A mask. A field absent from the published contract stays absent. |
| Directory author supplies `answer.phone = branch.reception.clone();` | The reception number, even though it looks exactly like a personal number. |
| Author supplies `answer.phone = last_four(&customer.phone);` | The author's mask, exactly once. |
| Author deliberately supplies `answer.phone = customer.phone.clone();` for the customer's profile | The original value. Copying the same bytes is a real choice. |
| Author deliberately omits the field or supplies an empty value | Preserve the omission or empty value. Never fill it back in by convention. |
| MCP, a log or an AI input assembled independently | That consumer's own authored answer or local default. The directory decision does not propagate by accident. |

A caller can be allowed to submit a correction without reading the old value. An output mask never becomes a stored edit merely because a client returned a document. The application can deliberately store a mask through ordinary assignment. There is no magic string that means “leave unchanged.”

**The smallest useful boundary is the authored answer.** A generated mapping chooses a default for a field it owns. An explicit application mapping supplies that field's final value. The encoder handles escaping and format, leaving meaning intact. A named view assembled by convention still gets defaults on automatically mapped fields. Merely writing a method, changing an entity, naming a field `pub` or receiving input from a caller says nothing about an audience.

Do not try to detect intent by comparing before and after values. Rust assignment to an ordinary field does not tell a later serializer who chose the value. Let the application produce a result or supply one field at the point of composition. The snippets illustrate those choices, without requiring interception of arbitrary assignments, a registry of trusted masks, an exemption attribute or a second masking pass.

## ADR-003 is deprecated

**KOR-ADR-003, Protected values and release, is retired.** Keep its identifier and the [historical reasoning](../study/2026-12-29-preliminary/kor-revision-8-findings.md) so earlier reviews remain intelligible. It has no successor ADR. The release and transfer machinery is removed from the active design.

A field hint leaves the developer free to perform ordinary calculations and choose a custom response.

`#[protected]` is classification metadata consumed at the boundary that needs it. It does not mandate a Rust type, a second schema, a special constructor, encryption, clearance, field lineage, a release audit or a global ban on filtering. Whether the application publishes a filter, allows an inference provider or requires encryption is a separate choice. Removing the annotation does not remove an independently selected restriction.

The same field can appear in a limited view and in a worker's input. The view author chooses what to include. The worker author decides whether a result remains useful if that input changes. A product can keep every draft, require a match before attaching one, or ask a person to review it. The field hint settles none of those questions.

## Defaults, choices and commitments

| Situation | Owner and behavior |
| --- | --- |
| The application left a choice open | The relevant contributor supplies its documented default and can explain it. |
| The author supplied an answer for this operation, audience or field | Use it. Keep unrelated defaults. A contributor loaded later gains no higher priority. |
| A caller supplied data or asked for another format | Apply the application's input and access contract. A request cannot turn itself into application code. |
| The author explicitly required an invariant, tenant boundary or delivery guarantee | Honor that commitment on every covered path. Explain an unsupported guarantee before effects. The author can change the commitment at its source. |
| Two explicit choices cannot both hold | Name both and the affected operation. Let the author resolve the conflict. A hint and an authored value never constitute such a conflict. |

For example, a convention might exclude customer content from an automatically assembled prompt. A prompt author can deliberately include the description. If the application also requires local inference, that requirement still determines where the prompt can run. Removing the local provider should affect that operation alone. No classification engine needs to arbitrate these decisions.

## All 18 decisions

These questions revisit the [historical decisions](decisions.md#6-revision-8-decision-ledger) under the current laws. They describe what to test as the design evolves.

| Decision | Test of developer control |
| --- | --- |
| KOR-ADR-001 | A contributor can supply a default, inherit another contributor's decision and make that combination available through the same [public contracts](capability-families.md). |
| KOR-ADR-002 | Choosing a presentation hint leaves persistence, query support and the domain's Rust types alone. |
| KOR-ADR-003 | The author can replace a generated mask with their own answer. The release mechanism is retired. |
| KOR-ADR-004 | A plain value's `.save()` and `.upsert()` create or replace in the executing scope. `.insert()` requires a new key. A chosen write condition is a separate requirement. |
| KOR-ADR-005 | Entity reads return plain entities. A projection returns the requested shape. |
| KOR-ADR-006 | Honor selected scope and applicable grants. Classification alone supplies no grant or veto. |
| KOR-ADR-007 | An explicit business key wins over UUIDv7 generation. |
| KOR-ADR-008 | A key can name another value. The author chooses whether to enforce a live relationship or keep historical attribution. |
| KOR-ADR-009 | A declared requirement binds its covered operations. Advice stays advisory. |
| KOR-ADR-010 | Capacity counts the population the owner specified, even when the caller can see only part of it. |
| KOR-ADR-011 | Keep plain Rust callable. Offer execution, rehearsal and submission where chosen and supported. |
| KOR-ADR-012 | Repeat only repeatable work. An adapter's retry preference cannot authorize a second external effect. |
| KOR-ADR-013 | Honor the author's request for one transaction. Multiple independent stores may need an explicit workflow. |
| KOR-ADR-014 | Compare the answer a subscriber actually receives. A custom mask may change while a fixed replacement stays quiet. Honor explicit events separately. |
| KOR-ADR-015 | A deployment author chooses whether to process historical matches. A worker author chooses any condition on the inputs at publication. |
| KOR-ADR-016 | Keep the author's final answer for each audience. Limit diagnostic details to what the audience can receive. |
| KOR-ADR-017 | A native override and an inherited implementation honor the same choices. Suggested indexes never authorize migrations. |
| KOR-ADR-018 | Switching providers for fresh work preserves requested behavior. The choice alone authorizes no data migration. |

## What a contributor should be able to demonstrate

1. Start with a generated response containing two protected fields. Replace one with a literal, a custom mask, an empty value and the unchanged original in separate cases. The other field keeps its default. Removing the custom mapping restores the default with no cleanup elsewhere.
2. Add an encoder and reverse contributor registration order. The same authored answer survives. An independent assistant still receives only its own chosen fields. Changing the directory answer leaves storage untouched.
3. Change only the hidden digits of the phone, then change its visible suffix. A fixed replacement stays unchanged both times. A last-four view changes only the second time. Compare validators and live events as well as payloads. State when a custom function needs an explicit refresh dependency or a full recomputation.
4. Post a value, an override flag or a guessed ID as a remote caller. Only the input contract decides what changes. Contrast an authorized write-only correction with an unauthorized request. Repeat with the field hint removed to demonstrate that the application's own grant still holds.
5. Remove the REST contributor. The same domain assignment, save and capacity checks still work. Remove a provider required by an explicit commitment. The affected operation must explain what it can no longer deliver.

An explanation should identify what the framework supplied, what the application supplied and where its knowledge ends. For example, “Partner directory phone comes from the application. Email uses the REST mask. The stored customer is unchanged.” KoR cannot infer the intent of arbitrary Rust code. It can identify the point at which it deferred to the author.
