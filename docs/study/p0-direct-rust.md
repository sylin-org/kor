# P0 · What a direct Rust caller has to know

[Programs and reproduction commands](../../poc/0/direct/README.md) · [Prototype plan](../plans/prototype.md) · [Capability families](../architecture/capability-families.md)

The two changes to carry through P8 are renaming a document without losing someone else's edit or its bytes, and producing a smaller PNG while preserving the original. The two callers can already do this in a few lines of Rust. A new layer has to remove decisions that would otherwise recur across applications or contributors.

## Dependencies

```mermaid
flowchart LR
    DOC["p0-document"] --> R["rusqlite 0.44.0"] --> SQL["libsqlite3-sys 0.41.0 · bundled SQLite"]
    PIC["p0-thumbnail"] --> I["image 0.25.10 · PNG enabled"] --> PNG["png 0.18.1"]
```

The [lockfile](../../poc/0/direct/Cargo.lock) covers both commands. Check each program separately. Counting distinct package versions in normal and build dependencies, excluding the program itself, gives 11 for the document and 17 for the thumbnail. Neither includes the other library. The only direct test dependency in each package is `tempfile`.

## What to compare

Count production files and `use` statements in each binary, then count the decisions the next author needs to recover. Keep CLI parsing and file safety visible in the comparison if the KoR caller still owns them. The counts below describe these particular tasks. They are not a measure of code quality.

| Change | Direct Rust | Facts the next author must recover |
| --- | --- | --- |
| [Rename a document](../../poc/0/direct/document/src/main.rs) | One production file, four `use` statements, one direct library. | The caller chooses the key, new title and observed revision. The implementation must know the table and column mapping, SQL parameter order, conflict handling, revision increment and how to preserve the binary column. |
| [Make a smaller PNG](../../poc/0/direct/thumbnail/src/main.rs) | One production file, seven `use` statements, one direct library. | The caller chooses the size bound and destination. The implementation must know how to decode, fit without enlarging, select a filter, inspect the result and encode a new file. |

The document key and revision appear in both the read and write paths. The default revision and the increment live in separate SQL statements. Renaming should eventually ask the author for only the new title once a tracked document is in hand. The business key in this example is a string. A generated key is a separate P1 case.

The thumbnail function already takes a borrowed image and returns another image. Its caller can change the destination independently. Decoding and encoding both name the format. The question for Media is whether a second author can use the same decoded pixels with a different output choice without inheriting a filesystem, database or host.

## Evidence and limits

The [document tests](../../poc/0/direct/document/tests/document.rs) ran against bundled SQLite 3.55.0. Disposable changes replaced a duplicate, removed the expected revision comparison and erased the bytes on rename. Each made the relevant process test fail.

The [thumbnail tests](../../poc/0/direct/thumbnail/tests/thumbnail.rs) use real PNG input and output. At a six-pixel bound, 12 by 8 and 8 by 12 became 6 by 4 and 4 by 6. An image already within the limit kept every pixel. Passing the original into the encoder in a disposable copy failed the dimensions check. Keeping four corner samples is enough to detect a flipped or empty result in these fixtures. It does not establish color accuracy for arbitrary profiles or filtering quality for all images.

These are direct synchronous programs. KoR's future persistence contract still needs asynchronous application operations, independent providers and reusable family behavior. P0 establishes no adapter or production readiness claim.
