//! Each owner has a separate directory and a permanent lock file. Never
//! replace the lock file while another process might hold it open.

use super::{Files, MARKER, RANDOM, STAGE, read_identity, regular};
use kor_storage::{Library, Maintenance, Partitions, Version};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read};
use std::path::Path;
use std::sync::Arc;

const PREFIX: &str = ".kor-";
const LOCK: &str = ".kor-lock";

pub(super) fn check_public(path: &Path) -> io::Result<()> {
    if path.iter().filter_map(|part| part.to_str()).any(|name| {
        name.to_ascii_lowercase()
            .strip_prefix(PREFIX)
            .is_some_and(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
    }) {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "Open the parent library and request access to this partition.",
        ));
    }
    Ok(())
}

fn check_directory(path: &Path) -> io::Result<()> {
    if !fs::symlink_metadata(path)?.is_dir() {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "Expected a private partition directory.",
        ));
    }
    Ok(())
}

fn version(name: &str) -> Option<Version> {
    if name.len() != 32
        || name
            .bytes()
            .any(|b| !matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return None;
    }
    u128::from_str_radix(name, 16).ok().map(Version)
}

fn staged(name: &str) -> bool {
    name.strip_prefix(STAGE).is_some_and(|suffix| {
        suffix.len() == RANDOM && suffix.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}

// A crashed first opener may leave a lock and staging files. Never give
// existing objects a new identity when their marker has gone missing.
pub(super) fn check_unmarked(root: &Path) -> io::Result<()> {
    for entry in fs::read_dir(root)? {
        let name = entry?.file_name();
        if name == LOCK || name == MARKER || name.to_str().is_some_and(staged) {
            continue;
        }
        // A concurrent first opener could already have published a version.
        read_identity(&root.join(MARKER))?;
        break;
    }
    Ok(())
}

impl Files {
    fn partition(
        &self,
        owner: u128,
        lock: fn(&File) -> Result<(), fs::TryLockError>,
    ) -> io::Result<Files> {
        if self.guard.is_some() {
            return Err(ErrorKind::Unsupported.into());
        }
        let root = self.root.join(format!("{PREFIX}{owner:032x}"));
        if let Err(e) = fs::create_dir(&root)
            && e.kind() != ErrorKind::AlreadyExists
        {
            return Err(e);
        }
        check_directory(&root)?;
        let path = root.join(LOCK);
        let guard = match File::create_new(&path) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                regular(&path)?;
                File::options().read(true).write(true).open(path)?
            }
            result => result?,
        };
        lock(&guard)?;
        // Even the first publication of the identity belongs under the lock.
        Self::bind(root, Some(Arc::new(guard)))
    }
}

impl Partitions for Files {
    fn access(&self, owner: u128) -> io::Result<Library> {
        Ok(Library::new(self.partition(owner, File::try_lock_shared)?))
    }

    fn maintain(&self, owner: u128) -> io::Result<Box<dyn Maintenance>> {
        Ok(Box::new(Cleanup(self.partition(owner, File::try_lock)?)))
    }
}

// A stream may outlive the last library handle and its worker.
pub(super) struct Reader {
    file: File,
    _guard: Arc<File>,
}

impl Reader {
    pub(super) fn new(file: File, guard: Arc<File>) -> Self {
        Self {
            file,
            _guard: guard,
        }
    }
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.file.read(buf)
    }
}

struct Cleanup(Files);

impl Maintenance for Cleanup {
    fn retain(&mut self, live: &HashSet<Version>) -> io::Result<usize> {
        let root = &self.0.root;
        check_directory(root)?;
        if read_identity(&root.join(MARKER))? != self.0.identity {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                "Partition identity changed.",
            ));
        }
        let mut removed = 0;
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if staged(name) || version(name).is_some_and(|v| !live.contains(&v)) {
                fs::remove_file(entry.path())?;
                removed += 1;
            }
        }
        Ok(removed)
    }
}

#[cfg(test)]
mod tests;
