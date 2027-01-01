# Scoped operations and layered decisions

[KOR-ADR-020](../architecture/operations.md) · [Contributor epic](contributors.md) · [Recurring review](delivery.md#recurring-architectural-review) · [Checks](../../CONTRIBUTING.md#rust-checks)

**Implementation mandates.** The direction is approved. The [first implementation and review](../study/scoped-operations/README.md) records what passed on real providers, what was rejected and what remains open. The questions and candidate APIs below describe the original investigation. Use the [Data guide](../../pillars/kor-data/README.md#compose-a-read-and-a-write) and [Media guide](../../pillars/kor-media/README.md) for the current calls.

## Starting evidence

| Already available | Boundary to challenge |
|---|---|
| [Scope](../../core/kor/src/scope.rs) inherits facts and restores the outer environment. | Lookup sees the innermost value. It does not identify which environment owns an arbitrary derived answer. Adding a partition descriptor as an ordinary fact alone does not run its [path logic](../../pillars/kor-data/src/container.rs). |
| [Assembly](../../core/kor/src/compose/assembly.rs) checks visible declarations at build. [Binding](../../core/kor/src/compose.rs) describes borrowed inputs and shares ordinary provider results within a call. | A `Scope::get` inside a [name reader](../../pillars/kor-data/src/resource.rs) or [display reader](../../pillars/kor-media/src/previews.rs) is invisible to that signature. A provider can perform effects or read changing state. |
| [Data](../../pillars/kor-data/src/databases.rs) reuses configured bindings and exposes their destinations. | [Relational](../../families/kor-data-relational/src/mapping.rs) and [document](../../families/kor-data-document/src/lib.rs) execution can render names again. [Binding reuse](../../poc/0/databases/tests/particles.rs) alone proves no rendering count. |
| [Record operations](../../pillars/kor-data/src/record.rs) return futures. LinqR builds a question without starting work. | [Data's answer](../../pillars/kor-data/src/query.rs) and [provider reads](../../pillars/kor-data/src/provider.rs) use vectors. Delaying a vector allocation until polling does not establish streaming. |

## 1. Find the shortest predictable Rust

**Explore.** Give fresh readers the requests before showing syntax. Record their first Rust, predicted effects, first diagnostic and repair. Repeat for the model, solution, independent contributor, family and adapter authors. Compare these candidate expressions with ordinary scoped blocks.

```rust
todo.save().with(store("cold_storage")).await?;

let staged = Todo::all().with(partition("prep_for_cold"));
staged.save().with(store("cold_storage")).await?;

Todo::query(|t| t.completed)
    .with(store("primary"))
    .with(partition("prep_for_cold"))
    .insert()
    .with(store("cold_storage"))
    .with(partition("2026"))
    .await?;
```

**Test.** Ask which store and partition each verb sees, when work begins, what a duplicate does and whether the original remains. Compare a lazy description with an explicitly prepared stream handle. Require an early await only for actual work the caller requested. Compare `.delete()` and `.then_delete()` critically. Reject any expression whose reader cannot reliably identify the removal target.

**Implement.** Try ordinary Rust values, LinqR questions, the existing scoped future and `IntoFuture` before adding machinery. Keep current direct calls working. Support a single value, an existing collection, a stream and a query as producers where their types permit. A projection can be saved when it supplies a complete writable destination value. Do not silently persist a partial row.

## 2. Prove independent operation scope

**Explore.** Bind explicit choices to the operation they modify. Specify when the enclosing scope is captured. Start with the current execution-scope behavior. Construct a description in one scope, execute in another and test the prediction. A prepared handle that pins an endpoint needs an explicit lifetime and authority check.

**Test on real SQLite and MongoDB.** Put different values under the same key in all candidate locations. Verify native rows, names and indexes after each case.

| Request | Required observation |
|---|---|
| Save one value from the default workspace to the named cold source | Destination receives the value. Source remains unchanged. |
| Read one entry from `prep_for_cold` and save it to the cold source | No accidental `prep_for_cold` partition at the destination. |
| Stream the staging partition or a filtered subset into cold storage | Exactly the selected keys arrive. Source remains intact. |
| Set an outer partition and override or clear it on just one operation | Both inherit the outer choice unless independently refined. Siblings and later work are unaffected. |
| Request removal after confirmed writes | Only the authorized source records covered by the chosen guarantee can disappear. |
| Require another store, deny a destination, cancel or switch hosts | No authority leaks. A failed choice cannot trigger a fallback write. |

**Implement.** Keep source and destination decisions independent through polling, backpressure, cancellation and cleanup. Try a named source with different per-model mappings. Compare same-provider, different-provider and same-physical-resource cases, including aliases. Detect unsafe overlap before destructive work. Keep the entity free of hidden routing state.

## 3. Materialize only applicable decisions

**Explore.** Compare three implementations in order.

1. Assemble stable inputs once. Have the recipient retain an owned plan or a lazy cell with the finalized inputs. Use existing scope inheritance. Test explicit preparation in Media.
2. Let independently installed recipients derive overlays without requiring the author of the changed fact to enumerate them. Compare reusing by effective inputs with retaining a result in the environment where those inputs become final.
3. Only if both fail a demonstrated author requirement, prototype exposing a scoped dependency to composition. Explain why the existing typed signature, `provide`, `assemble`, `context_from`, Scope and LinqR cannot supply the needed guarantee. Keep ordinary effectful providers fresh.

**Test.** Count actual reader calls, name renderings, allocations and provider opens. Begin with cold session and partition decisions. Two saves in the session, two in a single nested partition and one back in the session should render two physical names total. A language change adds zero. Repeat with a different prefix, a changed adapter, a dedicated store with no prefix and a sibling session. Inspect preparation, verification, indexes and the actual write.

Exercise simultaneous first use, failed initialization, cancellation, changed defaults, retirement and a mutable fact replaced by a snapshot. A failed local resolution must never select the parent. Keep the current operation's explanation accurate even when another contributor produced the same cached value. Measure what survives session closure and high-cardinality partitions.

**Implement.** Retain only work whose inputs and lifetime the recipient can justify. Keep credentials and current grants out of reusable naming evidence. Add an independent derived choice without editing Tenancy, Partition or Display. Use a vector or index contributor to prove that model, destination and index decisions reach a second consumer. Verify a real provider before claiming vector support.

**Inspect.** Start with LinqR over [installed offers and dependencies](../../core/kor/src/compose/questions.rs). Compare two environments and explain which contributions actually applied, where an answer belongs and whether it is inherited, pending or ready. A preflight question about availability must leave dormant resources unopened. Show a case where two declarations yield the same physical name but different explanations.

## 4. Execute without collecting the entire source

**Explore.** Give an outside crate the public read and write contracts. Try bounded streaming between independent adapters. Compare an eligible native set operation with the generic path. Let an independent contributor offer a specialization without editing either endpoint. Use LinqR to inspect eligible descriptions where that helps.

**Test.** A slow destination must see the first batch before the final source row is produced. Measure peak buffered records and bytes as input grows. Stop during a read, a write and a partial batch. Verify cancellation releases the reader and writer. Preserve filtering, keys, validation, source visibility, destination rules, explicit conflicts and the requested transaction semantics. Check attached content when applicable. A faster native path must honor the same promises.

**Implement.** Preserve collection on an ordinary awaited `all`. Keep materialization optional for a composed write. Exercise export and import in both directions across different layouts. Classify unsupported combinations honestly. Do not advertise streaming until the provider boundary passes the bounded-memory test.

## 5. Prove isolation and explicit removal

**Explore.** Distinguish configuration-dependent ownership from spelling and from current access. Test a second asset such as a configuration override. Explain how a fresh host recognizes ownership after a contributor disappears. A process-local collision map alone cannot prove this.

**Test.** Populate default and scoped assets, remove the governing contributor, restart, then restore the authorized composition. Include an identical physical spelling under two configurations and a missing required assignment. Omission must disclose no foreign data or overrides. Restoring the authorized configuration should recover the original assets without rewriting them. Removing an unrelated codec must leave their availability unchanged.

**Implement.** Preserve [atomic moves](../../poc/0/databases/tests/transaction.rs) where supported. For explicitly incremental removal, test an occupied destination, a changed source, retention, lost acknowledgement, restart after destination commit and failure before source removal. Acknowledge only confirmed effects. Never erase a newer source value, assume an uncertain write failed, or truncate a partition merely because enumeration ended. Demonstrate safe retry or give the operator an actionable reconciliation result. Keep ordinary saves free of transfer bookkeeping.

## 6. Repeat outside Data and review the cost

**Explore and implement.** Extend the [independent Media consumer](../../poc/0/previews/tests/composition.rs). Try a request consumed into a reusable preview plan. Compare it with composing thumbnail, encoding and Storage operations with local choices. Keep standalone pixels independent of Core and composed previews independent of Data.

**Test.** Resolve the 1024 default, 640 display, 512 attachment and 256 caller. Check a conflicting WebP request, missing encoders, display changes and an unrelated language override. Reuse a prepared decision across two different images. Decode both outputs. A LinqR menu must inspect visible offers without reading a display or executing a codec.

**Report.** Compare cold and warm runs against the [existing probes](contributors.md#4-explain-measure-and-subtract). Record source state, commands, provider versions, first-use and repeated cost, peak memory, retained entries, scope creation, dependency trees and remaining public vocabulary. Explain one decision from each pillar without exposing secrets. Remove the examples and optional contributions. In disposable copies, break sibling isolation, pending lookup and acknowledgement handling and show the tests fail. Run the [applicable checks](../../CONTRIBUTING.md#rust-checks). Record unsupported cases and the smallest remaining gap before promoting any Core change.
