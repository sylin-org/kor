# Developer sovereignty in KoR

[Seven founding laws](../../VISION.md#seven-founding-laws) · [Amended decision ledger](decisions.md#6-revision-8-decision-ledger) · [Independent review brief](../study/2026-12-29-preliminary/kor-sixth-law-review-prompt.md) · [Study index](../study/2026-12-29-preliminary/README.md)

**Adopted as law six.** Conventions fill the gaps left by developer intent. They never supersede it. The application author decides what the application does. KoR supplies defaults, explains their effects and honors the guarantees the author has chosen.

This amendment reviews all 18 Revision 8 decisions. Seventeen remain active. [ADR-003 is deprecated](#adr-003-is-deprecated). The examples are design expectations. No KoR runtime is claimed.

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

The earlier decision tried to protect private content through an opaque `Pii<T>` wrapper, restricted scalar access and per-source authorization to recover or transfer a value. That answered a stronger question than the author asked by identifying a sensitive field. It also made ordinary calculations, custom masks and intentional disclosure framework decisions.

In the amended design, `#[protected]` is classification metadata consumed at the boundary that needs it. It does not mandate a Rust type, a second schema, a special constructor, encryption, clearance, field lineage, a release audit or a global ban on filtering. Whether the application publishes a filter, allows an inference provider or requires encryption is a separate choice. Removing the annotation does not remove an independently selected restriction.

Three obligations have other reasons to exist. A tracked edit must preserve the complete record because it promises to save the observed entity. A stale worker must check its observation because its draft depended on that input. A limited view must leave unselected data out because the application chose that answer. Each remains true for ordinary unmarked strings.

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

The [ledger](decisions.md#6-revision-8-decision-ledger) owns the contracts. This table records what the sixth law changes, including where keeping an existing guarantee protects the author's intent.

| ID | Verdict | Test of developer control |
| --- | --- | --- |
| KOR-ADR-001 | Clarify | The ordinary call needs no infrastructure arguments. A developer can choose a constructor, collaborator or method. Under the [recursive first law](capability-families.md), an adapter author can also replace a family default. |
| KOR-ADR-002 | Clarify | Separate what persists, what a query can express and what this audience sees. Adding a classification hint alone changes none of the domain's Rust types. |
| KOR-ADR-003 | **Deprecate** | Retire mandatory protected-value and release machinery. A hint guides each consumer's defaults. |
| KOR-ADR-004 | Retain | A detached save creates, a tracked edit checks its observation and explicit upsert requests replacement. A convenient retry cannot silently change one intent into another. |
| KOR-ADR-005 | Retain | An author can ask for plain projections. A partial answer cannot impersonate a complete editable observation. |
| KOR-ADR-006 | Clarify | Honor the selected scope and current grants, including revocation. A caller cannot obtain a peer's authority by changing a parameter. A classification alone supplies no grant or veto. |
| KOR-ADR-007 | Retain | An explicit business key wins over UUIDv7 generation. No second identifier or conversion ceremony. |
| KOR-ADR-008 | Clarify | A typed reference names a target. The author chooses live integrity or historical attribution. Restrict deletion by default for live enforced references. |
| KOR-ADR-009 | Clarify | Keep a declared `#[must]` binding across paths. A `#[should]` remains advice. A metadata hint cannot silently acquire the force of either. |
| KOR-ADR-010 | Retain | Capacity counts the business population the author specified. Replacing it with the caller's visible subset would rewrite the rule. |
| KOR-ADR-011 | Clarify | Keep plain Rust callable. Offer execution, rehearsal and submission where chosen and supported. A receiver type cannot choose publication, effects or replay safety. |
| KOR-ADR-012 | Retain | Repeat only repeatable work. An explicit external effect cannot be duplicated because an adapter prefers automatic retries. |
| KOR-ADR-013 | Retain | A request for indivisible work cannot silently turn into several independent commits. Authors may instead choose a workflow. |
| KOR-ADR-014 | Clarify | Compare the answer the subscriber actually receives. A custom last-four mask may change when the suffix changes. A fixed replacement stays quiet. Honor explicit events separately. |
| KOR-ADR-015 | Clarify | Future transitions remain the deployment default. Historical processing is a separate choice. Preserve the worker's stale-input check in either case. |
| KOR-ADR-016 | Clarify | Default presentation yields to the author's answer for this audience. Preserve undisclosed fields and change history outside a limited response, including conflict details. |
| KOR-ADR-017 | Clarify | A native override and a family implementation honor the same choices. A missing guarantee blocks the affected operation. Suggested indexes never authorize migrations. |
| KOR-ADR-018 | Extend | The host chooses SQLite or PostgreSQL. Both honor the same transaction and observation contract. The choice alone authorizes no data migration. |

## What a contributor should be able to demonstrate

1. Start with a generated response containing two protected fields. Replace one with a literal, a custom mask, an empty value and the unchanged original in separate cases. The other field keeps its default. Removing the custom mapping restores the default with no cleanup elsewhere.
2. Add an encoder and reverse contributor registration order. The same authored answer survives. An independent assistant still receives only its own chosen fields. Changing the directory answer leaves storage untouched.
3. Change only the hidden digits of the phone, then change its visible suffix. A fixed replacement stays unchanged both times. A last-four view changes only the second time. Compare validators and live events as well as payloads. State when a custom function needs an explicit refresh dependency or a full recomputation.
4. Post a value, an override flag or a guessed ID as a remote caller. Only the input contract decides what changes. Contrast an authorized write-only correction with an unauthorized request. Repeat with the field hint removed to demonstrate that the application's own grant still holds.
5. Remove the REST contributor. The same domain assignment, save and capacity checks still work. Remove a provider required by an explicit commitment. The affected operation must explain what it can no longer deliver.

An explanation should identify what the framework supplied, what the application supplied and where its knowledge ends. For example, “Partner directory phone comes from the application. Email uses the REST mask. The stored customer is unchanged.” KoR cannot infer the intent of arbitrary Rust code. It can identify the point at which it deferred to the author.
