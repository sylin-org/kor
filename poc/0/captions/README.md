# P6d · Find a picture by its caption

An [illustrator](../illustrator/src/lib.rs) asks a model for a shape, a color and a radius. Rust draws the answer. The artist only needs [structured answers](../../../pillars/kor-ai/README.md) and raw pixels. You can use the picture in a different application without installing a database, a PNG codec or a particular inference provider.

```rust
let icon = p6_illustrator::draw(&artist, "a vivid red circle").await?;
```

The [catalog](src/main.rs) encodes the original and uses [one decode](../assets/recipe.md) for a preview and a 224-pixel sample. A separate model call gets that sample and a question. It never sees the requested design or title. The application saves the original inline, stores the returned description and embeds only the color and shape. The background stays in the catalog.

A fresh reader asks Data for eligible IDs and searches [pgvector](../../../adapters/kor-data-pgvector/README.md) within that set. The exhibit uses a single catalog with a fixed vector space. The [search contributor](../search/src/index.rs) also exercises a resource-dependent space. It checks permission again when opening the winning ID. A search for each indexed caption must recover the exact original bytes. Two independently worded queries also report their first result. A miss there measures retrieval quality.

## Run locally

Use a trusted local [Ollama](../../../adapters/kor-ai-ollama/README.md) service with `qwen3-vl:2b-instruct` and `all-minilm:latest` installed. The example uses IPv4 loopback on port 11434. Set `KOR_TEST_OLLAMA_PORT` to select a different port. The PostgreSQL helper starts and removes a disposable pgvector instance. Run from the repository root.

```sh
python -B scripts/check_postgres.py --vector cargo run --locked --manifest-path poc/0/Cargo.toml -p p6-captions
```

The application submits only its synthetic prompts and images. It also tries an absent model and requests eight components from a 384-component model. Both must fail. CI compiles this example without starting a model server or downloading weights.

## Observations from one local run

Ollama 0.40.26 ran the instruction model (`afc393e357` digest prefix) and MiniLM (`1b226e2802`) in a disposable local model directory. The initial `qwen3-vl:2b` run exhausted the output budget. Increasing it from 512 to 2048 tokens still left a truncated reply. The connector rejected it. The instruction model completed both calls at the original limit.

With free RGB components the model requested black pixels for a blue triangle. The second call correctly read black. A search for a three-sided blue icon ranked the other picture first. Moving the palette into the renderer gave the model four ordinary color names. The next run produced red and blue centers, both paraphrases ranked the intended picture first and both exact caption searches returned distance zero. The measured intervals from the completed save to a visible index entry were 763 and 782 ms. They include captioning, embedding, the catalog write and verification queries.

The application can read the original before the index has an entry. A failed later step leaves earlier writes intact. This example uses text embeddings and a local drawing algorithm. It establishes neither direct image embeddings nor general accuracy, atomic indexing or recovery.
