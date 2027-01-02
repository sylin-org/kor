# P7.1 · Which picture should I find tomorrow?

The [exhibit](src/main.rs) asks a local model for drawing instructions. [Illustrator](../illustrator/src/lib.rs) turns those into pixels. Marketing can also start with a picture someone supplied. Either way the author has a decision to make.

| I want to… | With a supplied `picture` | What survives restart |
| --- | --- | --- |
| Check the layout | `campaign.poster(picture).render().await?` | Nothing new |
| Keep the original | `picture.save().await?` | One independently editable artwork |
| Revise the headline tomorrow | `campaign.poster(picture).save().await?` | A poster with its own picture |
| Prepare a page and catalog the original | `campaign.render_and_save_original(picture).await?` | The original alone. The release stays with the caller. |
| Give Press the existing release | `press_copy(&release, alt)?` | The same catalog entry. The caller gets HTML it can choose to send. |

Each row starts with its own input. Import `p7_marketing::Campaign` and `kor_data::Record` for the campaign and the poster save. The application installs its stores once. [Marketing](../marketing/README.md) accepts the picture by value, so the caller only needs a copy if it wants to retain one separately. A poster save requires a Poster store. Keeping an independent picture requires an Artwork store. A fresh preview can run without either. See the [ownership check](../poster/tests/ownership.rs) and [two different releases](../press/tests/publication.rs).

## Keep the finished print

A gallery has a brief with a headline and a subject. A campaign also carries a placement preference. The [outside test](tests/printing.rs) stores the brief and leaves the preference with Marketing. The author chooses an artist and a title for the finished print.

```rust
let brief = Brief::get(id).require().await?;
let poster = brief.generate_poster(&artist).await?;
let page = poster.render().await?;
let print = Picture::encode("Market print", &page)?.save().await?;
```

The test compares those steps with a named async function and a third spelling.

```rust
let print = Brief::get(id).require()
    .generate_poster(&artist)
    .render()
    .save_print("Market print")
    .await?;
```

Only the final page gets a new catalog entry. The test reopens the store under a fresh host, checks the exact IDs and pixels and finds no saved poster. The existing brief is still there. In the supplied case, `.poster(picture)` replaces `.generate_poster(&artist)`. All three supplied versions must render identical pixels. Repeated model calls may produce different designs.

**These methods live in the experiment.** The [application](tests/printing/steps.rs) knows how a brief turns into a poster and that a print means a named PNG. `render` alone returns pixels. The final method pays for the encode. The [manifest](Cargo.toml) and [imports](tests/printing.rs#L7-L22) show the extra requirements. The test brings `Design`, `Render` and `PrintPage` into scope. Only the test converts failures to boxed Rust errors. It checks their concrete types and recovers the original proposal on refusal.

## Where to stop

- **Need to edit after failure?** Keep `poster`. The [borrowed render](tests/printing.rs#L318) lets the author fix an empty title and try again on the same layout. A chain that consumes the only copy loses that option.
- **Need two sizes?** Keep `page`. Borrow it twice. Repeating the preview chain reads the brief twice and renders twice. The [sound experiment](../sound/tests/inspection/preview.rs) independently measures the same cost in payload reads.
- **Did the save fail?** On a known read-only refusal, the caller still has the encoded proposal and its generated ID. Retry that proposal on the intended writable host. The local model receives no second request. An uncertain commit still needs reconciliation.
- **Did a later step fail?** [Press](../press/tests/publication.rs) rejects a blank description after the original has committed. The caller can correct the description and reuse the release it still holds. One await does not join effects into a transaction.

## Run it

From the repository root, run the ordinary cases without a model service.

```sh
cargo test --locked --manifest-path poc/0/Cargo.toml -p p7-exhibit --test printing -- --nocapture
```

For the generated path, use a trusted local [Ollama](../../../adapters/kor-ai-ollama/README.md) service with `qwen3:4b-instruct` installed, or set `KOR_TEST_ARTIST` to an installed model that can return the requested structure. `KOR_TEST_OLLAMA_PORT` selects the loopback port. These commands send synthetic prompts. They do not download weights or publish the result.

```sh
cargo test --locked --manifest-path poc/0/Cargo.toml -p p7-exhibit --test printing -- --ignored --nocapture
cargo run --locked --manifest-path poc/0/Cargo.toml -p p7-exhibit
```

[Results and design decision](../../../docs/plans/prototype.md#p71-results) · [Contributor comparison](../../../docs/study/2026-12-31-intent/README.md#could-one-await-be-enough)
