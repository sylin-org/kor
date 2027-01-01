# Contributor epic

[KOR-ADR-019](../architecture/contribution.md) · [Delivery plan](delivery.md) · [Recurring review](delivery.md#recurring-architectural-review)

**Direction approved on 2027-01-01.** The first investigation is complete. The API decision and production implementation remain open. The goal is a meta-framework an independent author can use after the examples disappear.

## 1. Carry the selected assembly into an operation

[Investigation and counterexample](../study/2027-01-01-architecture-review/bridge.md) · **Probed in isolation**

Keep direct Media calls independent of Core. Use an ordinary bound input for a composed preview renderer. For a receiver-only Data operation, compare a private helper against an explicit request for one assembled root fact. Test the following before promoting a Core change.

- A named selection between two visible assemblies gives a bound consumer and an unmodified executing scope the same object. Changing declaration order cannot change the selected object. A local offer stays local. A dormant or deferred provider never runs to satisfy this request.
- Compare an unmanaged model, an unbuilt registration, a rejected build, an empty policy and a closed host. Include a scope captured before build. Removing handoff code must preserve meaningful failures.
- Check nested overrides, sibling hosts, cancellation, installation callbacks, explicit embedding and discovery. Decide which values may be overridden. An ordinary fact must never bypass a required rule.
- Remove repeated handoffs for rules, mapping and retention. Inspect named stores and configured databases separately. Their runtime selection and resource ownership must survive. Record any remaining slots and why they exist.
- Keep a new public operation only if a real consumer needs the guarantee the smaller version lacks. Record its cost on the portable build, both with and without observation.

## 2. Resolve names through independent contributions

**Planned.** A separate crate supplies allocation and partition decisions using public Data contracts. Keep `todo.save().await?` unchanged. Exercise no tenancy, a shared database, a dedicated database, a missing allocation, a nested partition and an explicit mapping. Validate ordering, collisions and native limits. Follow the same resource decisions through preparation, verification, reads, writes, indexes and a second consumer such as vector search.

Demonstrate the family conventions and native overrides against real SQLite and MongoDB instances. Record actual identifiers, errors and effects. Removing an integration must account for data already stored under the old mapping.

## 3. Compose previews outside Data

**Planned.** Show a standalone thumbnail, an independently offered encoder, an inherited display limit and a Messaging-only constraint. Check smaller explicit requests, incompatible formats, missing encoders and removal of each contributor. Keep a host and Data out of ordinary image processing. Have another consumer query the same descriptions with LinqR.

## 4. Explain, measure and subtract

**Planned.** Explain one identifier and one preview from the declarations and actual decisions. Separate installed offers from eligible choices and redact sensitive values. Measure repeated resolution before caching. Change one relevant input and one unrelated input. Check isolation, invalidation and ownership. Remove the examples, count remaining types, dependencies and per-operation reads, and document what an independent author can still build.
