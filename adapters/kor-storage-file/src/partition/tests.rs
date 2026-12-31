use super::*;
use crate::{Objects, install, tests::scratch};
use std::io::Write;

#[test]
fn only_the_selected_partition_can_be_collected() -> io::Result<()> {
    let dir = scratch()?;
    let files = Files::provision(dir.path())?;
    let keep = Version(1);
    let stale = Version(2);
    files.publish(stale, &mut b"public".as_slice())?;
    let sibling = files.partition(2, File::try_lock_shared)?;
    sibling.publish(stale, &mut b"other".as_slice())?;
    let child = files.partition(1, File::try_lock_shared)?;
    let identity = child.identity();
    let root = child.root.clone();
    assert_ne!(identity, files.identity());
    assert_ne!(identity, sibling.identity());
    assert!(Files::provision(&root).is_err());
    child.publish(keep, &mut b"live".as_slice())?;
    child.publish(stale, &mut b"obsolete".as_slice())?;
    fs::write(root.join(".kor-stage-notes"), b"notes")?;
    fs::write(root.join("A".repeat(32)), b"unrelated")?;
    fs::create_dir(root.join("3".repeat(32)))?;
    drop(child);

    let library = files.access(1)?;
    assert!(!library.partitioned());
    let clone = library.clone();
    drop(library);
    assert!(matches!(files.maintain(1), Err(e) if e.kind() == ErrorKind::WouldBlock));
    drop(clone);
    let mut guard = files.maintain(1)?;
    assert!(matches!(files.access(1), Err(e) if e.kind() == ErrorKind::WouldBlock));
    assert!(matches!(files.maintain(1), Err(e) if e.kind() == ErrorKind::WouldBlock));
    let live = HashSet::from([keep]);
    assert_eq!(guard.retain(&live)?, 1);
    assert_eq!(guard.retain(&live)?, 0);
    drop(guard);

    let reopened = files.partition(1, File::try_lock_shared)?;
    assert_eq!(reopened.identity(), identity);
    assert_eq!(fs::read(reopened.path(keep))?, b"live");
    assert!(!reopened.path(stale).try_exists()?);
    assert_eq!(fs::read(files.path(stale))?, b"public");
    assert_eq!(fs::read(sibling.path(stale))?, b"other");
    assert_eq!(fs::read(root.join(".kor-stage-notes"))?, b"notes");
    assert_eq!(fs::read(root.join("A".repeat(32)))?, b"unrelated");
    assert!(root.join("3".repeat(32)).is_dir());
    drop((reopened, sibling));
    dir.close()
}

#[test]
fn first_openers_share_an_identity_that_live_objects_cannot_lose() -> io::Result<()> {
    let dir = scratch()?;
    let files = Files::provision(dir.path())?;
    let start = std::sync::Barrier::new(2);
    let acquire = || {
        start.wait();
        files.partition(1, File::try_lock_shared)
    };
    let (first, second) = std::thread::scope(|s| {
        let other = s.spawn(acquire);
        (acquire(), other.join().unwrap())
    });
    let child = first?;
    assert_eq!(child.identity(), second?.identity());
    let version = Version(1);
    let path = child.path(version);
    let marker = child.root.join(MARKER);
    child.publish(version, &mut b"live".as_slice())?;
    drop(child);
    fs::remove_file(&marker)?;
    assert!(files.access(1).is_err());
    assert!(files.maintain(1).is_err());
    assert!(!marker.try_exists()?);
    assert_eq!(fs::read(path)?, b"live");
    dir.close()
}

#[test]
fn reader_excludes_cleanup_across_processes() -> io::Result<()> {
    let live = Version(7);
    if let Some(path) = std::env::var_os("KOR_PARTITION_TEST_DIR") {
        let root = Files::provision(Path::new(&path))?;
        assert!(matches!(root.maintain(1), Err(e) if e.kind() == ErrorKind::WouldBlock));
        let child = root.partition(1, File::try_lock_shared)?;
        // Exit before either the temporary file or shared lock can run its destructor.
        install(&child.root, &child.path(Version(8)), |file| {
            file.write_all(b"partial")?;
            std::process::exit(0)
        })?;
        unreachable!();
    }
    let dir = scratch()?;
    let root = Files::provision(dir.path())?;
    let child = root.partition(1, File::try_lock_shared)?;
    child.publish(live, &mut b"retained".as_slice())?;
    let mut stream = child.open(live)?;
    drop(child);
    let status = std::process::Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "partition::tests::reader_excludes_cleanup_across_processes",
            "--nocapture",
        ])
        .env("KOR_PARTITION_TEST_DIR", dir.path())
        .status()?;
    assert!(status.success());
    assert_eq!(io::read_to_string(&mut stream)?, "retained");
    drop(stream);
    let mut guard = root.maintain(1)?;
    assert_eq!(guard.retain(&HashSet::from([live]))?, 1);
    drop(guard);
    let child = root.partition(1, File::try_lock_shared)?;
    assert_eq!(io::read_to_string(child.open(live)?)?, "retained");
    assert!(!child.path(Version(8)).try_exists()?);
    drop(child);
    dir.close()
}

#[cfg(unix)]
#[test]
fn partitions_never_traverse_symbolic_links() -> io::Result<()> {
    use std::os::unix::fs::symlink;
    let dir = scratch()?;
    let root = Files::provision(dir.path())?;
    let version = Version(3);
    root.publish(version, &mut b"public".as_slice())?;
    let alias = root.root.join(format!("{PREFIX}{:032x}", 1));
    symlink(&root.root, alias)?;
    assert!(root.maintain(1).is_err());
    let child = root.partition(2, File::try_lock_shared)?;
    let path = child.path(version);
    symlink(root.path(version), &path)?;
    assert!(child.open(version).is_err());
    drop(child);
    assert_eq!(root.maintain(2)?.retain(&HashSet::new())?, 0);
    assert!(path.is_symlink());
    assert_eq!(fs::read(root.path(version))?, b"public");
    dir.close()
}
