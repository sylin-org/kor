# Compiler boundaries for entity declarations

An attribute macro sees the item it expands. Code generated for a model and for an independent consumer can rely on public traits and ordinary Rust resolution. The expansion cannot read the compiler’s symbol table for the entire workspace.

## 2. One key spelling and cross-crate inverse joins (`KOR-ADR-007`, `KOR-ADR-008`)

Two references to the same target can have distinct roles. An assignee and a reporter can both reference Agent. A reverse traversal needs enough information to distinguish them. Check the generated names with types in different crates.

[Original study at `54586ae`](https://github.com/sylin-org/kor/blob/54586ae2d500a560992a6a087a055b313c6fb91e/docs/study/2026-12-29-preliminary/kor-revision-6-review.md) · [Study index](README.md)
