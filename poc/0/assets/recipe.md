# P6a · Use two views of one image

The [recipe](src/lib.rs) borrows decoded pixels. The caller chooses the second view and decides whether to keep the first.

```rust
let original = png::decode(bytes)?;
let views = recipe(&original, overview)?;
let picture = Picture::encode("Thumbnail", &views.preview)?;
let work = picture.save().await?;
```

In the [example](examples/recipe.rs), pass `detail` instead of `overview` to inspect the center at its original resolution. Stop after `recipe` to use both images in memory. Only the last line needs a catalog.

Run from the repository root.

```sh
python -B scripts/measure_recipe.py
python -B scripts/measure_recipe.py --storage
```

The [runner](../../../scripts/measure_recipe.py) first builds without Storage. It supplies a borrowed PNG, then reopens the same artwork from SQLite. The second command also builds with Storage and repeats the reopened cases using a file library. Add `--release` for optimized builds.

Each case runs in a fresh process. A separate process creates the fixture. Another reopens the saved thumbnail and compares every pixel with an independent resize. The two cases that stop before saving leave the catalog with just the original.

## What the numbers mean

In two Windows debug runs with Rust 1.89, one 2,462,195-byte PNG decoded into 8,388,608 bytes of RGBA pixels. The 320 × 160 preview occupied 204,800 bytes. The caller chose either an 8,192-byte overview or a 4,096-byte crop. Only the preview was saved, as a 75,898-byte PNG.

| Input | Managed opens | PNG decodes | Estimated PNG copies before saving | Additional copies to save | Process peak |
| --- | ---: | ---: | ---: | ---: | ---: |
| Supplied bytes | 0 | 1 | 0 | Skipped | 21.3–21.4 MiB |
| Reopened inline | 1 | 1 | 2 | 2 | 25.1 MiB |
| Reopened file | 1 | 1 | 1 | 1 | 25.4–26.1 MiB |

- `managed_opens` counts calls to open the original blob. The [driver observer](tests/observe/mod.rs) checks zero payload selections before that call and one overall. Reading the supplied fixture into the caller's buffer uses an ordinary file read. File descriptors and library metadata reads are outside this count.
- `decodes` counts calls to the public PNG decoder. The analysis callback checks that it received the same borrowed image. The reported pixel sizes describe the resulting buffers. They exclude temporary resize and codec allocations.
- The copy estimate counts full encoded buffers at identified Rust boundaries. Reads convert a vector to shared bytes. Encoding the saved picture does the same. Inline placement also copies the [SQLite result](../../../adapters/kor-data-sqlite/src/lib.rs) into a vector and builds a [SQL parameter](../../../families/kor-data-relational/src/content.rs) on save. The example checks that the fresh picture and saved proposal share their encoded allocation. The estimates exclude file I/O, reallocations, the codec and internal database copies.
- `peak_bytes` covers the whole child process, including fixture input and any host setup. The runner reads the Windows peak working set or Linux and macOS peak resident set where available. Values vary between runs. They cannot isolate the recipe's heap use.
