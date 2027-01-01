# What did the first save ask for?

A first reading of `todo.save().await?` suggests persistence by identity. Asking for a duplicate to be an error expresses additional intent. A framework can supply identity without forcing the caller to construct a persistence object.

One Rust constraint survives any spelling. A struct literal must initialize every field the expanded struct contains. See the [construction study](kor-revision-7-findings.md#construction).

[Original study at `54586ae`](https://github.com/sylin-org/kor/blob/54586ae2d500a560992a6a087a055b313c6fb91e/docs/study/2026-12-29-preliminary/KoR-application-experience-review.md) · [Study index](README.md)
