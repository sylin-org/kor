# What we checked before proposing F7.1

*31 December 2026 · [Application and contributor experience](README.md) · [F7.1 acceptance cases](../../plans/foundation.md#f71--start-an-application-and-list-its-modules)*

The Koan trace uses revision `c7dd101a8e28`. The Rust experiments used the [F7 working tree](../../../core/kor/README.md) with LinqR 0.4.1. They ran in disposable workspaces outside the package graph. The results below establish feasibility for individual choices. For the subsequent implementation, see the [F7.1 tests and limits](../../plans/foundation.md#f71-verification).

## One line in Koan

[Garden Journal](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/GardenCoop/01-GardenJournal/Program.cs#L11-L14) and [Market Day](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/GardenCoop/04-MarketDay/Program.cs#L11-L14) have the same startup calls. Their project files go from [seven references](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/GardenCoop/01-GardenJournal/GardenCoop.C01.csproj) to [31](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/GardenCoop/04-MarketDay/GardenCoop.C04.csproj).

```csharp
builder.Services.AddKoan();
var app = builder.Build();
await app.RunAsync();
```

What let the second author leave those lines alone?

1. **Packages carry their own knowledge.** The [build targets](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/build/Sylin.Koan.Core.targets#L326-L346) distinguish direct references from the wider closure. The [registry generator](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core.Registry.Generators/RegistrySourceGenerator.cs#L2138-L2164) supplies description and construction information. The author never retypes all those references as startup calls.
2. **The application owns the selection.** [AddKoan](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/ServiceCollectionExtensions.cs#L27-L89) enters composition. The [bootstrapper](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Hosting/Bootstrap/AppBootstrapper.cs#L92-L122) uses the activation compiler. It [starts from the requested set](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Semantics/SemanticActivationCompiler.cs#L211-L251) and [can bring in a bridge when its prerequisites participate](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Semantics/SemanticActivationCompiler.cs#L87-L121). Compiled availability alone would give a different answer.
3. **A contributor only supplies the behavior it has.** [KoanModule](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/KoanModule.cs#L50-L71) provides registration, startup and reporting defaults. The [application module](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/GardenCoop/04-MarketDay/Initialization/GardenCoopModule.cs#L16-L30) contributes startup work and reporting. The [runtime](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Semantics/SemanticModuleRuntime.cs#L22-L86) retains the instance through registration for the [module host](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core/Hosting/Modules/KoanModuleHost.cs#L26-L33).
4. **The family knows the conventions.** [Ollama](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Connectors/AI/Ollama/Initialization/OllamaAiModule.cs#L17-L28) hands provider registration to [AI](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.AI/ServiceCollectionExtensions.cs#L79-L92). [Tenancy](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Tenancy/Initialization/TenancyModule.cs#L30-L52) and the [Identity–Tenancy integration](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Identity.Tenancy/Initialization/IdentityTenancyModule.cs#L25-L31) illustrate how a separate contributor can connect two others.

The transferable result is how little a caller has to know. In Rust a contributor can offer ordinary functions, typed interfaces or a composition of other modules. An optional data record can carry its description. The entry point only needs a way to reach the contributions the author chose.

## One entry point and a changing manifest

A local CLI read 33 bytes from an actual three-line file. Its `main.rs` contained `kor::main!();`. A separate macro crate read the application manifest, tracked it with `include_bytes!` and emitted typed `with_named(key, path::module())` calls. A small façade used the existing build, start and shutdown paths. A finite launcher drove cleanup with `futures_executor` outside the portable library.

The initial run used `cargo +1.89.0 generate-lockfile --offline` and `cargo +1.89.0 run --frozen --quiet -p cli --bin cli`. In the same workspace and target directory we used `cargo +1.89.0 add --offline -p cli --path acme-counter --rename kor-counter`, removed the alias with `cargo +1.89.0 remove --offline -p cli kor-counter` and added it again. Each successful case compared the bytes of `main.rs` with the original.

| Change | Observation |
| --- | --- |
| Start with an inherited `kor-scan` dependency. Add, remove and restore the counter. | Each run read 33 bytes. Only runs with the counter reported seven words. |
| Use a plain alias. Leave matching crates as build, development or transitive dependencies. | Only the requested reader ran. |
| Enable an optional contributor via a grouped `notes` feature. Try a Windows condition and a Unix condition on Windows. | The active contributor added a count of three lines. Inactive entries stayed out. |
| Run a second binary using the same manifest. Build a conventional and an explicitly composed host together. | The two hosts saw two consumers and one consumer respectively. |
| Use `kor-counter` and `acme-europe-kor-counter` together. Reverse the declaration order. | Both counts survived. The suffix alone cannot identify a branch. |
| Try `mykor-counter`, `acme-kor`, `korcounter`, `acme_kor_counter` and `KOR-counter`. | None opted in. |
| Give a matching key to a crate without `module()`. | The generated call failed to compile. A useful diagnostic and alias remedy still need design. |

The main matrix ran on Rust 1.89.0. The grouped feature and vendor cases also ran on stable 1.100.1. Reverting the matcher to prefix-only lost the word count and the check failed.

The experiment handled a subset of Cargo syntax. It does not settle arbitrary feature forwarding, target triples, custom library names, workspace changes or mixed target kinds. F7.1 must use reliable Cargo facts or diagnose unsupported cases. A private reimplementation of Cargo resolution would be a poor trade for saving a line. The command also says nothing about a long-lived service's executor or stop signal.

## One owner, several interfaces

Four crates separated a façade, an outside `Processor` contract, the private implementation and the host. A declarative macro saw the implementation blocks together. It constructed one `Arc` and installed a typed `Arc<dyn Trait>` view for each declared interface through ordinary composition. The host exercised real [branch selection](../../../core/kor/README.md#choose-at-call-time).

- Processing on one branch changed the health observed on that branch alone. A second installation stayed independent.
- A description-only contributor offered neither processing nor health. The [revised design](README.md#describe-a-module-with-data) moves description to an optional record.
- Giving each role a new owner broke the shared-state check. Sharing one process-wide owner broke the isolation check.

`cargo test --frozen -p host --lib` passed on 1.89.0 and 1.100.1. The workspace built for `wasm32-unknown-unknown` on stable. This exercised interfaces compatible with trait objects. It leaves [other trait shapes](https://doc.rust-lang.org/reference/items/traits.html#dyn-compatibility), separate implementation files and ergonomic consumer signatures open. Construction was eager. F7.1 still owes proof of lazy acquisition and a single shutdown across several views.

## A detached module inventory

Two named installations of Payments shared a package version and had different paths. A third installation had no metadata. Each module supplied a local metadata value, a managed owner and a provider. A loose value completed the tree. A small projection walked [borrowed installations](../../../core/kor/README.md#inspect-without-starting-work) and copied only the containing paths and display data into owned LinqR rows.

| Question | Result |
| --- | --- |
| How many entries did the existing structural `App::modules()` return? | 13 |
| How many module installations did the projection identify? | 3 |
| How many had version `2.3.1` after the host was dropped? | 2 |
| How many provider calls or lifecycle status reads did inspection cause? | 0 |

The explicit name and package version were combined for display. The descriptor's version stayed absent. Missing descriptions stayed empty. Only the test's reference to the shared counter survived host drop. The following ran on the detached rows.

```rust
let count = rows.query(|m| m.version.is_some_and(|v| v == "2.3.1")).count()?;
assert_eq!(count, 2);
```

`cargo run --frozen` passed on 1.89.0 and 1.100.1. The probe built for Wasm on stable. Injecting a call to `capabilities()` read managed status. Requesting all provider results ran them. Both changes independently failed the zero-callback assertion.

The local record was a measuring device. It cannot identify arbitrary modules that supply no metadata. Real inventory membership must come from participation itself, including an unnamed contributor with no descriptor. F7.1 must also carry provenance, render the rows and prove the same behavior during real startup.
