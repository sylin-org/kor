# Contributor sovereignty and composability in KoR

[Study index](2026-12-29-preliminary/README.md) · [The Lego lens](composability.md) · [Independent Pass 1](2026-12-29-preliminary/kor-lego-composability-review.md) · [Resume Pass 2](2026-12-29-preliminary/kor-lego-composability-pass-2-prompt.md)

```rust
let poster = campaign.poster().generate().await?;
poster.save().await?;
```

The application wants to keep a poster. The Poster author wants to keep an image. Both deserve an ordinary way to say so.

**A framework contributor is an application developer of other frameworks.** Poster should be able to use Storage to provide persistence, just as the application uses Poster to produce campaign artwork. A Marketing package could offer `campaign.publish().await?` using both. Its caller should only need to choose a destination if that choice matters to the business.

These Rust expressions illustrate a proposed experience. This study applies [developer sovereignty](../../VISION.md#developer-sovereignty-in-practice) to framework authors and raises questions for review. It leaves the seven laws and [decision ledger](../architecture/decisions.md#6-revision-8-decision-ledger) unchanged.

## Who gets to build the next piece?

Imagine two teams shipping conversational memory for the same agent, one at Sylin and one outside it. Both should be able to load a conversation, supply prior turns with their roles intact, let the agent use its usual tools and tracing, then retain the exchange as they see fit. Both should also be free to expose that capability to another contributor.

Koan's [GardenCoop controller](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/journeys/GardenCoop/04-MarketDay/Controllers/MarketDayController.cs#L74) makes the difference between a single question and a conversation delightfully small.

```csharp
await GardenSteward.AskTraced(prompt, User, ct);
await GardenSteward.InSession(sessionId).AskTraced(prompt, User, ct);
```

Follow the second line into [the session implementation](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.AI/AiAgentSession.cs#L55). It supplies prior messages to [an internal runner](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.AI/Work/AiAgent.cs#L78) through [friend assembly access](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.AI/Koan.AI.csproj#L11). The public agent calls lack that history input. An outside author could put a transcript in a prompt, but the runner would receive a different conversation structure.

The missing public capability here is small. Let another author supply the applicable history to the ordinary agent execution path. The runner, its loop and its private state can remain private. Measure parity by the work another author can accomplish.

The [independent audit](2026-12-29-preliminary/kor-lego-composability-review.md) also prompted two refinements.

- **Carriage and access differ.** Koan's [declaration marker](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Abstractions/Annotations/IEntityDeclaration.cs#L16) already lets others introduce attributes that [the generator recognizes generically](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Core.Registry.Generators/RegistrySourceGenerator.cs#L1525). Type declarations have a [public lookup](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Model/EntityDescriptor.cs#L508). At field level, the [compiled declaration list](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Core/Model/EntityDescriptor.cs#L286) is internal. Reading a reflected property again is a different path. A contributor should be able to introduce, attach, discover and interpret a concept, then offer the result for reuse.
- **Public access and composability differ.** A public interface can still leave a third author unable to connect two existing crates. Under [Rust's orphan rules](https://doc.rust-lang.org/reference/items/implementations.html#orphan-rules), a third crate generally cannot implement Storage's foreign trait directly on AI's foreign artifact type. It can own an extension trait, adapter or ordinary function using both public APIs. Ask first whether an existing Rust value already does the job. A registry earns its place only if it solves a remaining problem.

## An image can travel through the same contributor twice

Poster shows how one framework can be built from others. SnapVault shows how those frameworks can form a graph. Media can read a stored image, produce a smaller working copy and make it available to AI. Later the same image can be found by meaning and used as input again.

```text
Stored original → Media
                    ├─ thumbnail → Cache
                    ├─ gallery image → Storage
                    └─ analysis image → AI understanding → descriptive fields
                                                                ↓
Original photo ← Data ← matching IDs ← Vector index ← AI text embedding
      ↓
Media or another authorized consumer → evidence for a generated answer
```

This diagram combines observed behavior with possible branches. The thumbnail cache, persisted gallery copy and final generated answer illustrate choices a contributor could make. Here is what the .NET source actually establishes at `c7dd101a8e28`.

| Handoff | What is already reusable | What SnapVault supplies |
| --- | --- | --- |
| Storage to Media | [Opening a stored object](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Storage/Model/StorageEntity.cs#L75) yields an ordinary stream that [Media accepts](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Media.Core/Pipeline/StreamExtensions.cs#L24). | A [gallery recipe](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/applications/SnapVault/Domain/Models.cs#L28) fits the image within 1200 × 1200 and encodes JPEG. |
| Media to AI | The pipeline can [write to a destination](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Media.Core/Abstractions/Recipes/IMediaPipeline.cs#L166). AI can [interpret media bytes](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.AI/Ai.cs#L150). | [Application code](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/applications/SnapVault/Domain/Workloads.cs#L464) buffers the derivative and copies it into a byte array. [The caller](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/applications/SnapVault/Domain/Workloads.cs#L326) repeats the JPEG content type and requests a typed critique. |
| AI to Data | AI returns a typed value the application can use independently. | The application chooses [which facts, tags and summary](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/applications/SnapVault/Domain/Models.cs#L208) make a photo findable. |
| Data to AI to Vector | The [embedding writer](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.AI/EmbeddingWriter.cs#L74) embeds text and writes a vector with provenance. [Vector](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.Vector/Vector.cs#L37) associates it with the entity ID. | [PhotoAsset](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/applications/SnapVault/Domain/Models.cs#L157) selects filename, mood and keywords for asynchronous embedding. Search can lag the save. |
| Vector to Data | [Retrieval](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/src/Koan.Data.AI/EntityEmbeddingExtensions.cs#L115) turns matching IDs back into entities. | [SnapVault](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/samples/applications/SnapVault/Domain/Workloads.cs#L150) combines semantic and lexical results and can rerank them. |

The original stays intact. The smaller copy can be used transiently. Media also supports [several outputs from one decode](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Media/Koan.Media.Core.Tests/Specs/Pipeline/MaterializeBundleSpec.cs#L24). A contributor can choose a thumbnail for browsing and a larger copy for reading fine print. A consumer that needs both should not force the application to orchestrate two downloads.

The [semantic search specification](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Data/AI/Koan.Data.AI.Tests/UnderstandAndMediaPipelineSpec.cs#L138) uses a stubbed model to connect a stored photo, a caption, tags and a search returning that photo's ID. The [next case](https://github.com/sylin-org/koan-framework/blob/c7dd101a8e2854310fce9dab443704ae81515d3c/tests/Suites/Data/AI/Koan.Data.AI.Tests/UnderstandAndMediaPipelineSpec.cs#L160) starts with a generated poster and saves it into that same media type. These are source and test readings. We did not run the suites or measure retrieval quality.

## What should become easier in KoR?

```rust
// Illustrative contributor experience
let preview = photo.media().resize_fit(1200, 1200);
let critique = preview.understand::<PhotoCritique>().await?;
photo.index(&critique).await?;
```

The choice of image size, analysis and searchable facts can convey real intent. Moving bytes between APIs and repeating an encoder's content type are work a reusable integration could absorb. If the model needs a buffer, the integration can still allocate one. The author should also be able to take the intermediate image, inspect it, supply an existing one, or send it elsewhere.

A different contributor could offer direct image embeddings using a compatible multimodal model.

```rust
// Alternative proposal for a model that embeds images directly
photo.media()
    .resize_fit(1200, 1200)
    .embed()
    .index_for(&photo)
    .await?;
```

These routes answer different questions. Searching descriptive text depends on what the analysis captured. Visual similarity may depend on features the caption omitted. An embedding of a preview should still lead back to the intended photo. Retrieval can supply source material for a later answer. A retrieval-augmented generation contributor would own the additional choice of evidence and generation.

A semantic media library could package the whole arrangement and offer a simple search verb. Another team could use it to build a digital asset manager. Adding a compatible Storage adapter then benefits applications several levels away, provided they use the capabilities that adapter supplies.

## Questions for every public surface

1. **Who else could supply this input?** Try a stored photo, a generated poster and an image supplied by the caller.
2. **Who else could consume this output?** Try a display, an archive, an analysis model and a contributor written next year.
3. **What meaning has to survive the handoff?** Keep the derivative's format and its relationship to the original where needed. Let the receiving contributor state any further needs.
4. **Can an independent author offer the same experience?** Point to the public call that makes it possible. A private shortcut in a first-party package is a reason to investigate.
5. **Can the application keep building?** A useful default can hide assembly work while leaving intermediate results available. A genuine terminal action can end the chain.

The central question for KoR is how little it must own for a contributor to be a first-class consumer, a producer and a source of new vocabulary for the next contributor.
