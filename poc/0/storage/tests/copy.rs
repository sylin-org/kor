#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor_storage::{Library, Metadata, Objects, Version};
use kor_storage_file::{Files, open};
use p2_storage::scratch;
use std::io::{self, ErrorKind, Read};
use std::sync::{Barrier, mpsc};

struct Observed {
    files: Files,
    opened: mpsc::Sender<Version>,
}

impl Objects for Observed {
    fn identity(&self) -> u128 {
        self.files.identity()
    }

    fn open(&self, version: Version) -> io::Result<Box<dyn Read + Send>> {
        self.opened.send(version).unwrap();
        self.files.open(version)
    }

    fn publish(&self, version: Version, source: &mut dyn Read) -> io::Result<Metadata> {
        self.files.publish(version, source)
    }

    fn native_copy(&self, from: Version, to: Version) -> io::Result<Option<Metadata>> {
        self.files.native_copy(from, to)
    }
}

#[test]
fn copy_preserves_bytes_and_respects_the_transfer_boundary() -> io::Result<()> {
    let home = scratch()?;
    let away = scratch()?;
    block_on(async {
        let (opened, reads) = mpsc::channel();
        let source = Library::new(Observed {
            files: Files::open(home.path()).await?,
            opened,
        });
        let reopened = open(home.path()).await?;
        let other = open(away.path()).await?;
        assert_eq!(source.identity(), reopened.identity());
        assert_ne!(source.identity(), other.identity());

        let bytes: &[u8] = b"immutable\0\xff";
        let expected = Metadata {
            length: bytes.len() as u64,
        };
        let original = Version(1);
        let copy = Version(2);
        assert_eq!(source.publish(original, bytes).await?, expected);
        assert_eq!(source.copy(original, copy).await?, expected);
        let collision = source.copy(original, copy).await.unwrap_err();
        assert_eq!(collision.kind(), ErrorKind::AlreadyExists);
        if cfg!(feature = "native-copy") {
            assert!(reads.try_recv().is_err());
        } else {
            assert_eq!(reads.try_iter().collect::<Vec<_>>(), [original, original]);
        }
        assert_eq!(reopened.read(copy).await?, bytes);

        // Opening the same directory again does not share the source binding.
        for (from, target) in [
            (original, &reopened),
            (original, &other),
            (Version(99), &other),
        ] {
            let error = source
                .copy_locally(from, target, Version(3))
                .await
                .unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Unsupported);
            assert_eq!(
                target.read(Version(3)).await.unwrap_err().kind(),
                ErrorKind::NotFound
            );
        }
        assert!(reads.try_recv().is_err());
        assert_eq!(source.copy_to(copy, &other, Version(3)).await?, expected);
        assert_eq!(reads.try_iter().collect::<Vec<_>>(), [copy]);
        assert_eq!(other.read(Version(3)).await?, bytes);

        source
            .copy_locally(original, &source.clone(), Version(3))
            .await?;
        assert_eq!(reopened.read(Version(3)).await?, bytes);
        Ok(())
    })
}

#[test]
fn independent_copies_cannot_overwrite_the_winner() -> io::Result<()> {
    let home = scratch()?;
    let a = block_on(open(home.path()))?;
    let b = block_on(open(home.path()))?;
    let first: &[u8] = b"a";
    let second: &[u8] = b"second";
    block_on(a.publish(Version(1), first))?;
    block_on(b.publish(Version(2), second))?;
    let destination = Version(3);
    let barrier = Barrier::new(2);
    let race = |library: &Library, from| {
        barrier.wait();
        block_on(library.copy(from, destination))
    };
    let (left, right) = std::thread::scope(|scope| {
        let left = scope.spawn(|| race(&a, Version(1)));
        let right = race(&b, Version(2));
        (left.join().unwrap(), right)
    });
    let (winner, metadata, loser) = match (left, right) {
        (Ok(metadata), Err(error)) => (first, metadata, error),
        (Err(error), Ok(metadata)) => (second, metadata, error),
        results => panic!("expected one successful publication, got {results:?}"),
    };
    assert_eq!(loser.kind(), ErrorKind::AlreadyExists);
    assert_eq!(metadata.length, winner.len() as u64);
    let retry = block_on(a.publish(destination, &b"late"[..])).unwrap_err();
    assert_eq!(retry.kind(), ErrorKind::AlreadyExists);
    assert_eq!(block_on(b.read(destination))?, winner);
    Ok(())
}
