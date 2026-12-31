#![forbid(unsafe_code)]
//! Publish and copy immutable object versions. Providers supply a reader and
//! conditional publication. A native copy can replace the streamed transfer.

use std::collections::HashSet;
use std::io::{self, Read};
use std::sync::Arc;

/// Identifies one immutable sequence of bytes within a library.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Version(pub u128);

/// Properties of the published version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metadata {
    pub length: u64,
}

/// Provider operations on immutable objects. All I/O runs on a blocking worker.
pub trait Objects: Send + Sync + 'static {
    /// Stable identity of this storage namespace, available without I/O.
    fn identity(&self) -> u128;

    /// Read the exact version requested, starting at its first byte.
    fn open(&self, version: Version) -> io::Result<Box<dyn Read + Send>>;

    /// Publish a complete object once. Never expose a partial object.
    /// A concurrent winner or existing version must yield [`io::ErrorKind::AlreadyExists`].
    fn publish(&self, version: Version, source: &mut dyn Read) -> io::Result<Metadata>;

    /// Copy within this library under the same conditions as [`Self::publish`].
    /// Return `Ok(None)` only when the destination is untouched and a streamed
    /// copy may proceed. Errors are final for this attempt.
    fn native_copy(&self, _source: Version, _destination: Version) -> io::Result<Option<Metadata>> {
        Ok(None)
    }

    /// Advertise support for private storage without acquiring a guard or doing I/O.
    fn partitions(&self) -> Option<&dyn Partitions> {
        None
    }
}

/// Private object namespaces isolated from public objects and from other owners.
/// Each owner identifies one durable authority for deciding which versions live.
/// Access and maintenance must exclude each other across independent processes.
pub trait Partitions: Send + Sync {
    /// Return a private binding that holds shared access until its last clone
    /// and worker finish. An open reader must remain usable if it outlives the binding.
    fn access(&self, owner: u128) -> io::Result<Library>;

    /// Try to acquire exclusive access until the returned guard drops.
    /// Return [`io::ErrorKind::WouldBlock`] if the partition is in use.
    fn maintain(&self, owner: u128) -> io::Result<Box<dyn Maintenance>>;
}

/// Exclusive maintenance of one private partition. The caller owns the
/// reference inventory and runs this blocking operation on its worker.
pub trait Maintenance: Send {
    /// Remove versions outside the complete live set and return the number
    /// removed. Include pending and retained references. After an interruption
    /// the caller can acquire a new guard, rebuild the set and retry.
    fn retain(&mut self, live: &HashSet<Version>) -> io::Result<usize>;
}

fn require_partitions(objects: &dyn Objects) -> io::Result<&dyn Partitions> {
    objects.partitions().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::Unsupported,
            "Select a library that supports private partitions.",
        )
    })
}

/// A binding to an object provider. Clones share the same binding.
#[derive(Clone)]
pub struct Library(Arc<dyn Objects>);

impl Library {
    pub fn new(objects: impl Objects) -> Self {
        Self(Arc::new(objects))
    }

    pub fn identity(&self) -> u128 {
        self.0.identity()
    }

    /// Check for private partitions without opening one.
    pub fn partitioned(&self) -> bool {
        self.0.partitions().is_some()
    }

    /// Hold shared access to this owner's objects. Keep the returned binding
    /// alive through commit of any reference to a published version.
    pub async fn access(&self, owner: u128) -> io::Result<Library> {
        self.run(move |objects| require_partitions(objects)?.access(owner))
            .await
    }

    /// Acquire exclusive access before taking the inventory of live references.
    /// Only the owner's private partition can be collected through this guard.
    pub async fn maintain(&self, owner: u128) -> io::Result<Box<dyn Maintenance>> {
        self.run(move |objects| require_partitions(objects)?.maintain(owner))
            .await
    }

    async fn run<T: Send + 'static>(
        &self,
        operation: impl FnOnce(&dyn Objects) -> io::Result<T> + Send + 'static,
    ) -> io::Result<T> {
        let objects = self.0.clone();
        blocking::unblock(move || operation(objects.as_ref())).await
    }

    /// Open a blocking reader for a streaming consumer. Use [`Self::read`]
    /// to collect the bytes on the worker instead.
    pub async fn open(&self, version: Version) -> io::Result<Box<dyn Read + Send>> {
        self.run(move |objects| objects.open(version)).await
    }

    /// Collect the complete version in memory.
    pub async fn read(&self, version: Version) -> io::Result<Vec<u8>> {
        self.run(move |objects| {
            let mut bytes = Vec::new();
            objects.open(version)?.read_to_end(&mut bytes)?;
            Ok(bytes)
        })
        .await
    }

    /// Publish a new version without replacing an existing one.
    pub async fn publish(
        &self,
        version: Version,
        mut source: impl Read + Send + 'static,
    ) -> io::Result<Metadata> {
        self.run(move |objects| objects.publish(version, &mut source))
            .await
    }

    /// Copy to a new version in this library, using native copy when available.
    pub async fn copy(&self, from: Version, to: Version) -> io::Result<Metadata> {
        self.copy_to(from, self, to).await
    }

    /// Stream directly between libraries, without collecting the object in memory.
    pub async fn copy_to(&self, from: Version, other: &Self, to: Version) -> io::Result<Metadata> {
        let same = Arc::ptr_eq(&self.0, &other.0);
        let destination = other.0.clone();
        self.run(move |source| {
            if same && let Some(metadata) = source.native_copy(from, to)? {
                return Ok(metadata);
            }
            destination.publish(to, source.open(from)?.as_mut())
        })
        .await
    }

    /// Require the same library binding at both ends. A separately opened
    /// library is refused before either provider runs, even for the same
    /// namespace. The provider itself may use remote storage.
    pub async fn copy_locally(
        &self,
        from: Version,
        other: &Self,
        to: Version,
    ) -> io::Result<Metadata> {
        if !Arc::ptr_eq(&self.0, &other.0) {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "A local copy requires the same library. Use copy_to to transfer between libraries.",
            ));
        }
        self.copy(from, to).await
    }
}
