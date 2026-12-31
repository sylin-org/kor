//! An inspector offers a default archive for calibration recordings.

use super::{Inspection, Recording, Test, wav};
use kor::App;
use kor_data::{Destination, Error, Manage, Record, Refused, Tracked, copy_blob};
use kor_data_relational::{Database, Value};
use std::path::Path;

type Archive = Destination<Inspection>;
const LAB: Archive = Archive::named("lab");
const FIELD: Archive = Archive::named("field");

impl Inspection {
    async fn archive(
        self,
        preference: Option<Archive>,
    ) -> Result<Tracked<Self>, Box<Refused<Self>>> {
        copy_blob!(self, signal.bytes, preferring preference)
            .await?
            .save()
            .await
            .map_err(Box::new)
    }
}

pub(super) async fn check(db: &Database, dir: &Path) -> Test {
    let lab = kor_storage_file::open(dir.join("lab")).await?;
    let field = kor_storage_file::open(dir.join("field")).await?;
    let catalog = || {
        db.named_table::<Inspection>("calibration")?.libraries(
            |i| i.signal.bytes,
            [(LAB, lab.clone()), (FIELD, field.clone())],
        )
    };
    let initial = catalog()?;
    initial.ensure().await?;
    let station = App::builder().store(initial).context(LAB).build()?;
    let sample = |id, pulse| -> Test<Inspection> {
        Ok(Inspection {
            id,
            signal: Recording::from_wav(wav(&[pulse], 8_000))?,
        })
    };
    station.scope(sample(1, 11)?.archive(Some(FIELD))).await??;
    station
        .scope(LAB.scope(sample(2, 22)?.archive(Some(FIELD))))
        .await???;

    let missing = Archive::named("missing");
    let input = sample(3, 33)?;
    let original = input.signal.bytes.version();
    let Err(refused) = station.scope(input.archive(Some(missing))).await? else {
        panic!("missing archive accepted")
    };
    assert!(matches!(
        refused.reason,
        Error::MissingDestination("missing")
    ));
    assert_eq!(refused.proposal.id, 3);
    assert_eq!(refused.proposal.signal.bytes.version(), original);
    assert_eq!(refused.proposal.signal.bytes.destination(), Some("missing"));
    assert_eq!(refused.proposal.signal.samples().await?, [33]);
    assert!(station.scope(Inspection::find(3)).await??.is_none());

    // The lab already prepared the bytes. Correct only the occupied ID.
    let Err(mut retry) = station.scope(sample(1, 33)?.archive(None)).await? else {
        panic!("duplicate key accepted")
    };
    assert!(matches!(retry.reason, Error::Conflict));
    assert_eq!(retry.proposal.id, 1);
    assert_eq!(retry.proposal.signal.bytes.destination(), Some("lab"));
    let version = retry.proposal.signal.bytes.version();
    retry.proposal.id = 3;
    drop(station);
    let changed = App::builder().store(catalog()?).context(FIELD).build()?;
    changed.scope(retry.proposal.save()).await??;
    let rows = db
        .run(|s| {
            s.query(
                "SELECT i.id, c.library, c.payload FROM calibration i
                 JOIN __kor_content_calibration c
                   ON i.__kor_tenant = c.tenant AND i.signal_bytes = c.version
                 ORDER BY i.id",
                &[],
            )
        })
        .await?;
    assert_eq!(rows.len(), 3);
    for (row, (id, library, pulse)) in
        rows.iter()
            .zip([(1, &field, 11), (2, &lab, 22), (3, &lab, 33)])
    {
        let [Value::I64(actual), Value::Bytes(key), Value::Null] = row.as_slice() else {
            panic!("expected externally stored audio")
        };
        assert_eq!(*actual, id);
        assert_eq!(&key[..16], library.identity().to_be_bytes());
        let saved = changed.scope(Inspection::require(id)).await??;
        assert_eq!(saved.signal.samples().await?, [pulse]);
        if id == 3 {
            assert_eq!(saved.signal.bytes.version(), version);
        }
    }
    Ok(())
}
