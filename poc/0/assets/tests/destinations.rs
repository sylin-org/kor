#![forbid(unsafe_code)]
#![cfg(feature = "storage")]

mod observe;

use futures_executor::block_on;
use kor::{App, RetryIds, prelude::*};
use kor_data::{Blob, Error, Manage, Record, Tenant};
use kor_data_relational::{Database, Value};
use kor_media::Image;
use kor_media::library::{Artwork, ArtworkId, Gallery, Picture};
use std::cell::Cell;
use std::env;
use std::future::pending;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::task::{Context, Waker};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[entity]
struct Invoice {
    id: i64,
    receipt: Blob,
    scan: Blob,
}

fn picture(title: &str) -> Test<Picture> {
    Ok(Picture::encode(title, &Image::new_rgba8(2, 1))?)
}

#[test]
fn destinations_survive_restart() -> Test {
    if let Some(home) = env::var_os("KOR_GALLERY_HOME") {
        let home = PathBuf::from(home);
        let phase = env::var("KOR_GALLERY_PHASE")?;
        block_on(run(
            p1_relational::sqlite(&home).with_legacy_tenants(),
            &home.join("sqlite"),
            &phase,
        ))?;
        #[cfg(feature = "postgres")]
        block_on(run(
            p1_relational::postgres().with_legacy_tenants(),
            &home.join("postgres"),
            &phase,
        ))?;
        std::fs::write(home.join(phase), [])?;
        return Ok(());
    }
    let home = p1_relational::scratch()?;
    for phase in ["save", "change", "verify"] {
        let status = Command::new(env::current_exe()?)
            .args(["--exact", "destinations_survive_restart", "--nocapture"])
            .env("KOR_GALLERY_HOME", home.path())
            .env("KOR_GALLERY_PHASE", phase)
            .status()?;
        assert!(
            status.success() && home.path().join(phase).is_file(),
            "{phase}"
        );
    }
    home.close()?;
    Ok(())
}

async fn run(db: Database, files: &Path, phase: &str) -> Test {
    let (db, reads) = observe::payloads(&db);
    let local = Gallery::named("local");
    let proof = Gallery::named("proof");
    let local_files = kor_storage_file::open(files.join("local")).await?;
    let proof_files = kor_storage_file::open(files.join("proof")).await?;
    let catalog = || {
        db.named_table::<Artwork>("catalog")?.libraries(
            |a| a.image.bytes,
            [(local, local_files.clone()), (proof, proof_files.clone())],
        )
    };
    // A named scan and a fixed inline receipt share the same record.
    let billing = kor_data::Destination::<Invoice>::named("billing");
    let invoices = || {
        db.named_table::<Invoice>("invoices")?
            .libraries(|i| i.scan, [(billing, local_files.clone())])
    };
    catalog()?.ensure().await?;
    invoices()?.ensure().await?;
    let bind = |choices| {
        db.named_table::<Artwork>("catalog")?
            .libraries(|a| a.image.bytes, choices)
    };
    // Declaration order is immaterial. Reusing a name for a different physical
    // library, or changing the spelling of an existing binding, is material.
    bind([(proof, proof_files.clone()), (local, local_files.clone())])?
        .ensure()
        .await?;
    for incorrect in [
        [(local, proof_files.clone()), (proof, local_files.clone())],
        [
            (Gallery::named("first"), local_files.clone()),
            (proof, proof_files.clone()),
        ],
    ] {
        assert!(matches!(
            bind(incorrect)?.ensure().await,
            Err(kor_data_relational::Error::Incompatible)
        ));
    }
    for duplicate in [
        [(local, proof_files.clone()), (local, local_files.clone())],
        [(local, local_files.clone()), (proof, local_files.clone())],
    ] {
        assert!(matches!(
            bind(duplicate),
            Err(kor_data_relational::Error::Incompatible)
        ));
    }
    let app = || -> Test<_> {
        Ok(App::builder()
            .context(Tenant(17))
            .context(billing)
            .store(catalog()?)
            .store(invoices()?))
    };
    let new_default = app()?.context(proof).build()?;
    let only = db
        .named_table::<Artwork>("only_gallery")?
        .libraries(|a| a.image.bytes, [(local, local_files.clone())])?;
    only.ensure().await?;
    let conventional = App::builder().context(Tenant(17)).store(only).build()?;
    match phase {
        "save" => {
            conventional.scope(picture("Only")?.save()).await??;
            let ambiguous = app()?.build()?;
            let refused = ambiguous
                .scope(picture("No default")?.save())
                .await?
                .err()
                .unwrap();
            assert!(matches!(refused.reason, Error::AmbiguousDestination));
            let original = app()?.context(local).build()?;
            original
                .scope(create(&original, &new_default, local, proof))
                .await??;
            assert_eq!(catalog()?.reclaim().await?, 0);
            assert!(
                original
                    .scope(Invoice::find(1))
                    .with(Tenant(18))
                    .await??
                    .is_none()
            );
        }
        "change" => {
            new_default.scope(change(proof, &reads)).await??;
            assert_eq!(catalog()?.reclaim().await?, 0);
        }
        "verify" => {
            let only = conventional.scope(Artwork::records().all()).await??;
            assert_eq!(only.len(), 1);
            assert_eq!(only[0].image.open().await?, Image::new_rgba8(2, 1));
            let works = new_default.scope(Artwork::records().all()).await??;
            for work in works {
                let width = if work.image.title == "Replacement" {
                    3
                } else {
                    2
                };
                assert_eq!(work.image.open().await?, Image::new_rgba8(width, 1));
            }
        }
        _ => panic!("unknown phase"),
    }
    routes(&db, local_files.identity(), proof_files.identity(), phase).await
}

async fn create(host: &App, other: &App, local: Gallery, proof: Gallery) -> Test {
    let shared = picture("Shared")?;
    // Merely constructing either future under local must capture no choice.
    let (inherited, explicit) = local
        .scope(async { (shared.save(), shared.save_to(&local)) })
        .await?;
    proof
        .scope(async {
            let mut first = inherited.await?;
            let second = explicit.await?;
            assert_ne!(first.id, second.id);
            first.image.title = "Inherited".into();
            first.save().await?;
            local.scope(picture("Inner")?.save()).await??;
            let missing = Gallery::named("missing");
            let Err(refused) = missing.scope(shared.save_preferring(local)).await? else {
                panic!("a missing override redirected the copy")
            };
            assert!(matches!(
                refused.reason,
                Error::MissingDestination("missing")
            ));
            assert_eq!(refused.proposal.image.bytes.destination(), Some("missing"));
            assert!(Artwork::find(refused.proposal.id).await?.is_none());
            picture("Outer")?.save_preferring(local).await?;
            save_invoice().await?;
            Test::Ok(())
        })
        .await??;

    // Interleave operations on one executor. Cancellation must restore the
    // same host context that a successful nested operation would restore.
    let entered = Cell::new(false);
    let cancelled = Gallery::named("never-bound");
    let mut suspended = Box::pin(cancelled.scope(async {
        entered.set(true);
        pending::<()>().await
    }));
    assert!(
        suspended
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );
    assert!(entered.get());
    picture("Sibling")?.save().await?;
    let elsewhere = picture("Other host")?;
    other
        .scope(async {
            drop(suspended);
            elsewhere.save().await
        })
        .await??;

    // Occupy the next proposed ID. The rejected proposal already has a
    // destination and keeps it even if the retry runs in a different scope.
    let ids = RetryIds::default();
    let id = host
        .scope(async { ArtworkId::fresh() })
        .with(ids.attempt())
        .await?;
    Artwork {
        id,
        image: picture("Original")?,
    }
    .save()
    .await?;
    let mut replay = host
        .scope(picture("Retry")?.save_to(&proof))
        .with(ids.attempt())
        .await?
        .err()
        .unwrap();
    assert_eq!(replay.proposal.id, id);
    assert!(matches!(replay.reason, Error::Conflict));
    replay.proposal.id = ArtworkId::fresh();
    local.scope(replay.proposal.insert()).await??;
    Ok(())
}

// One version appears in both fields. The path alone identifies the copy.
async fn save_invoice() -> Test {
    use kor_data::{Destination, copy_blob};

    let receipt = Blob::from(vec![1, 2, 3]);
    let initial = receipt.version();
    let invoice = || Invoice {
        id: 1,
        scan: receipt.clone(),
        receipt: receipt.clone(),
    };
    // A field-specific copy cannot use a name bound only to its sibling.
    let Err(fixed) = copy_blob!(invoice(), receipt).await else {
        panic!("a copy into the billing library used the inline receipt")
    };
    assert!(matches!(fixed.reason, Error::MissingDestination("billing")));
    assert_eq!(fixed.proposal.scan.destination(), None);

    let missing = Destination::named("unbound");
    let Err(failed) = copy_blob!(invoice(), scan, preferring missing).await else {
        panic!("missing invoice library accepted")
    };
    assert!(matches!(
        failed.reason,
        Error::MissingDestination("unbound")
    ));
    let proposal = failed.proposal;
    assert_eq!(proposal.receipt.destination(), None);
    assert_eq!(proposal.scan.destination(), Some("unbound"));
    assert_eq!(proposal.scan.version(), initial);
    let prepared = copy_blob!(proposal, scan).await?;
    assert_eq!(prepared.receipt.version(), initial);
    assert_eq!(prepared.receipt.destination(), None);
    assert_ne!(prepared.scan.version(), initial);
    assert_eq!(prepared.scan.destination(), Some("billing"));
    assert!(Invoice::find(1).await?.is_none());
    prepared.save().await?;
    Ok(())
}

async fn change(proof: Gallery, reads: &observe::Payloads) -> Test {
    let mut original = Artwork::query(|a| a.image.title == "Original")
        .first()
        .await?
        .unwrap();
    let missing = Gallery::named("missing");
    let refused = original.image.save_to(&missing).await.err().unwrap();
    assert!(matches!(
        refused.reason,
        Error::MissingDestination("missing")
    ));
    assert!(matches!(
        refused.proposal.save().await.err().unwrap().reason,
        Error::MissingDestination("missing")
    ));
    let refused = missing.scope(original.image.save()).await?.err().unwrap();
    assert!(matches!(
        refused.reason,
        Error::MissingDestination("missing")
    ));
    let Err(refused) = original.image.save_preferring(missing).await else {
        panic!("missing preference fell through to the host")
    };
    assert!(matches!(
        refused.reason,
        Error::MissingDestination("missing")
    ));
    assert_eq!(
        refused.proposal.image.bytes.version(),
        original.image.bytes.version()
    );
    assert_eq!(refused.proposal.image.bytes.destination(), Some("missing"));
    reads.expect(0);
    assert_eq!(original.image.open().await?, Image::new_rgba8(2, 1));
    reads.expect(1);

    original.image.title = "Revised".into();
    let refused = proof.scope(original.save()).await?.err().unwrap();
    assert!(matches!(refused.reason, Error::RouteChanged));
    original.save().await?;
    assert_eq!(Artwork::require(original.id).await?.image.title, "Revised");
    reads.expect(1);
    let replacement = Picture::encode("Replacement", &Image::new_rgba8(3, 1))?
        .save()
        .await?;
    assert_ne!(replacement.id, original.id);
    assert_ne!(
        replacement.image.bytes.version(),
        original.image.bytes.version()
    );
    let prior = Artwork::require(original.id).await?;
    assert_eq!(prior.image.open().await?, Image::new_rgba8(2, 1));
    picture("New default")?.save().await?;
    Ok(())
}

async fn routes(db: &Database, local: u128, proof: u128, phase: &str) -> Test {
    // Follow each current version, ignoring retired versions of the same work.
    let rows = db
        .run(move |s| {
            let invoices = s.query(
                "SELECT tenant, payload, library FROM __kor_content_invoices ORDER BY field",
                &[],
            )?;
            assert_eq!(invoices.len(), 2);
            assert_eq!(
                invoices[0],
                [
                    Value::I64(17),
                    Value::Bytes(vec![1, 2, 3]),
                    Value::Bytes(vec![])
                ]
            );
            let [Value::I64(17), Value::Null, Value::Bytes(key)] = invoices[1].as_slice() else {
                panic!("expected the scan in billing")
            };
            assert_eq!(&key[..16], local.to_be_bytes());
            s.query(
                "SELECT a.image_title, a.__kor_tenant, c.library FROM catalog a
                 LEFT JOIN __kor_content_catalog c
                   ON a.__kor_tenant = c.tenant AND a.image_bytes = c.version
                 UNION ALL SELECT 'Only', tenant, library FROM __kor_content_only_gallery",
                &[],
            )
        })
        .await?;
    let mut actual = rows
        .iter()
        .map(|row| {
            let [Value::Text(title), Value::I64(17), Value::Bytes(key)] = row.as_slice() else {
                panic!("missing destination or wrong tenant: {row:?}");
            };
            (
                title.as_str(),
                u128::from_be_bytes(key[..16].try_into().unwrap()),
            )
        })
        .collect::<Vec<_>>();
    let mut expected = vec![
        ("Only", local),
        ("Shared", local),
        ("Inherited", proof),
        ("Inner", local),
        ("Outer", proof),
        ("Sibling", local),
        ("Other host", proof),
        ("Retry", proof),
    ];
    if phase == "save" {
        expected.push(("Original", local));
    } else {
        expected.extend([
            ("Revised", local),
            ("Replacement", proof),
            ("New default", proof),
        ]);
    }
    actual.sort_unstable();
    expected.sort_unstable();
    assert_eq!(actual, expected);
    Ok(())
}
