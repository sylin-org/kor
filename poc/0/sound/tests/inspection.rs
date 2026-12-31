#![forbid(unsafe_code)]

#[path = "inspection/archive.rs"]
mod archive;
#[path = "inspection/preview.rs"]
mod preview;

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Destination, Error, Manage, Record};
use kor_data_relational::{Database, Table};
use p7_sound::Recording;
use std::path::Path;

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[entity]
struct Inspection {
    id: i64,
    signal: Recording,
}

// A calibration signal with irregularly spaced impulses of both polarities.
fn pulses(count: usize) -> Vec<i16> {
    let mut samples = vec![0; count];
    for offset in [0, 61, 104, 407, 1299, 1981] {
        samples[offset..offset + 4].copy_from_slice(&[i16::MAX, i16::MIN, 258, -513]);
    }
    samples
}

// The instrument writes its own WAV independently of the recording reader.
fn wav(samples: &[i16], rate: u32) -> Vec<u8> {
    let size = u32::try_from(samples.len() * 2).unwrap();
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((36 + size).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16_u32.to_le_bytes());
    bytes.extend(1_u16.to_le_bytes()); // PCM
    bytes.extend(1_u16.to_le_bytes()); // mono
    bytes.extend(rate.to_le_bytes());
    bytes.extend((rate * 2).to_le_bytes());
    bytes.extend(2_u16.to_le_bytes());
    bytes.extend(16_u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(size.to_le_bytes());
    bytes.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    bytes
}

#[test]
fn duration_comes_from_the_sample_rate_and_complete_frames() -> Test {
    let samples = pulses(2001);
    let bytes = wav(&samples, 16_000);
    assert!(Recording::from_wav(bytes[..43].to_vec()).is_err());
    assert!(Recording::from_wav(bytes[..bytes.len() - 1].to_vec()).is_err());
    assert!(Recording::from_wav(wav(&samples, 0)).is_err());
    let mut signal = Recording::from_wav(bytes)?;
    assert_eq!(signal.duration_us, 125_062);
    signal.duration_us += 1;
    assert!(block_on(signal.samples()).is_err());
    Ok(())
}

#[test]
fn sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(round_trip(
        p1_relational::sqlite(dir.path()).with_legacy_tenants(),
        dir.path(),
    ))?;
    dir.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(round_trip(
        p1_relational::postgres().with_legacy_tenants(),
        dir.path(),
    ))?;
    dir.close()?;
    Ok(())
}

async fn table(db: &Database, files: Option<&Path>) -> Test<Table<Inspection>> {
    Ok(match files {
        Some(path) => db
            .named_table::<Inspection>("sound_files")?
            .external(|i| i.signal.bytes, kor_storage_file::open(path).await?)?,
        None => db.named_table::<Inspection>("sound_inline")?,
    })
}

async fn round_trip(db: Database, dir: &Path) -> Test {
    let path = dir.join("files");
    let samples = pulses(2001);
    let bytes = wav(&samples, 8000);
    for files in [None, Some(path.as_path())] {
        let inspections = table(&db, files).await?;
        inspections.ensure().await?;
        let writer = App::builder().store(inspections).build()?;
        let unbound = Destination::<Inspection>::named("unbound");
        let signal = Recording::from_wav(bytes.clone())?;
        let save = Inspection { id: 3, signal }.save();
        let Err(refused) = writer.scope(unbound.scope(save)).await?? else {
            panic!("a named request silently used an unnamed archive")
        };
        assert!(matches!(
            refused.reason,
            Error::MissingDestination("unbound")
        ));
        assert!(writer.scope(Inspection::find(3)).await??.is_none());
        for (id, count) in [(1, 2000), (2, 2001)] {
            let signal = Recording::from_wav(wav(&samples[..count], 8000))?;
            writer.scope(Inspection { id, signal }.save()).await??;
        }
        drop(writer);

        preview::compare(&db, files, &samples).await?;
        let reader = App::builder().store(table(&db, files).await?).build()?;
        let long = || Inspection::query(|i| i.signal.duration_us > 250_000);
        let durations = reader
            .scope(long().select(|i| i.signal.duration_us).all())
            .await??;
        assert_eq!(durations, [250_125]);
        let mut chosen = reader
            .scope(long().first())
            .await??
            .ok_or("missing recording")?;
        assert_eq!(chosen.id, 2);
        assert_eq!(&*chosen.signal.bytes.open().await?, &bytes);
        assert_eq!(chosen.signal.samples().await?, samples);

        if files.is_some() {
            // Reclaiming the replaced version proves the file binding was used.
            chosen.signal = Recording::from_wav(wav(&samples, 16_000))?;
            reader.scope(chosen.save()).await??;
            assert_eq!(table(&db, files).await?.reclaim().await?, 1);
            assert!(reader.scope(long().all()).await??.is_empty());
        }
    }
    archive::check(&db, dir).await
}
