#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use std::collections::HashMap;
use std::io::{self, Cursor};
use std::marker::PhantomData;
use std::sync::{Arc, Mutex};
use std::{error, fmt};

use kor::{AppBuilder, Scope, ScopeError, scope_keys};
use kor_storage::{Library, Version};

type Address = Vec<(&'static str, String)>;

#[derive(Default)]
struct Index {
    next: u128,
    names: HashMap<(Address, String), Version>,
}

struct Binding<T: Send + Sync + 'static> {
    subject: PhantomData<fn() -> T>,
    library: Library,
    index: Mutex<Index>,
}

/// Install a name index for a subject and a library for its bytes.
pub trait Attach {
    fn attachments<T: Send + Sync + 'static>(self, library: Library) -> Self;
}

impl Attach for AppBuilder {
    #[track_caller]
    fn attachments<T: Send + Sync + 'static>(self, library: Library) -> Self {
        self.use_scope_keys::<T>()
            .context(Binding::<T> {
                subject: PhantomData,
                library,
                index: Mutex::default(),
            })
            .with(Attachments::<T>(PhantomData))
            .require::<Attachments<T>>()
    }
}

/// A subject's attachment names in the running application.
pub struct Attachments<T>(PhantomData<fn() -> T>);

impl<T: Send + Sync + 'static> Attachments<T> {
    fn current() -> Result<(Arc<Binding<T>>, Address), Error> {
        let scope = Scope::current().map_err(Error::Scope)?;
        if scope.is_closed() {
            return Err(Error::Scope(ScopeError::Closed));
        }
        let binding = Scope::get::<Binding<T>>().map_err(|_| Error::Unbound)?;
        let keys = scope_keys::<T>().map_err(Error::Scope)?;
        let address = keys.current().map_err(Error::Scope)?;
        Ok((binding, address))
    }

    // A pending future may be moved to a different operation between polls.
    fn check(binding: &Arc<Binding<T>>, address: &Address) -> Result<(), Error> {
        let (active, current) = Self::current()?;
        if !Arc::ptr_eq(binding, &active) || *address != current {
            return Err(Error::ScopeChanged);
        }
        Ok(())
    }

    /// Publish immutable bytes before moving the name to the new version.
    pub async fn publish(name: &str, bytes: impl Into<Vec<u8>>) -> Result<Version, Error> {
        let (binding, address) = Self::current()?;
        let bytes: Arc<[u8]> = bytes.into().into();
        loop {
            let version = {
                let mut index = binding.index.lock().unwrap();
                index.next += 1;
                Version(index.next)
            };
            // Another subject or process may already own this version.
            let source = Cursor::new(bytes.clone());
            let result = binding.library.publish(version, source).await;
            Self::check(&binding, &address)?;
            match result {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(Error::Storage(e)),
                Ok(_) => {
                    let mut index = binding.index.lock().unwrap();
                    index.names.insert((address, name.to_owned()), version);
                    return Ok(version);
                }
            }
        }
    }

    /// Read the version named in this scope when the lookup begins.
    pub async fn read(name: &str) -> Result<Vec<u8>, Error> {
        let (binding, address) = Self::current()?;
        let key = (address, name.to_owned());
        let version = binding
            .index
            .lock()
            .unwrap()
            .names
            .get(&key)
            .copied()
            .ok_or(Error::NotFound)?;
        let bytes = binding
            .library
            .read(version)
            .await
            .map_err(Error::Storage)?;
        Self::check(&binding, &key.0)?;
        Ok(bytes)
    }
}

#[derive(Debug)]
pub enum Error {
    Scope(ScopeError),
    Unbound,
    ScopeChanged,
    NotFound,
    Storage(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Scope(e) => e.fmt(f),
            Self::Unbound => f.write_str("Install a library for this subject with attachments()."),
            Self::ScopeChanged => f.write_str("The attachment scope changed during the operation."),
            Self::NotFound => f.write_str("No attachment has this name in the current scope."),
            Self::Storage(e) => e.fmt(f),
        }
    }
}

impl error::Error for Error {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        match self {
            Self::Scope(e) => Some(e),
            Self::Storage(e) => Some(e),
            _ => None,
        }
    }
}
