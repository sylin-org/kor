# KOR-ADR-019 · Compose decisions from ordinary Rust

**Accepted by the maintainer on 2027-01-01.** This is the architectural direction for the [contributor epic](../plans/contributors.md). Apply it under the [ten founding laws](../../VISION.md#ten-founding-laws). The examples describe the desired author experience. See the [capability graph](capability-graph.md#from-availability-to-an-operation) for the implemented bridge and the epic for its evidence and limits.

[KOR-ADR-020](operations.md) extends this decision to scoped operations, the lifetime of derived answers and ownership of assets. See the [implementation mandates](../plans/operations.md) for the next experiments.

## Decision

**A contributor is a role a value or function plays in someone else's composition.** Give the decision to the smallest owner with the facts to make it. Let an independent author supply just their part through the same public contract used by first-party crates. The recipient interprets the parts and offers a usable result to the next author.

Harvest this understanding from Koan. In Rust, a method, function pointer, typed value or small trait can carry the contribution. An independent integration crate can connect two foreign types with a function. Neither participating crate needs a dependency on the other. An author who needs several capabilities can offer several values from one module.

| What the author wants | First tool to try |
|---|---|
| Supply an existing value, including a function described by data | `.with(value)` |
| Derive a capability from typed inputs | `provide(function)` |
| Check zero or more visible declarations and retain one owned result at build | `assemble(function)` |
| Carry changing facts through an operation | `Scope` |
| Ask reusable questions of descriptions or composition evidence | LinqR |
| Apply a local choice or implement a domain rule | A Rust argument, function, type or method |

Start with the operation an author would write. Keep a direct call direct. A legitimate independent choice earns a public place to contribute. An implementation detail owned by one adapter can stay a function argument. A capability receiving a contribution decides what absence, conflict, order, explicit choice and failure mean. Never let discovery order settle a conflict accidentally.

We decline a dedicated contributor engine API, mandatory contributor trait, generic priority or particle system, additional discovery macro and automatic scope-wide memoization. Reopen a mechanism only with a specific unsatisfied author request and a smaller alternative tested against it.

## One save, several independent decisions

The application writes `todo.save().await?`. A branch is a business property in this example. Query it as a filter. The application may deliberately enter `partition("cold_storage")`. It never has to discover a tenant to save the record.

An independent integration can project two decisions from one verified allocation.

```rust
Module::new()
    .with(data::source(Allocation::source))
    .with(data::prefix(999, Allocation::prefix))
```

```rust
impl Allocation {
    fn prefix(&self) -> Option<&str> {
        self.storage_prefix.as_deref()
    }
}
```

At sign-in, [Tenancy](tenancy.md) resolves each authorized setting independently through tenant, tier and solution defaults. Requests inherit the result. A dedicated database can supply a destination and deliberately omit a prefix. A missing required allocation fails. An unavailable selected destination cannot resume the configuration cascade. Keep the control plane independently reachable.

Data can infer the fact type from the method. A helper such as `prefix<T>(priority, read: fn(&T) -> Option<&str>)` can build a common Data declaration containing a reader. At build, `assemble` validates and orders these declarations without reading the session. When the operation executes, the reader obtains `Scope::get::<T>()?` and projects its part. No per-model tenancy registration is necessary.

| Author | Decision in this example |
|---|---|
| Model and Data conventions | Namespace `data.schedule` at priority 50 and storage name `todo`, subject to explicit mapping |
| Tenancy integration | Prefix `CompanyA` at priority 999 when the allocation calls for it |
| Partition | Suffix `cold_storage` at priority 999, preserving nesting within its path |
| Relational family and SQLite adapter | Short form with `_` between present parts |
| Document family and MongoDB adapter | Qualified form with `.` within the name and `#` around it |

Priorities compare contributions to the same position. Data must define ties or reject ambiguity. Families share rendering conventions. The selected adapter supplies native constraints, escaping and validation. The examples use lowercase normalization and omit separators for absent parts. These conventions make no claim about provider limits.

| Allocation and adapter | Example identifier |
|---|---|
| Shared database, SQLite | `companya_todo_cold_storage` |
| Shared database, MongoDB | `companya#data.schedule.todo#cold_storage` |
| Dedicated database, MongoDB | `data.schedule.todo#cold_storage` |
| No tenancy integration, MongoDB | `data.schedule.todo#cold_storage` |

Identical names can address different resources. Check collisions and preserve the distinction between resource identity and spelling. Preparation, verification, reads, writes and index operations must agree on the resolved mapping. A semantic search contributor can contribute embeddings and vector requirements. The vector adapter inherits the applicable destination, collection and index decisions. Search need not understand placement.

## A preview has different rules

Keep [the standalone thumbnail](../../pillars/kor-media/src/lib.rs) usable without a host. A composed preview service can accept declarations from independently installed encoders and an optional display integration.

```rust
let png_module = Module::new().with(Encoder { format: "image/png", encode: png::encode });
// An independent crate can offer the same shape.
let webp_module = Module::new().with(Encoder { format: "image/webp", encode: webp::encode });
let display = Module::new().with(media::limit(Display::preview_size));
```

Media can check a catalog with `assemble(encoders)`, collect limits with `assemble(limits)` and derive a renderer with `provide(previews)`. A consumer can just take `&Previews`. Messaging owns the attachment request.

```rust
previews.render(image, Preview::default().max_side(512).require("image/png"))
```

A default of 1024, a display ceiling of 640 and the attachment ceiling of 512 give a maximum of 512. A caller's 256 remains 256. An explicit WebP requirement conflicts with mandatory PNG. WebP requested on its own with no encoder is unsupported. Removing Messaging leaves unrelated previews untouched. Only propagate a constraint through scope when nested operations really must inherit it.

Media intersects limits and selects an eligible encoder. Data orders and renders parts. This difference is why the receiving capability owns the algorithm.

## Consequences for the meta-framework

- **Assemble once, evaluate late.** Validate static choices before effects. Check environmental facts at use. Acquire resources on demand. Preserve normal host isolation, cancellation and ownership. A build cannot capture a current tenant.
- **Keep access explicit.** Prefer an argument or a bound consumer. For receiver-only operations such as a save, prove how the selected assembly reaches the executing scope. Assembly alone grants no ambient access. See the [bridge findings](../study/2027-01-01-architecture-review/bridge.md).
- **Ask questions of the same evidence.** Core knows placement, visibility and dependencies. The pillar knows whether a codec preserves transparency or an identifier is legal. LinqR can query these descriptions for execution, preflight, tests and administration. An inventory can include dormant or local offers. Eligibility and authority still apply.
- **Explain the actual decision.** Preserve relevant declaration origins and effective inputs where useful. Show which ceiling constrained a preview or which convention supplied a separator. Redact sensitive values. A closure's internal scope reads do not automatically become graph edges.
- **Cache only demonstrated work.** A recipient can reuse a plan and, when measured, memoize by effective participating inputs and their validity. A language change need not invalidate a table name. A changed partition or encoder may. A connection, an identifier and encoded bytes have different ownership and invalidation rules.
- **Test removal and reuse.** Remove the integration and account for the reads, fields, work and dependencies that disappear. Existing assets remain with their governing configuration. Access from another environment requires an authorized choice. Follow the same decision through a second independently authored consumer. Repeat after the motivating application disappears.
