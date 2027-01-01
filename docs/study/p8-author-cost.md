# P8 · What the next author has to know

[Prototype review](../plans/prototype.md#p8--remove-the-examples-and-account-for-the-machinery) · [Direct Rust](p0-direct-rust.md) · [First attempts](2026-12-31-intent/README.md#could-one-await-be-enough)

## What can an independent author express now?

The earlier comparison asked to rename a document, keep its bytes and detect competing edits. The following lines express the rename. Detecting competing edits is an additional application requirement.

```rust
let mut document = Document::require(id).await?;
document.title = "Minutes".into();
document.save().await?;
```

The [P2 caller](../../poc/0/placement/README.md) supplies the document ID and the new title. The [P0 caller](../../poc/0/direct/document/src/main.rs) also passes the revision because the example explicitly requested detection of competing edits. The original P2 measurement covered an earlier contract. An ordinary save alone does not meet that additional request, so the old counts cannot establish equivalent behavior for the current API.

“Give me a smaller PNG and keep the original.” Both callers choose the bound and destination. [Media](../../pillars/kor-media/src/lib.rs) supplies fit and filtering. With pixels, call `thumbnail(&source, 6)?`. With PNG bytes, decode once and encode each desired result. A KoR CLI would still parse arguments and create a fresh file like the [direct program](../../poc/0/direct/thumbnail/src/main.rs).

| Source examined | Rust files | Imports | Direct dependencies | What remains visible |
| --- | ---: | ---: | ---: | --- |
| P0 document CLI | 1 | 4 | 1 | SQLite mapping, parameters, revision comparison and increment, conflicts and file handling. |
| [P2 document and binding](../../poc/0/placement/src/lib.rs) | 1 | 2 | [4 inline, 6 external](../../poc/0/placement/Cargo.toml) | `entity`, `Blob`, relational mapping and an optional library for `content`. |
| P0 thumbnail CLI | 1 | 7 | 1 | PNG codec, clamping, filter and file handling. |
| [Media PNG example](../../pillars/kor-media/src/lib.rs) | 1 | 1 | [1](../../pillars/kor-media/Cargo.toml) | One example in the library docs. The caller selects sizes and which result to encode. |

At `97632ff`, count one manifest per package, each line starting with `use ` once and direct normal dependencies only. The PNG example counts the snippet’s import and the caller’s dependency on Media. Full CLI totals include work these excerpts omit.

The [P2 host example](../../poc/0/placement/README.md) adds four imports. The host chooses a database, approves creation, binds the table with `Manage` and runs the edit in scope. `Record` supplies the lookup. The [restart test](../../poc/0/placement/tests/placement.rs) also needs an executor and a provider fixture. It measures zero payload reads for the rename and one when opening the bytes. Moving the field to a library leaves the edit unchanged.

## What machinery can we remove?

The [P1 records](../../poc/0/records/Cargo.toml) and [P2 placement](../../poc/0/placement/Cargo.toml) manifests and library sources were unchanged between P7.1 and P7.3. The [direct Todo submission](../../poc/0/relational/tests/records.rs) still accepts `Todo::save` as the operation. The completion rule and rejected proposal survive removing the helper.

The [print trial](../../poc/0/exhibit/tests/printing.rs) imported three [local traits](../../poc/0/exhibit/tests/printing/steps.rs) to chain futures. A named async function kept the same calls with zero forwarding traits. The [recording trial](../../poc/0/sound/tests/inspection/preview.rs) likewise needed no extension to reuse decoded samples. Neither experiment justifies a framework scheduler.

From `5b492f3` through [P7.1](../plans/prototype.md#p71-results) at `448e63a`, the new consumers required zero production changes in Core, pillars, families or adapters. Through `97632ff`, [P7.2](../plans/prototype.md#p72-results) and [P7.3](../plans/prototype.md#p73-results) together changed four production Rust files in Data, one in Media and five in Relational. Core and adapters stayed unchanged.

| P7 author | Files | Imports | Direct dependencies | Author's choice and inherited behavior |
| --- | ---: | ---: | ---: | --- |
| [Poster](../../poc/0/poster/src/lib.rs) | 2 | 6 | 4 | Lettering and layout. Media opens the picture. Entity supplies identity. |
| [Marketing](../../poc/0/marketing/src/lib.rs) | 1 | 5 | 4 | Render first, save the original and retain failures. Data resolves the gallery preference. |
| [Press](../../poc/0/press/src/lib.rs) | 1 | 5 | 3 | Description, escaping and HTML. Reuse the page and original ID after shutdown. |
| [Sound](../../poc/0/sound/src/lib.rs) | 1 | 3 | 3 | WAV validation and duration. `Blob` handles bytes and LinqR can query duration. |
| [Exhibit](../../poc/0/exhibit/src/main.rs) | 1 | 10 | 10 | Select the artist, encode a picture and bind a catalog. Marketing accepts the same input from a file. |
| [Studio](../../poc/0/studio/README.md) | 3 | 16 | 2 to 5 | Tests only. The [manifest](../../poc/0/studio/Cargo.toml) adds four test dependencies. The host selects participation, runtime and store. |

## What infrastructure knowledge still leaks?

Only [Marketing's manifest](../../poc/0/marketing/Cargo.toml) changed among the existing P7 contributors after P7.1. It promoted `kor` from test use to a fourth normal dependency for `module()`. Calling `campaign.render_and_save_original(picture).await?` still needs no Data trait. A [first reader](2026-12-31-intent/README.md#could-one-await-be-enough) expected to pass a store. The host still chooses the `Artwork` binding and when to verify it. Discovery also depends on the Cargo alias. [Poster](../../poc/0/poster/Cargo.toml) and [Sound](../../poc/0/sound/Cargo.toml) both declare `linqr` for generated code without using it directly in their source.

| Adapter | Files | Imports | Direct dependencies | What the adapter author must know |
| --- | ---: | ---: | ---: | --- |
| [SQLite](../../adapters/kor-data-sqlite/src/lib.rs) | 1 | 5 | 2 | File connection, strict schema inspection and value conversion. |
| [PostgreSQL](../../adapters/kor-data-postgres/src/lib.rs) | 1 | 5 | 3 | Server connection, catalog checks, native types and error codes. Both SQL adapters implement [Session](../../families/kor-data-relational/src/lib.rs) and inherit mapping and transaction ownership. |
| [MongoDB](../../adapters/kor-data-mongodb/src/lib.rs) | 4 | 26 | 6 | BSON, native catalog and conditional writes. [Document](../../families/kor-data-document/README.md) supplies layout and compiled questions. |
| [pgvector](../../adapters/kor-data-pgvector/src/lib.rs) | 1 | 5 | 4 | Native ranking over permitted IDs. [Space](../../families/kor-data-vector/src/lib.rs) binds the dimension, key and tenant. |
| [File storage](../../adapters/kor-storage-file/src/lib.rs) | 2 | 14 | 4 | Publication, locks and optional native copy. [Storage](../../pillars/kor-storage/src/lib.rs) supplies streamed copy. |
| [Ollama](../../adapters/kor-ai-ollama/src/lib.rs) | 1 | 6 | 7 | Translate [Answer and Embed](../../pillars/kor-ai/README.md) into requests and validate replies. The caller chooses the model and fields. |

The last two tables count Rust files under `src` except `tests.rs`, or all three Studio test files.

[One recording](../../poc/0/sound/tests/inspection/archive.rs) illustrates two kinds of repetition for [M0.3](../plans/delivery.md#composition-in-m03). The inspector names `signal.bytes` to copy it. The host names it to choose placement. Those are separate decisions. P8 removed a redundant catalog construction. The host keeps the table through `ensure` and hands it to `store`. The second host still makes its own choice.

## Verification record

The [opening comparisons](../plans/prototype.md#what-would-convince-us) ran on Windows x86-64 with Rust 1.100.1 and LinqR 0.4.1. The database helpers created disposable local servers. The fault checks changed copied sources only. The real artist used Ollama 0.40.26 with `qwen3:4b-instruct` on loopback.

| Comparison | Observed result | Deliberate break |
| --- | --- | --- |
| [Data alone](../../poc/0/relational/tests/records.rs) | On file-backed SQLite 3.55.0 and PostgreSQL 17.12, the same proposal failed in tenants 11 and 12. The direct method and helper both recovered the proposed key. | Replacing validation with an empty policy admitted an untitled completed Todo. Dropping the single assembled input let a conflicting factory pass startup. |
| [One family, two engines](../../poc/0/placement/tests/placement.rs) | The document passed create, rename, replace and reopen across processes, inline and with Storage. SQLite alone, PostgreSQL alone and the combined build all ran. | A PostgreSQL-only build originally pulled in `rusqlite`. Checking only column shape missed a conflicting writer. Skipping content publication broke the restart test. |
| [Document family](../../poc/0/document/tests/records.rs) | The original experiment used MongoDB 9.0.9 on an authenticated single-member replica set without a SQL adapter. | Its original mutation tested a write condition specific to that experiment. Retest any application that explicitly asks for that condition. |
| [Two capabilities on PostgreSQL](../../poc/0/colors/tests/gallery/vector.rs#L100) | Ordinary records ran without pgvector. On PostgreSQL 17.12 with pgvector 1.0.0 the three nearest permitted results matched direct ranking. | Forcing the ranking query to use tenant zero kept key 14 but gave tenant 7 a distance of 1.06066 instead of 0. Verify the source of computed values as well as IDs. |
| [Previews](../../poc/0/previews/tests/publication.rs) and [Marketing](../../poc/0/marketing/tests/publish.rs) | Preview published the winning 320 × 160 image. A new copy of the press original followed the proofs default. A new reader with a different default reopened all four originals by ID, byte version and pixels. | A 160-pixel bound returned 160 × 80. Dropping Marketing’s preference broke the physical library check even though the pixels still matched. |

### Repeat the checks

From the repository root, use the cached dependencies and the images listed by the [PostgreSQL](../../scripts/check_postgres.py) and [MongoDB](../../scripts/check_mongodb.py) helpers.

```sh
cargo test --frozen --manifest-path poc/0/direct/Cargo.toml --workspace
python -B scripts/check_prototype.py --mutate --postgres --mongodb
python -B scripts/check_postgres.py cargo test --frozen --manifest-path poc/0/Cargo.toml -p p6-colors
python -B scripts/check_postgres.py --vector cargo test --frozen --manifest-path poc/0/Cargo.toml -p p6-colors --features vector
python -B scripts/check_postgres.py cargo test --frozen --manifest-path poc/0/Cargo.toml -p p6-previews -p p6-live --all-features
python -B scripts/check_postgres.py cargo test --frozen --manifest-path poc/0/Cargo.toml -p p7-poster -p p7-marketing -p p7-press -p p7-exhibit -p p7-studio -p p7-sound --all-features
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p7-exhibit --test printing -- --ignored --exact local_artist
python -B scripts/check_bootstrap.py
python -B scripts/check_subtraction.py
```

[The prototype script](../../scripts/check_prototype.py) copies the framework and nine P1 and P2 packages into a temporary workspace. It checks for dependency changes and paths escaping the copy. With both database flags, the script checked nine Cargo trees including test dependencies. All 18 positive test commands passed. All 12 deliberate faults compiled and failed the intended test. The script restores the original source between faults. The vector, preview and campaign probes above were separate experiments in disposable copies.

To repeat those three faults, change one expression in a copy and run its individual test before and after. Drop the copy between experiments.

| Change in the copy | Test from the repository root |
| --- | --- |
| In [pgvector](../../adapters/kor-data-pgvector/src/lib.rs), replace `WHERE tenant = $1 AND key` with `WHERE tenant = ($1::bigint * 0) AND key`. | `python -B scripts/check_postgres.py --vector cargo test --offline --manifest-path poc/0/Cargo.toml -p p6-colors --features vector --test gallery -- --exact gallery` |
| In [Previews](../../poc/0/previews/src/lib.rs), use `thumbnail(&image, 160)`. | `cargo test --offline --manifest-path poc/0/Cargo.toml -p p6-previews --test publication` |
| In [Marketing](../../poc/0/marketing/src/lib.rs), use `save_preferring(None)`. | `cargo test --offline --manifest-path poc/0/Cargo.toml -p p7-marketing --test publish` |

**Removing the optional syntax.** In a separate copy, remove `Design`, `Render` and `PrintPage` from [steps](../../poc/0/exhibit/tests/printing/steps.rs) and their imports from [printing](../../poc/0/exhibit/tests/printing.rs). Use `steps::print` and `steps::generate_print` in place of the chains. Keep the explicit controls, await the borrowed layout’s render before passing the page to `save_print`, and keep all trace and failure assertions. In [the audio trial](../../poc/0/sound/tests/inspection/preview.rs), remove `Preview` and its `Signal` helper. Await the lookup first and call `recording.samples()` on the result. Keep the source and decoding errors distinct.

```sh
cargo test --offline --locked --manifest-path poc/0/Cargo.toml -p p7-exhibit --test printing
cargo test --offline --locked --manifest-path poc/0/Cargo.toml -p p7-exhibit --test printing -- --ignored --exact local_artist
cargo test --offline --locked --manifest-path poc/0/Cargo.toml -p p7-sound --test inspection
python -B scripts/check_postgres.py cargo test --offline --locked --manifest-path poc/0/Cargo.toml -p p7-sound --test inspection --features postgres
```

All four supplied-input cases passed. The real artist case added a draw and original encode per generated print. A missing model stopped after lookup and draw. Retrying the refused proposal issued no new draw. Sound passed three cases on SQLite and four in the combined build. Two analyses reused one decode. Each fresh lookup added one payload read.

**Limits.** Rust 1.89.0 also passed the all-feature workspace, P7 contributors, PostgreSQL-only placement with files and the foundation checks. The full reduced matrix ran on stable. The checks establish separate stores in separate hosts. Dynamic routing within one host, branch requirements, protocol publication, retrieval quality and independent human first-use evidence remain open.
