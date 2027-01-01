# Where representation belongs

The application chooses an operation and the audience. A gateway knows the protocol and can interpret an accepted representation. A custom handler can use a normal query, add a field for this audience and return the result.

If an author writes a custom mask, a later serializer should preserve the chosen text. A caller sending a value has only the permissions granted by that operation. See [developer sovereignty](../../architecture/developer-sovereignty.md).

[Original study at `54586ae`](https://github.com/sylin-org/kor/blob/54586ae2d500a560992a6a087a055b313c6fb91e/docs/study/2026-12-29-preliminary/kor-serving-pipelines-and-extensions-review.md) · [Study index](README.md)
