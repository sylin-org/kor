# How far can an ordinary Rust future take us?

[First-use review](README.md) \u00b7 [P7.1](../../plans/prototype.md#p71-write-the-first-attempt) \u00b7 [Outside experiment](pipeline-probe.md) \u00b7 [Capability graph](../../architecture/capability-graph.md#compose-one-result-at-a-time)

> Find my campaign, generate a poster, render it and keep the finished print.

```rust
let artwork = Campaign::require(id)
    .generate_poster()
    .render()
    .save()
    .await?;
```

This is the **first attempt we want to test**. Today [Campaign](../../../poc/0/marketing/src/lib.rs) has no persistent identity or `generate_poster`. The [illustrator](../../../poc/0/illustrator/src/lib.rs) produces pixels from instructions. [Poster](../../../poc/0/poster/src/lib.rs) renders an `Image`. [Picture](../../../pillars/kor-media/src/library.rs) is the named value that can save an independent `Artwork`. The distinction matters even when the desired sentence fits on one line.

## Stop at any verb

Build a fresh expression for each row. Awaiting a future consumes it. Bind a result if two later operations need it.

| Stop after | What the caller expects in the proposed design | What must be visible |
| --- | --- | --- |
| `require(id)` | A campaign read with its observation | The active reader, authority and missing-record behavior. A lookup with `find` keeps absence optional. |
| `generate_poster()` | An editable poster with its original picture | A request to the selected artist is possible here. Starting from a supplied picture bypasses the artist. No catalog write yet. |
| `render()` | A finished page | The current renderer returns pixels. To save them, decide who supplies the title and encoding. A preview should not pay for an unused encode. |
| `save()` on the finished picture | A tracked, independently retrievable print | Only the print gets a new catalog entry. Saving the original and keeping the editable poster are different requests. On refusal recover the exact proposal. |

Preserve the simple case of `campaign.poster(photo)` as a **candidate synchronous method** when all inputs are already present. Leave generation explicit. The earlier `campaign.poster().generate()` earns a builder only if there is a real intermediate decision, such as an editable brief a second author can use.

### Use today's types as the control

Given an existing poster and an approved host, the explicit path for a named print is ordinary Rust. The app has decided on a PNG and its title.

```rust
let page = poster.render().await?;
let print = Picture::encode("Night Market", &page)?;
let saved = print.save().await?;
```

Keep this control in P7.1. Compare a rendering operation that returns a `Picture` with a separate naming or encoding step. If the same poster often produces only a preview, measure extra encoding, decoding and copies before choosing. Retain `Image` for authors who want to manipulate pixels.

## A stage can return a future

Begin with the existing value methods. For example, a contributor can return a computation before any of the reads in its body run. This version uses the [experiment's two local error types](pipeline-probe.md#the-extension-author) to keep failures comparable.

```rust
let page = async move {
    let poster = Poster::require(id).await.map_err(PrintError::Load)?;
    poster.render().await.map_err(PrintError::Render)
};
let preview = async move {
    let pixels = page.await.map_err(PreviewError::Input)?;
    thumbnail(&pixels, 320).map_err(PreviewError::Resize)
};
```

The output of the first block is the input to the second. Both blocks are ordinary Rust. A downstream crate can define a local extension trait on a future with a compatible output. The method moves the earlier future into an `async move` block, awaits it, borrows or moves the successful value as required and calls the existing operation. The block is another future. Another crate can extend that future without knowing which steps produced it.

[The experiment](pipeline-probe.md) tests this spelling with **local traits in the experiment**.

```rust
let preview = Poster::require(id).render().thumbnail(320);
let image = app.scope(preview).await??;
```

The first extension sees `Result<Tracked<Poster>, kor_data::Error>`. It holds the observation while `Poster::render(&self)` borrows it. The second sees `Result<Image, E>`. It can also follow an unrelated upload decoder. It calls the existing synchronous resize. A caller can instead await the page and pass a reference to two consumers. The outer question mark above checks the scope. The inner one checks the operation.

**The smallest common agreement here is the successful value and the failure a caller can still act on.** The compiler supplies sequencing and type checking. A connector can remain an ordinary free function when that reads better. The first experiment needs no KoR-owned `Pending<T>`, executor, operation registry or stored description of the steps.

### What a single await actually promises

- **Construction and polling.** Rust evaluates arguments and runs ordinary constructors immediately. Put effectful work inside the future body. An executor can poll a future without a literal `.await` at the call site. An already running task can have effects before its handle is awaited. Record when the first read, open, model request and write occur.
- **Ownership.** A future can borrow an input and can run on one thread. Preserve lifetimes. Require `Send` or `'static` only where the caller really hands the operation off. A stage owning a temporary may borrow it while running. It cannot hand out a reference into that dropped temporary. Bind the owner first when the caller needs it again.
- **Scope.** Put dependent work inside the same [running scope](../../../core/kor/src/scope.rs#L421-L467). A captured scope, a fact selected at poll time and a stored reader attached to a value have different lifetimes. Forwarding an arbitrary future cannot recover a lease already released. Decide whether the author needs to retain the intermediate value or the scope itself.
- **Failure.** An early error skips later stages when the body propagates it. `?` needs a real conversion between error types. Preserve which stage failed, refusal details and recoverable data. A committed step followed by a failure may need an ID for reconciliation. A shared error type is a design choice. Test the cost of nested errors as well as the convenience of the call.
- **Effects.** One await supplies no transaction, parallel execution, replay or delivery guarantee. Dropping an unpolled cold chain can avoid all its work. Dropping a future after admission cannot undo an already started external request or committed write. Keep transaction ownership, durable jobs and recovery explicit.
- **Inspection.** A Rust future does not reveal its steps to an inspector. LinqR retains the query while it can still affect execution. Explain declared inputs, actual bindings and observed results. Report opaque work as such.

### What a contributor should have to write

Keep `async fn render(&self)` usable on its own. The [outside author](pipeline-probe.md#the-extension-author) wrote forwarding by hand to find out what Rust needs. Their trait is local to their crate. The caller needs it in scope. Two crates offering the same method on overlapping inputs can make a call ambiguous. A broad blanket implementation can block later specialization.

Before generating anything, try the same forwarding on another unrelated type. Compare the complete source, imports, diagnostics and recovery with the direct implementation. Check both `Poster` and `Tracked<Poster>`. Rust can dereference the latter after a read, but that does not make their future output types equal. Keep optional values optional. Try a borrowed argument, generic output, a non-`Send` caller and colliding trait names. Look for an existing Rust or LinqR operation first. Any opt-in generation must delegate to one implementation and remain removable. For example, `#[entity] impl Poster` generating extensions for eligible methods is a sketch. Keep plain Rust authors eligible to consume and extend the same results.

## Where else does the pattern fit?

Read the examples as candidates unless the row identifies a working operation or an outside experiment. Each test asks whether the next author gains a useful verb or loses a choice. These comparisons can run independently of work on Campaign.

| Request | What to try | What would disqualify it |
| --- | --- | --- |
| **Reopen a stored version.** | Outside experiment. `kor_storage_file::open(&root).read(key).await?` passes the same I/O error through both steps. [Library](../../../pillars/kor-storage/src/lib.rs#L115-L161) already distinguishes reading bytes, opening a reader and copying. | Reading into memory to perform a transfer would lose streaming or native copy. Retain `copy_to`. A short call must still say when it materializes all bytes. |
| **Read a document's content.** | Try `Document::require(id).read_content().await?` next. The application owns which [binary field](../../../poc/0/placement/README.md) to open. The observation and [blob](../../../pillars/kor-data/src/blob.rs#L79-L95) already carry the reader. | A title-only edit starts reading bytes, a missing document becomes empty bytes, or a later host silently redirects a stored reader. |
| **Inspect a recording.** | Try `Inspection::require(id).samples().await?` in the [Sound caller](../../../poc/0/sound/tests/inspection.rs). Delegate to [Recording](../../../poc/0/sound/src/lib.rs#L18-L36). Give the same vocabulary to a second producer of recordings. | A duration filter fetches every WAV, or the shorthand loses the difference between data access and corrupt audio. Keep duration in the LinqR question. |
| **Prepare a preview.** | Outside experiment. A caller can use either `reprint(id).thumbnail(320)` or an unrelated borrowed upload. When two sizes matter, compare [one decode and two borrows](../../../poc/0/assets/src/lib.rs). | Repeating work for both branches or treating an inexpensive sync operation as a background task. One CPU-bound resize can still occupy the polling thread. |
| **Give an editor a figure.** | Compare `campaign.render_and_save_original(picture).press_copy(alt)` with keeping the [release](../../../poc/0/marketing/src/lib.rs#L44-L65) and passing a reference to [Press](../../../poc/0/press/src/lib.rs). Prefer the two statements when the editor may need the release again. | A blank description fails after the original has been saved, and the caller loses its catalog ID or unintentionally reruns the save. |
| **Describe and find an approved picture.** | Use [typed answers and embeddings](../../../pillars/kor-ai/README.md) with the same permitted search in [Colors](../../../poc/0/colors/README.md) and [Captions](../../../poc/0/captions/README.md). A search contributor could take a pending query vector, rank eligible keys and reopen them in order. | Implicit disclosure to a model, choosing the indexed text for the author, losing revoked gaps or implying that saving a caption and indexing it are atomic. Dimension compatibility alone says nothing about the embedding model. |
| **Edit a tracked ticket.** | Compare a proposed `Ticket::require(id).assign(&agent).save().await?` with the [M0 named edit](../../plans/delivery.md#m0-acceptance-cases). Keep the named edit while it is the only path that retains the proposal. | [`Tracked::save(&mut self)`](../../../pillars/kor-data/src/record.rs#L385-L393) leaves the caller holding edits on refusal. Consuming a temporary and returning just the error would discard them. Reconstructing a detached entity would also change the write contract. |

### Cases that already have the right shape

| Existing surface | Keep this decision with its owner |
| --- | --- |
| [`app.scope(work).with(fact).requiring::<Caller>().until(deadline)`](../../../core/kor/src/scope.rs#L421-L467) | The scope is already a future. Its modifiers change admission and lifetime. Put eager side effects inside the admitted body. Extending a returned future cannot make [a borrowed input](../../../core/kor/src/compose/signature.rs#L108-L116) live past invocation. |
| [`find_many(keys).under(&permit).await?`](../../../pillars/kor-data/src/record/lookup.rs#L88-L117) | The request implements `IntoFuture` and has a meaningful choice before execution. `.await` can use it. A blanket bound on `Future` alone cannot. Keep filters, projection, order and authorization upstream of the read. An extension receiving rows is already too late. |
| [`missing.when(report_outage).otherwise(clear_report)`](../../../core/kor/README.md#who-owns-the-reaction) | Registration starts a continuing observation. The initial set, departures, revocation and cancellation have their own semantics. Use an explicit registration result when another operation depends on successful setup. |
| [`while_matching` work](../../../poc/0/previews/README.md) and [managed writes](../../../families/kor-data-relational/src/write.rs) | A durable obligation needs committed state. Keep access to staged content through the commit. A storage operation completing successfully does not release the writer from that duty. |
| [F12 assembly](../../../core/kor/README.md#combine-declarations-before-startup) and [host launch](../../../core/kor/README.md#use-your-own-runtime) | Assemble visible declarations before installation. Start work on demand. Retain shutdown and any retry authority with the host. A chain of functions cannot discover arbitrary dependencies or await cleanup on drop. |

## Decision for this review

[P7.1](../../plans/prototype.md#p71-results) tested the idea against [real print and sound paths](../../../poc/0/exhibit/README.md). The Campaign chain was the initial proposal. The working trial starts from a stored brief. The three forwarding traits remain local to its integration test.

Use native futures as the first experiment for **one result followed by another operation**. Keep ordinary method calls and named intermediates available. A builder earns its place when there is something to decide before execution. A query earns its place when the source can interpret it. A subscription earns its place when the consumer wants continuing answers. A durable workflow earns its place when work must survive the caller.

[Return to P7.1](../../plans/prototype.md#p71-write-the-first-attempt) with a useful stopping point, a real counterexample and the complete cost to the next contributor. The working examples justify further experiments. There is no new requirement for a common pipeline engine or code generation.
