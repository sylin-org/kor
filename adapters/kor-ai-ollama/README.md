# Local Ollama

`kor_ai_ollama::ollama(model)` selects one installed model. Calling `model()` returns the requested name without contacting the service. Construction starts no inference. The [AI contracts](../../pillars/kor-ai/README.md) let an application choose separate models for answers and embeddings.

`answer` sends the prompt, an optional image and the requested type's JSON schema to `/api/chat`. It asks for one complete reply at temperature zero with a 512-token prediction limit. The caller receives a deserialized value. `embed` sends one text to `/api/embed` with truncation disabled. It accepts one finite, nonzero vector of the requested dimension. Both operations check the returned model name.

The connector uses `http://127.0.0.1:11434` by default. Use `ollama(model).at_port(port)` to select another port on the same loopback address. It disables proxies, refuses redirects and makes no model downloads. Use a trusted local daemon configured to run the selected models locally. The daemon controls any further network access. Each call has a three-second connection timeout, a three-minute overall HTTP timeout and a 2 MiB response limit. Errors exclude prompts, image data and response bodies.
