# Ask for the result you need

Declare the answer as a Rust type. Choose a model that can read the supplied input. A second model can embed the text you choose to keep.

```rust,ignore
use kor_ai::{Answer, Embed, Vector};

#[derive(serde::Deserialize, schemars::JsonSchema)]
struct Label {
    subject: String,
    color: String,
}

let label: Label = vision.describe(&png, "Identify the subject and its main color.").await?;
let point: Vector<1024> = text.embed(&label.subject).await?;
```

The application chooses what to ask and which fields to index. A connector translates the response schema, reads the typed result and checks the embedding dimension. Only the application can judge whether the subject is correct. The [local connector](../../adapters/kor-ai-ollama/README.md) supplies both operations. Neither role requires Media, a record store, a vector index or an application host.
