//! An inspection station can preview a stored signal or one still in its inbox.

#[path = "../../../assets/tests/observe/mod.rs"]
mod observe;

use super::{Inspection, Recording, Test, table, wav};
use kor::App;
use kor_data::{Error, Manage, Record, Tracked};
use kor_data_relational::Database;
use std::{cell::Cell, io, path::Path};

// The inspection author knows which recording to play. Sound owns decoding.
trait Signal {
    fn recording(&self) -> &Recording;
}

impl Signal for Tracked<Inspection> {
    fn recording(&self) -> &Recording {
        &self.signal
    }
}

impl Signal for &Recording {
    fn recording(&self) -> &Recording {
        self
    }
}

#[derive(Debug)]
enum Failure<E> {
    Source(E),
    Samples(io::Error),
}

trait Preview<S: Signal, E>: Future<Output = Result<S, E>> + Sized {
    async fn samples(self) -> Result<Vec<i16>, Failure<E>> {
        let source = self.await.map_err(Failure::Source)?;
        source.recording().samples().await.map_err(Failure::Samples)
    }
}

impl<F, S: Signal, E> Preview<S, E> for F where F: Future<Output = Result<S, E>> {}

pub(super) async fn compare(db: &Database, files: Option<&Path>, samples: &[i16]) -> Test {
    let (observed, reads) = observe::payloads(db);
    let app = App::builder()
        .store(table(&observed, files).await?)
        .build()?;
    let long = Inspection::query(|i| i.signal.duration_us > 250_000).select(|i| i.id);
    let [id] = app.scope(long.all()).await??[..] else {
        panic!("expected one long recording")
    };
    reads.expect(0);
    let listen = || Inspection::require(id).samples();
    drop(listen());
    let pending = listen();
    reads.expect(0);
    let preview = app.scope(pending).await?.unwrap();
    reads.expect(1);

    let row = app.scope(Inspection::require(id)).await??;
    let direct = row.signal.samples().await?;
    assert_eq!(direct, preview);
    assert_eq!(direct, samples);
    assert_eq!(row.id, 2);
    reads.expect(2);

    // Two analyses can borrow one decode. A fresh chain reads the payload again.
    let peak = |pcm: &[i16]| pcm.iter().map(|x| x.unsigned_abs()).max();
    let positive_clips = |pcm: &[i16]| pcm.iter().filter(|&&x| x == i16::MAX).count();
    let report = (peak(&direct), positive_clips(&direct));
    assert_eq!(report, (Some(32_768), 6));
    reads.expect(2);
    assert_eq!(peak(&app.scope(listen()).await?.unwrap()), report.0);
    assert_eq!(
        positive_clips(&app.scope(listen()).await?.unwrap()),
        report.1
    );
    reads.expect(4);

    assert!(matches!(
        app.scope(Inspection::require(99).samples()).await?,
        Err(Failure::Source(Error::Unavailable))
    ));
    reads.expect(4);
    Ok(())
}

#[test]
fn preview_borrows_local_input_and_distinguishes_corrupt_audio() -> Test {
    let samples = [0, -13, 800, 0];
    let inbox = [
        Recording::from_wav(wav(&samples, 8_000))?,
        Recording {
            duration_us: 500,
            bytes: vec![1, 2].into(),
        },
    ];
    let lookups = Cell::new(0);
    let take = |index: usize| {
        let (inbox, lookups) = (&inbox, &lookups);
        async move {
            lookups.set(lookups.get() + 1);
            inbox.get(index).ok_or(index)
        }
    };
    drop(take(0).samples());
    assert_eq!(lookups.get(), 0);
    futures_executor::block_on(async {
        assert_eq!(take(0).samples().await.unwrap(), samples);
        assert!(matches!(take(2).samples().await, Err(Failure::Source(2))));
        assert!(matches!(
            take(1).samples().await,
            Err(Failure::Samples(error)) if error.kind() == io::ErrorKind::InvalidData
        ));
    });
    assert_eq!(lookups.get(), 3);
    assert_eq!(inbox[0].duration_us, 500);
    Ok(())
}
