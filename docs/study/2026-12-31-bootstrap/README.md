# How much of main.rs has to change?

*31 December 2026 · [F0 through F7 API review](#review-of-f0-through-f7) · [Source traces and compiler experiments](evidence.md) · [Capability graph](../../architecture/capability-graph.md) · [Proposed F7.1](../../plans/foundation.md#f71--start-an-application-and-list-its-modules)*

A developer landed on KoR and asked “What's a plan?” They wanted to run an application. They had already chosen the capabilities it needed.

**The design target is a stable entry point as the application grows.** In Koan's GardenCoop sample, the executable startup lines stay identical from seven project references to 31. The application grows through dependencies and domain code. [The Koan trace](evidence.md#one-line-in-koan) explains who does the work.

**Historical proposal.** F7.1 has since landed in the working tree. See the [current application guide](../../../core/kor/README.md), [contributor examples](../../../core/kor/README.md#publish-a-contributor) and [implementation results](../../plans/foundation.md#f71-verification). The spellings and open questions below record the proposal before implementation.

## Start with an application

A small command reads a file. A team adds a word count, then a line count. Each addition should cost the author the decision to include it. In a conventional application, this is the entire proposed `main.rs`.

```rust
kor::main!();
```

The application chooses its contributors in `Cargo.toml`. For example, `cargo add kor-scan` and `cargo add acme-kor-counter` would select two compatible contributors. These are illustrative names. In the [experiment](evidence.md#one-entry-point-and-a-changing-manifest), local crates did the work. Removing the counter stopped the count. The file reader kept working.

| What the author wants | Proposed entry point | Who owns completion? |
| --- | --- | --- |
| Run the work declared by the application and its contributors | `kor::main!();` | The launcher starts explicit obligations. A finite command finishes, a service waits for its stop signal. |
| Write the application's own operation | `kor::main!(async { reconcile().await? });` | The launcher enters the root, awaits the body and finishes cleanup on success or error. Body syntax is open. |
| Embed KoR in another host | `kor::app!()` | The embedding program chooses the executor, lifetime and any overrides. |
| Compose two different apps in one binary | Use the manifest defaults for one and explicit Rust composition for the other. | Each app owns its choices, work and shutdown independently. |

One declaration of participation is enough. A host can narrow the set, replace a default or choose an implementation. Choosing SQLite can bring the Relational and Data behavior it needs. The author should never have to list the family tree. A dependency alone opens no database and publishes no endpoint. Only a call, listener, explicit startup obligation or other owned work creates demand.

The application can contribute its own startup work and descriptions just like a library. Keep that contribution in the application's domain module. A bootstrap macro reading the manifest cannot discover arbitrary `#[job]` or `#[entity]` items in other files. The application needs a typed way to supply its own module. The exact syntax and how service hosts request a stop are open design questions.

## Let the application name its contributors

Opt into the convention at the entry point. Inspect the **local key** of each active, direct, normal dependency of that package. Match a lowercase `kor` segment followed by a nonempty hyphen-separated name, at the start or after a vendor prefix. Check the manifest spelling before converting hyphens to Rust underscores. Apply the same rule to every publisher.

| Local key | Conventional result |
| --- | --- |
| `kor-data-sqlite` | Ask for the SQLite contribution. |
| `vendor-kor-myadapter`, `acme-europe-kor-payments` | Ask for the vendor's contribution on equal terms. |
| `kor`, `vendor-kor`, `mykor-payments`, `korpayments`, `vendor_kor_payments` | No match. |
| `kor-tools` without the contributor entry point | Explain the missing contract at compile time and show how to opt out. |

The application can make either decision with a [Cargo alias](https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html#renaming-dependencies-in-cargotoml). These are two alternative manifests.

```toml
[dependencies]
kor-payments = { package = "acme-payments", path = "../acme-payments" }
```

```toml
[dependencies]
payments = { package = "acme-kor-payments", path = "../acme-kor-payments" }
```

The first requests automatic participation from a compatible package. The second leaves participation to the application. A matching name locates a candidate. The typed entry point proves it can contribute. For support crates such as `kor-macros`, prefer a plain local alias when consuming them directly as libraries. Keep a central exception list out of Core.

- **Availability.** A workspace dependency declaration alone, a transitive dependency, build tooling and test helpers never enlist themselves in the host. Honor active optional features and target conditions. If the launcher cannot determine a case reliably, diagnose it and allow ordinary Rust composition.
- **Participation.** A contributor can deliberately compose public prerequisites, keep helpers local or offer an integration that needs another capability. Seeing a package somewhere in the dependency tree cannot make it public. A host override must still win.
- **Selection.** Two providers may participate at once. Preserve the whole local key as the default branch so `east-kor-payments` and `west-kor-payments` remain distinct. Neither publisher, dependency order nor a stripped suffix elects a provider. Keep the F6.1 ambiguity diagnostic for a single unresolved input.

Compile these decisions into typed Rust calls to the same composition API that an embedder uses. No process-global registration, runtime package scanning or second resolver. A bare `use` imports vocabulary. It makes no decision about the host.

## One contributor can have several roles

Consider the author of the counter. They already have a function that computes a `WordCount` from a `Document` supplied by the reader. They can publish it with the current library.

```rust
use kor::{Module, provide};

pub fn module() -> Module {
    Module::new().with(provide(count_words))
}
```

An explicit host can use `App::new().with(acme_counter::module())` today. The proposed launcher makes that call on the author's behalf, preserving the local dependency key. The function offers a result. A command that actually requests the count supplies the demand. Installing the counter alone should never open a file.

A family can supply most of a factory. For example, a proposed `ai::provider(Ollama::connect)` can own the AI conventions. A contributor composing private helpers can already use `Module::new().locals([media(), storage(), ai()]).with(provide(render_poster))` when those functions supply the right inputs.

When several capabilities share state, let the author write a single Rust type. The [role experiment](evidence.md#one-owner-several-interfaces) used a block like this.

```rust
kor::module! {
    Acme::new();

    impl Health for Acme {
        fn healthy(&self) -> bool { self.gateway.is_ready() }
    }

    impl Payments for Acme {
        fn process(&self, order: Order) { self.gateway.submit(order) }
    }
}
```

The block identifies the interfaces the contributor wants to publish. Implementing a role once should be enough. A formatting implementation outside it remains an ordinary Rust detail. Both generated and handwritten factories should satisfy the same contract. A function-only contributor still has the simple path.

A monitoring crate defines `Health`. A payments crate defines `Payments`. A new role can come from a third party without adding a field, trait switch or registration method to Core. One installation shares one owner across the views, with one lifecycle and one cleanup. A second installation has independent state. The host should infer common lifecycle behavior where possible. A contributor supplies only the behavior the host cannot derive.

The final authoring syntax remains open. A struct attribute alone has no view of scattered `impl` blocks. A contributor should never have to repeat a list of interfaces to satisfy a macro. We still need a good path for async roles, generic contracts and implementations split across files.

## Describe a module with data

Description is optional data. The earlier experiment used a `Description` trait to exercise another interface. Replace that role with a plain descriptor. Here is one possible representation.

```rust
pub const DESCRIPTOR: ModuleDescriptor = ModuleDescriptor {
    name: Some("Acme Payments"),
    description: Some("Payment processing and settlement"),
    ..ModuleDescriptor::EMPTY
};
```

Every field is optional. Name, description, version, authors, homepage, documentation and license can all be absent. Omitting the entire descriptor costs no declaration. Leave absent fields empty. For presentation, use an explicit field first, then metadata supplied by the contributor's own Cargo package, then leave the cell blank. Keep the source of each displayed value. The host package's version cannot stand in for a dependency's version.

A descriptor has no getters, provider factories, callbacks, current health or service handles. A tool must be able to read it before constructing the contributor. The constant illustrates the data shape. Give the typed entry a default empty description and an optional override. The launcher can then read the same entry for every contributor without guessing whether a separate `DESCRIPTOR` symbol exists. Plain factories should inherit the empty record. A declaration may describe how to construct an owner later. The role experiment constructed the owner immediately, so it still needs that separation before the two approaches can work together.

## Show what loaded

After successful composition, a default interactive startup report might look like this.

```text
Helpdesk 0.4.0
4 modules loaded

Module                  Version  Description
kor-data                0.1.0    Managed persistence
kor-data-relational     0.1.0    Relational operations
kor-data-sqlite         0.1.0    SQLite storage
Acme Payments           2.3.1    Payment processing and settlement
```

Here `Acme Payments` is the supplied display name. The other rows fall back to package names. The application is the heading. Count each participating module installation once. The first two rows can come from the SQLite contributor. Three role views on one owner still produce one row. Two installations of one package produce two rows with distinct paths. Plain values, inactive candidates and failed attempts do not inflate the count. For a failed composition, explain the failure before claiming anything loaded.

Keep the package identity and version, local dependency key, installation path, reason for participation and optional display name distinct. A display override cannot change lookup or selection.

A proposed `app.modules()` would return a detached snapshot. We [tested the query](evidence.md#a-detached-module-inventory) against owned rows built from today's installation tree. It still worked after dropping the host.

```rust
let rows = app.modules(); // Proposed module inventory
let count = rows.query(|m| m.version.is_some_and(|v| v == "2.3.1")).count()?;
```

The difference matters. The existing structural query returned 13 groups and values for three installations. Two of those installations shared a version. A report built from offers would count them again for every role they implement.

The banner is an ordinary optional contributor. It can announce loaded modules as soon as composition succeeds. An application can still fail to start afterward. Report that failure separately. It receives the same public facts as a CLI, IDE, agent or administrative UI. Pillars can offer sections describing the chosen Data provider or registered checks. Empty sections disappear. The host can replace the renderer, silence it or send diagnostics to a separate stream so a pipeline’s standard output remains usable. A renderer installed as a module counts once like any other. Muting its output leaves the inventory unchanged. A boot report can list modules without inspecting settings, polling a health check, subscribing to a watch or acquiring a lease. A later readiness question has its own evidence.

## Review of F0 through F7

Keep the existing behavior visible to people who need the control. Give a new author the shortest path to a working application. The [current guide](../../../core/kor/README.md) and [foundation baseline](../../plans/foundation.md#functional-milestones) describe what works today. This table proposes changes to the public surface.

| Stage | What the author should see | What to retain or change underneath |
| --- | --- | --- |
| F0 | Start an application or embed one. | Give the validated host the public name `App`. Keep the incomplete composition distinct, with a builder or inferred type. Preserve one root from creation through validation, independent roots and pre-build inspection. |
| F1 | Name a contribution only to distinguish it. Ask which modules loaded. | Preserve typed lookup, origins and full paths. Move the current all-values `modules()` snapshot to an explicit structural query before reusing that name. Keep borrowed `installations()`. |
| F2 | Supply a value once or accept its convention. Ask where it came from. | Keep typed settings, sections, redaction, pins and their precedence. Parsing and `SettingOffer` belong with the contributor. Package metadata never becomes runtime configuration. |
| F3 | Write ordinary Rust functions or implement the interfaces the contributor offers. | Keep `provide`, typed binding and private inputs. Let generated views reuse them. Hide pointer conversions and registration lists. |
| F4 | Ask `app.of::<Ledger>().consumers()` or `app.if_removed("storage")?.viable()`. | Today `App::build()` returns `Plan`, which owns the running host. Keep the validation boundary and retained answers. Move planning vocabulary behind the application. Expose detailed edges for diagnostics. |
| F5 | Run the work. Ask for explicit startup only when it is meaningful. | Let the launcher handle normal start and cleanup. Retain explicit entry points for embedders. `on_start::<T>()` currently retains a value. A general async startup callback is a separate proposal. |
| F6 | Use a capability without learning how to share a socket. | Keep `Shared`, `Lease` and compatibility decisions with resource authors and families. Ordinary callers can still request control of a lease deliberately. |
| F6.1 | Keep helpers local, override one branch or defer a choice to a caller. | Apply the existing visibility and selection rules to conventional and manual composition. Preserve full vendor keys and host-local answers. |
| F7 | Narrow an operation with `app.scope(work).with(destination)` when needed. | Keep installation facts isolated from callers. Preserve explicit handoff, deadlines and cancellation. Use one public lifecycle owner for all views. Keep orderly shutdown available to embedders. |

The first spelling change costs nothing. `let app = App::new().build()?;` already works by inference. The actual type migration needs compile tests for explicit `Plan` signatures, pre-build lookup, borrowed bindings, startup failure and inspection. Merely renaming the local variable leaves the underlying API intact.

The [foundation epic](../../plans/foundation.md#f71--start-an-application-and-list-its-modules) defines the order of proof. The most important result is still a diff. Add a capability and inspect the change to `main.rs`. If the author made no new startup decision, that diff should be empty.
