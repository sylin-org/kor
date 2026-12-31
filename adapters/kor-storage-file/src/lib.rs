#![forbid(unsafe_code)]

//! Immutable versions in an application-owned directory. Keep the directory
//! and its `.kor-library` identity file together across restarts.
//! Each private partition has its own identity and cross-process lock.

mod partition;

use kor_storage::{Library, Metadata, Objects, Partitions, Version};
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::NamedTempFile;
use uuid::{Uuid, Variant};

const MARKER: &str = ".kor-library";
const STAGE: &str = ".kor-stage-";
const RANDOM: usize = 16;

/// Open a file library, creating the directory on first use.
pub async fn open(path: impl AsRef<Path>) -> io::Result<Library> {
    Ok(Library::new(Files::open(path).await?))
}

/// The file provider, for contributors that wrap an existing object store.
pub struct Files {
    root: PathBuf,
    identity: u128,
    guard: Option<Arc<File>>,
}

impl Files {
    /// Open the provider before binding it to a library.
    pub async fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref().to_owned();
        blocking::unblock(move || Self::provision(&path)).await
    }

    fn provision(path: &Path) -> io::Result<Self> {
        partition::check_public(path)?;
        fs::create_dir_all(path)?;
        let root = path.canonicalize()?;
        partition::check_public(&root)?;
        Self::bind(root, None)
    }

    fn bind(root: PathBuf, guard: Option<Arc<File>>) -> io::Result<Self> {
        let marker = root.join(MARKER);
        let identity = match read_identity(&marker) {
            Err(e) if e.kind() == ErrorKind::NotFound => {
                if guard.is_some() {
                    partition::check_unmarked(&root)?;
                }
                let id = Uuid::new_v4();
                match install(&root, &marker, |file| {
                    io::copy(&mut id.as_bytes().as_slice(), file)
                }) {
                    Ok(_) => id.as_u128(),
                    // A concurrent opener published its identity first.
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => read_identity(&marker)?,
                    Err(e) => return Err(e),
                }
            }
            result => result?,
        };
        Ok(Self {
            root,
            identity,
            guard,
        })
    }

    fn path(&self, version: Version) -> PathBuf {
        self.root.join(format!("{:032x}", version.0))
    }
}

fn regular(path: &Path) -> io::Result<fs::Metadata> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "Expected a regular file.",
        ));
    }
    Ok(metadata)
}

fn read_identity(path: &Path) -> io::Result<u128> {
    let invalid = || io::Error::new(ErrorKind::InvalidData, "Invalid file library identity.");
    if regular(path)?.len() != 16 {
        return Err(invalid());
    }
    let mut bytes = [0; 16];
    File::open(path)?.read_exact(&mut bytes)?;
    let id = Uuid::from_bytes(bytes);
    if id.get_version_num() != 4 || id.get_variant() != Variant::RFC4122 {
        return Err(invalid());
    }
    Ok(id.as_u128())
}

// The private file and final name share a filesystem. A failed fill, sync or
// publication drops the temporary file without replacing a competing version.
fn install(
    root: &Path,
    destination: &Path,
    fill: impl FnOnce(&mut NamedTempFile) -> io::Result<u64>,
) -> io::Result<Metadata> {
    // Refuse a known collision before consuming the caller's stream.
    // persist_noclobber below handles writers racing this check.
    match fs::symlink_metadata(destination) {
        Ok(_) => return Err(ErrorKind::AlreadyExists.into()),
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let mut file = tempfile::Builder::new()
        .prefix(STAGE)
        .rand_bytes(RANDOM)
        .tempfile_in(root)?;
    let length = fill(&mut file)?;
    file.as_file().sync_all()?;
    file.persist_noclobber(destination)?;
    Ok(Metadata { length })
}

impl Objects for Files {
    fn identity(&self) -> u128 {
        self.identity
    }

    fn open(&self, version: Version) -> io::Result<Box<dyn Read + Send>> {
        let path = self.path(version);
        regular(&path)?;
        let file = File::open(path)?;
        match &self.guard {
            Some(guard) => Ok(Box::new(partition::Reader::new(file, guard.clone()))),
            None => Ok(Box::new(file)),
        }
    }

    fn partitions(&self) -> Option<&dyn Partitions> {
        self.guard.is_none().then_some(self)
    }

    fn publish(&self, version: Version, source: &mut dyn Read) -> io::Result<Metadata> {
        install(&self.root, &self.path(version), |file| {
            io::copy(source, file)
        })
    }

    #[cfg(feature = "native-copy")]
    fn native_copy(&self, source: Version, destination: Version) -> io::Result<Option<Metadata>> {
        let source = self.path(source);
        regular(&source)?;
        install(&self.root, &self.path(destination), |file| {
            fs::copy(source, file.path())
        })
        .map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn scratch() -> io::Result<tempfile::TempDir> {
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        fs::create_dir_all(&target)?;
        tempfile::tempdir_in(target)
    }

    #[test]
    fn concurrent_openers_share_one_identity_and_one_winning_version() -> io::Result<()> {
        let dir = scratch()?;
        let root = dir.path().join("objects");
        let start = std::sync::Barrier::new(2);
        let version = Version(1);
        let publish = |mut bytes: &[u8]| {
            start.wait();
            let files = Files::provision(&root).unwrap();
            (files.identity(), files.publish(version, &mut bytes))
        };
        let ((a, first), (b, second)) = std::thread::scope(|s| {
            let other = s.spawn(|| publish(b"two"));
            (publish(b"one"), other.join().unwrap())
        });
        let winner = match (first, second) {
            (Ok(_), Err(e)) if e.kind() == ErrorKind::AlreadyExists => b"one",
            (Err(e), Ok(_)) if e.kind() == ErrorKind::AlreadyExists => b"two",
            outcomes => panic!("expected one publication, got {outcomes:?}"),
        };
        let reopened = Files::provision(&root)?;
        assert_eq!(a, b);
        assert_eq!(a, reopened.identity());
        assert_eq!(
            fs::read(root.join("00000000000000000000000000000001"))?,
            winner
        );
        assert_eq!(fs::read_dir(&root)?.count(), 2);
        dir.close()
    }

    #[test]
    fn a_failed_read_leaves_no_partial_version_or_temporary_file() -> io::Result<()> {
        let dir = scratch()?;
        let root = dir.path().join("objects");
        let files = Files::provision(&root)?;
        let version = Version(2);
        let mut source = b"prefix"
            .as_slice()
            .chain(File::create(dir.path().join("write-only"))?);
        assert!(files.publish(version, &mut source).is_err());
        assert!(!files.path(version).try_exists()?);
        assert_eq!(fs::read_dir(&root)?.count(), 1);
        files.publish(version, &mut b"whole".as_slice())?;
        assert_eq!(
            files.publish(version, &mut source).unwrap_err().kind(),
            ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(files.path(version))?, b"whole");
        drop(source);
        dir.close()
    }

    #[test]
    fn native_copy_claims_only_a_fresh_name() -> io::Result<()> {
        let dir = scratch()?;
        let files = Files::provision(dir.path())?;
        let source = Version(1);
        let destination = Version(u128::MAX);
        let original = files.publish(source, &mut b"source".as_slice())?;
        let copied = files.native_copy(source, destination)?;
        if cfg!(feature = "native-copy") {
            assert_eq!(copied, Some(original));
            assert_eq!(fs::read(files.path(destination))?, b"source");
            assert_eq!(
                files.native_copy(source, destination).unwrap_err().kind(),
                ErrorKind::AlreadyExists
            );
        } else {
            assert_eq!(copied, None);
            assert!(!files.path(destination).try_exists()?);
        }
        dir.close()
    }

    #[test]
    fn malformed_identity_is_never_replaced() -> io::Result<()> {
        let dir = scratch()?;
        let marker = dir.path().join(".kor-library");
        for bytes in [&[0_u8; 16][..], b"short"] {
            fs::write(&marker, bytes)?;
            assert!(
                matches!(Files::provision(dir.path()), Err(e) if e.kind() == ErrorKind::InvalidData)
            );
            assert_eq!(fs::read(&marker)?, bytes);
        }
        dir.close()
    }
}
