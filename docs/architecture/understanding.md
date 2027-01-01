# KOR-ADR-022 · Make effective decisions understandable and replaceable

**Accepted architectural direction.** Extends [composition](contribution.md), [scoped operations](operations.md) and [provider execution](execution.md). The [three experiments](../plans/understanding.md) will test the direction. No new public API is selected here.

## The question an author should be able to answer

An operator asks why a save reached a particular store and how much work needs reconciliation after a lost reply. The application chose a logical destination. A session supplied its allocation. The provider offered a group of 32. An independent solution limited exposure to ten. A reader of the call alone cannot establish which of those choices applied or whether ten records were even submitted.

**Keep each decision with the author who can make it. Let the next author discover who decided, what could change the answer and where the evidence ends.** This applies equally to the author of an application, a contributor, a family and a native adapter.

## Separate three questions

| Question | Evidence | Limit |
|---|---|---|
| What could participate? | Installed offers, visibility, assembly edges and declared requirements. | Discovering a route must not activate a dormant resource. An installed provider may be ineligible here. |
| What applies in this scope? | Explicit choices, inherited facts, relevant restrictions and the selected provider's offer. | Identify any remaining check. A trigger discovered under a writer lock can change the strategy. A prediction grants no authority. |
| What happened? | Decisions at execution, effects confirmed or refused, uncertainty and safe recovery information. | Ten permitted submissions can mean only three uncertain inputs at the end of a stream. A count cannot identify which records to delete. |

Reuse the evidence the owner already has. The [capability graph](capability-graph.md), [resource decisions](../study/scoped-operations/README.md) and [provider outcomes](../study/provider-execution/README.md) cover different parts today. Inspection must respect the reader's authority. Avoid exposing credentials, hidden resources or customer values. Don't run arbitrary user code again to reconstruct the past. Record unknowns when an opaque function, a changed scope or a missing observation prevents an answer.

## Design for the next change

* **Teach through use.** Test whether a newcomer can read a call, write the next one and predict its effects under changed conditions. Prefer ordinary types, discoverable methods, useful compiler help and diagnostics that identify the decision the author can correct. A missing store and a denied store call for different repairs. Only suggest alternatives the caller may know about.
* **Let solutions contribute operational constraints.** A consumer interprets units and enforcement. Distinguish a replaceable default from a mandatory restriction. A nested scope can replace a fact. An owner responsible for a hard ceiling must preserve it when combining inputs. Show a second consumer before generalizing a mechanism.
* **Let a later contributor reuse earlier work.** A new capability should inherit applicable placement, policy and resource choices through public contracts. Keep a business rule with its owner. State which consumers can run it locally, translate it, or refresh it when an input changes. Never infer full dependency coverage from declared edges.
* **Design for removal.** Compare a fresh application without a contribution with an existing installation after removal. Check disappearing work and dependencies separately from the right to reopen existing assets. Test [durable evidence of ownership](../study/scoped-operations/isolation.md), authorized transfer and restoration. Equal physical names alone prove nothing about access.

Keep the ordinary call small. Measure the effort transferred to implementers and the cost of observation when nobody asks for it. Use ordinary Rust, LinqR and existing composition first. These questions do not require every capability to implement a universal pipeline, retain an execution history or depend on a diagnostic service.
