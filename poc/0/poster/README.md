# P7 · Make a poster

Give the [poster](src/lib.rs) a headline and a picture. Rendering borrows both. The caller decides whether to keep the picture independently or save the poster with its own artwork.

```rust
# async fn exhibit(picture: p7_poster::Picture) -> Result<(), Box<dyn std::error::Error>> {
use kor_data::Record;
use p7_poster::Poster;

let poster = Poster::new("North & South", picture);
let work = poster.artwork.save().await?;
let print = poster.render().await?;
let saved = poster.save().await?;
# Ok(())
# }
```

A fresh picture can come from any PNG producer. Render it in memory without a host. To save the artwork independently, bind Media's `Artwork` to a store. To keep the whole composition, bind `Poster`. The last line stores the headline and original picture. The rendered print remains available to the caller.

## What the contributor chose

The Poster author supplies the page design, lettering, and ownership of the picture. The 864 × 1080 page fits the entire image on a dark mat, preserving its proportions. A two-color rule separates the picture from the headline. The poster uses the same `image` crate as [Media](../../../pillars/kor-media/README.md) for resizing and alpha compositing.

The original [five-by-seven alphabet](src/lettering.rs) displays ASCII letters in capitals, digits, spaces and `.,!?:'-+/&`. Headlines longer than 20 characters wrap at a space into two balanced lines of at most 20 characters each. Empty, unsupported and oversized titles produce distinct `RenderError` values before rendering opens the picture. The stored title retains its original spelling.

The author used `#[entity]` and `kor::new!` for identity, Media's public `Picture` for both ownership and independent publication, and [Data](../../../pillars/kor-data/README.md) for ordinary saves. No upstream code, macro cases, field conversions or private registration hooks were needed. The host chooses the stores. Database drivers appear only in the tests.

## Check the ownership boundary

The [SQLite test](tests/ownership.rs) renders before and after saving the picture. Fresh artwork shares the original encoded allocation while receiving a fresh artwork ID and a separate ID for the saved bytes. A reopened picture must read its bytes for the independent save. A second host can save it even with read-only access to posters. Before editing the title, the test checks the poster’s title and original object ID. A fresh host reopens both works and the edited poster.

```sh
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p7-poster
```
