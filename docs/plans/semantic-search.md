# Semantic search as an independent contributor

[ADR-024](../architecture/semantic-search.md) · [Author experiment](understanding.md#2-add-semantic-search-from-an-independent-crate) · [Architectural review](delivery.md#recurring-architectural-review) · [Evidence and open questions](../study/semantic-search/README.md)

Keep the same call as execution changes. Record what had to change in the host, contributor, family, adapter and framework. Distinguish proved behavior, unsupported guarantees and unmeasured costs.

| Mandate | Explore and implement | Try to break it |
| --- | --- | --- |
| S1 · Independent ranking | Extend a LinqR selection from a separate crate. Declare eligible text, supply an approved embedder, compare exactly and define ties. Keep domain types and saves unchanged. | Use two models, business predicates, two allocations, a partition and sealed visibility. Exclude the closest row. Inspect native data. Count calls on save, empty selection and zero limit. |
| S2 · Delivery | Reuse the whole selection and current authority after awaited work. Deliver fresh values or refuse a changed answer. | Pause inference. Revoke, edit, delete, recreate, add a closer candidate and change scope. Confirm independently that a naive implementation would disclose or misrank. Inspect errors for sensitive details. |
| S3 · Selective reuse | Compare disabled and bounded memoization. Let an authorized scope replace model and cache together. | Measure cold, warm and one changed input. Replace the model with equal dimensions. Exercise eviction, concurrent misses, failed or cancelled inference and restoration of the parent. |
| S4 · Vector execution | Compare optional real pgvector execution with the reference. Use the effective resource and explicit compatible profile. Keep physical placement with its owner. | Overlap keys, change allocation, edit input, lose or replace a profile, omit a point and restore an old installation. Inspect physical state. Refuse mappings with insufficient identity. Record costs before claiming a speedup. |
| S5 · Durable demand | Test explicit maintenance with the relational outbox. Establish what survives restart and which effects can be acknowledged. | Race work with an edit, an exit and deletion. Check removal against an established store. Never advertise guaranteed synchronization from a lossy observation. |
| S6 · Subtraction and review | Remove search from a fresh application. Compare dependencies, fields and native work. Reopen existing assets. Exercise an authorized handoff and distinguish reusable source from derived data. | Reverse independent installations. Try incompatible restoration. Compare Media previews. Document first guesses, recovery, public seams, remaining limits and commands. |

Use deterministic embeddings for controlled ranking and timing. Label actual model and provider evidence separately. Keep tests reproducible without downloading model weights or transmitting user data.
