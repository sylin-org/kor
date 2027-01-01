# Two outside experiments with ordinary futures

**Historical results.** The sketch below uses the current plain entity result. It has not been rerun in that form. The measured results concern the [original experiment](https://github.com/sylin-org/kor/blob/54586ae2d500a560992a6a087a055b313c6fb91e/docs/study/2026-12-31-intent/pipeline-probe.md).

[Design review](async-pipelines.md) · [P7.1](../../plans/prototype.md#p71-write-the-first-attempt)

**31 December 2026.** A temporary package called `paper` provided three extension traits. An integration test imported them through public APIs. Both tests ran with real file-backed SQLite, real PNGs and a file library on Windows with Rust 1.89.0 and 1.100.1. Stable Clippy checked all targets of the package. The traits below exist only in this experiment. No KoR API, model, adapter or macro changed.

| Question | Observation |
| --- | --- |
| Can a caller compose before an application is running? | The test builds a preview outside the execution scope before the poster row exists, saves the poster and then polls the preview in that host. It sees the row. The 256 × 320 result matches the bytes from the explicit render and resize. |
| Does a new producer need to know about the extension? | `reprint` returns an opaque future. An unrelated PNG decoder borrows bytes and a local `Cell`. Both accept `.thumbnail`. Dropping the unpolled decoder performed zero reads. The awaited one ran once. A successful 24 × 16 input gave a 12 × 8 result. |
| Which failure wins? | A missing record, an empty title and an invalid PNG each preserve the earlier error even with a zero limit. A valid PNG with a zero limit yields the resize error. |
| Does the idea transfer outside Media? | The file library directory was absent after constructing the read. An independent publisher wrote the object. Polling the read recovered the bytes. Asking for an absent version returned `NotFound`. |

Both compilers also rejected two edits separately with `E0599`. Remove the `RenderSaved` import from the consumer. Then restore it and replace `Poster::require(id)` with `Poster::find(id)` on the `let preview` line. The first failure shows the cost of trait discovery. The second protects the difference between a required poster and an optional one.

The experiment checks a linear read and an unrelated consumer. It leaves in-flight cancellation, borrowed results that outlive their owner, operation retries, recovery of a refused write, name conflicts and generated extensions open. The proposed Campaign chain and any model inference are outside these tests.

## Repeat locally

Use the current KoR checkout including the [P7 poster](../../../poc/0/poster/Cargo.toml). The following Python 3 snippet extracts the three listings below into a fresh temporary directory and runs their tests. Run it with `python -B` from the repository root. It assumes both Rust toolchains are installed and the dependencies are cached. The temporary package uses absolute paths and a local alias `art` for the nested workspace's Poster dependency. The first unaliased test manifest encountered Cargo workspace inheritance errors when resolving the nested package alongside root packages.

```python
from pathlib import Path
import os, subprocess, tempfile

root = Path.cwd().resolve()
doc = (root / "docs/study/2026-12-31-intent/pipeline-probe.md").read_text(encoding="utf-8")
fence = chr(96) * 3
def listing(lang, index):
    return doc.split(fence + lang + "\n")[index].split(fence)[0]

(root / "target").mkdir(exist_ok=True)
with tempfile.TemporaryDirectory(dir=root / "target", prefix="future-doc-") as tmp:
    d = Path(tmp)
    (d / "src").mkdir()
    (d / "tests").mkdir()
    manifest = listing("toml", 1).replace("ROOT/", root.as_posix() + "/")
    (d / "Cargo.toml").write_text(manifest, encoding="utf-8")
    (d / "Cargo.lock").write_bytes((root / "poc/0/Cargo.lock").read_bytes())
    (d / "src/lib.rs").write_text(listing("rust", 1), encoding="utf-8")
    (d / "tests/use_it.rs").write_text(listing("rust", 2), encoding="utf-8")
    env = dict(os.environ, CARGO_TARGET_DIR=str(root / "target"), RUSTFLAGS="-Dwarnings")
    for tc in ("+1.89.0", "+stable"):
        subprocess.run(["cargo", tc, "test", "--offline", "--test", "use_it"],
                       env=env, cwd=d, check=True)
```

### Manifest

```toml
[workspace]
[package]
name = "paper"
edition = "2024"
rust-version = "1.89"
version = "0.0.0"
publish = false

[dependencies]
kor-data = { path = "ROOT/pillars/kor-data", features = ["blob"] }
kor-media = { path = "ROOT/pillars/kor-media", features = ["library"] }
art = { package = "p7-poster", path = "ROOT/poc/0/poster" }
kor-storage = { path = "ROOT/pillars/kor-storage" }

[dev-dependencies]
kor-storage-file = { path = "ROOT/adapters/kor-storage-file" }
futures-executor = "0.3"
kor = { path = "ROOT/core/kor", default-features = false }
kor-data-relational = { path = "ROOT/families/kor-data-relational", features = ["blob"] }
p1-relational = { path = "ROOT/poc/0/relational" }
```

## The extension author

The library owns its traits. The operations they call belong to [Poster](../../../poc/0/poster/src/lib.rs#L35-L51), [Media](../../../pillars/kor-media/src/lib.rs#L10-L37) and [Storage](../../../pillars/kor-storage/src/lib.rs#L114-L130). Notice the difference between a stage that can propagate `io::Error` directly and one that preserves an arbitrary producer's failure. These local enums make that cost visible.

```rust
#![forbid(unsafe_code)]

use art::{Poster, RenderError};
use kor_data::Error;
use kor_media::{Image, ImageError, thumbnail};
use kor_storage::{Library, Version};
use std::io;

type Loaded = Result<Poster, Error>;

#[derive(Debug)]
pub enum PrintError {
    Load(Error),
    Render(RenderError),
}

pub trait RenderSaved: Future<Output = Loaded> + Sized {
    fn render(self) -> impl Future<Output = Result<Image, PrintError>> {
        async move {
            let poster = self.await.map_err(PrintError::Load)?;
            poster.render().await.map_err(PrintError::Render)
        }
    }
}

impl<F: Future<Output = Loaded>> RenderSaved for F {}

#[derive(Debug)]
pub enum PreviewError<E> {
    Input(E),
    Resize(ImageError),
}

pub trait Preview<E>: Future<Output = Result<Image, E>> + Sized {
    fn thumbnail(self, limit: u32) -> impl Future<Output = Result<Image, PreviewError<E>>> {
        async move {
            let page = self.await.map_err(PreviewError::Input)?;
            thumbnail(&page, limit).map_err(PreviewError::Resize)
        }
    }
}

impl<F, E> Preview<E> for F where F: Future<Output = Result<Image, E>> {}

pub trait ReadVersion: Future<Output = io::Result<Library>> + Sized {
    fn read(self, version: Version) -> impl Future<Output = io::Result<Vec<u8>>> {
        async move { self.await?.read(version).await }
    }
}

impl<F: Future<Output = io::Result<Library>>> ReadVersion for F {}
```

## The consumer

The caller can keep intermediate values, return a pipeline to someone else or put the whole computation in one scope. The temporary integration test used this code.

```rust
#![forbid(unsafe_code)]

use art::{Picture, Poster, PosterId, RenderError};
use futures_executor::block_on;
use kor::App;
use kor_data::{Error, Manage, Record};
use kor_media::{GenericImageView, Image, ImageError, RgbaImage, png, thumbnail};
use kor_storage::Version;
use paper::{Preview, PreviewError, PrintError, ReadVersion, RenderSaved};
use std::cell::Cell;

async fn upload(bytes: &[u8], reads: &Cell<u32>) -> Result<Image, ImageError> {
    reads.set(reads.get() + 1);
    png::decode(bytes)
}

fn reprint(id: PosterId) -> impl Future<Output = Result<Image, PrintError>> {
    Poster::require(id).render()
}

#[test]
fn compose() -> Result<(), Box<dyn std::error::Error>> {
    let pixels: Image = RgbaImage::from_raw(24, 16, [9, 50, 204, 255].repeat(24 * 16))
        .unwrap()
        .into();
    let bytes = png::encode(&pixels)?;
    let reads = Cell::new(0);
    let deferred = upload(&bytes, &reads).thumbnail(12);
    assert_eq!(reads.get(), 0);
    drop(deferred);
    assert_eq!(reads.get(), 0);
    let small = block_on(upload(&bytes, &reads).thumbnail(12)).unwrap();
    assert_eq!(reads.get(), 1);
    assert_eq!(small.dimensions(), (12, 8));
    assert!(matches!(
        block_on(upload(&[], &reads).thumbnail(0)),
        Err(PreviewError::Input(_))
    ));
    assert!(matches!(
        block_on(upload(&bytes, &reads).thumbnail(0)),
        Err(PreviewError::Resize(_))
    ));

    let home = p1_relational::scratch()?;
    let db = p1_relational::sqlite(home.path());
    let table = db.table::<Poster>()?;
    block_on(table.ensure())?;
    let app = App::builder().store(table).build()?;
    let poster = Poster::new("Market", Picture::from_png("Sky", bytes)?);
    let id = poster.id;
    let expected = thumbnail(&block_on(poster.render())?, 320)?;
    let preview = Poster::require(id).render().thumbnail(320);
    block_on(app.scope(poster.save()))??;
    let actual = block_on(app.scope(preview))?.unwrap();
    assert_eq!(actual.dimensions(), (256, 320));
    assert_eq!(actual.as_bytes(), expected.as_bytes());
    let wrapped = block_on(app.scope(reprint(id).thumbnail(320)))?.unwrap();
    assert_eq!(actual.as_bytes(), wrapped.as_bytes());

    let missing = Poster::require(PosterId::fresh()).render().thumbnail(0);
    assert!(matches!(
        block_on(app.scope(missing))?,
        Err(PreviewError::Input(PrintError::Load(Error::Unavailable)))
    ));
    let mut edit = block_on(app.scope(Poster::require(id)))??;
    edit.title.clear();
    block_on(app.scope(edit.save()))??;
    assert!(matches!(
        block_on(app.scope(reprint(id).thumbnail(0)))?,
        Err(PreviewError::Input(PrintError::Render(
            RenderError::EmptyTitle
        )))
    ));
    home.close()?;
    Ok(())
}

#[test]
fn retrieve() -> Result<(), Box<dyn std::error::Error>> {
    let home = p1_relational::scratch()?;
    let root = home.path().join("pictures");
    let key = Version(1);
    let bytes: &[u8] = b"original";
    let pending = kor_storage_file::open(&root).read(key);
    assert!(!root.exists());
    let library = block_on(kor_storage_file::open(&root))?;
    block_on(library.publish(key, bytes))?;
    drop(library);
    assert_eq!(block_on(pending)?, bytes);
    let missing = block_on(kor_storage_file::open(&root).read(Version(2))).unwrap_err();
    assert_eq!(missing.kind(), std::io::ErrorKind::NotFound);
    home.close()?;
    Ok(())
}
```
