# PoC 0 / P7 · A sound recording as a field

An inspection station records a calibration signal. Its operator wants the runs longer than a quarter of a second. The [application](tests/inspection.rs) embeds a [recording](src/lib.rs) and asks about its duration.

```rust
use kor::prelude::*;
use kor_data::Record;
use p7_sound::Recording;

#[entity]
struct Inspection {
    id: i64,
    signal: Recording,
}

# async fn durations() -> Result<Vec<u64>, kor_data::Error> {
Inspection::query(|i| i.signal.duration_us > 250_000)
    .select(|i| i.signal.duration_us)
    .all()
    .await
# }
```

The sound author chose a narrow WAV format, mono 16-bit PCM with a standard 44-byte header. `Recording::from_wav` counts complete sample frames and computes whole microseconds from the sample rate. The only duplicated fact is duration. Storing it beside the original `Blob` lets the database answer the question without decoding audio. A caller can edit these public fields independently, so `samples().await` checks the duration again before returning signed samples.

The host chooses inline storage or binds a file library to `i.signal.bytes`. The application uses the same query in both cases. At 8 kHz, 2,000 samples land exactly on the boundary and 2,001 cross it. A fresh host reopens the qualifying signal and compares every byte and sample. Replacing its file with a 16 kHz recording creates a new object and leaves the earlier one for cleanup.

An [inspector](tests/inspection/archive.rs) can also offer a default archive. `copy_blob!(self, signal.bytes, preferring preference).await?.insert().await` returns an `Inspection` after a strict insert. The operator's choice wins. On a duplicate key the inspector gets the whole inspection back, corrects the ID and saves the prepared copy under a different host default. The test checks the original library and reopens the samples.

The contributor depends directly on `kor` and `kor-data`. Database and file adapters belong to the tests. The existing `#[value]` and `Blob` contracts needed no upstream edits, audio registration or conversion between packages. Media is absent from both dependency graphs.

Run the first command for SQLite and the second to include a disposable PostgreSQL 17 instance through Docker.

```sh
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p7-sound
python -B scripts/check_postgres.py cargo test --frozen --manifest-path poc/0/Cargo.toml -p p7-sound --features postgres
```
