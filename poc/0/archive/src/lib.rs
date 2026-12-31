#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use kor::{Module, Scope};
use kor_data::{ArchiveAction, Record, Records, Retention};

/// The host lets this caller inspect retained records.
pub struct InspectArchive;

/// The host lets this caller return a record to active use.
pub struct Restore;

/// Keep removed records for this model. Ordinary writers may archive.
/// The host grants inspection and restoration independently.
pub fn archive<T: Record>() -> Module {
    Module::new().with(Retention::<T>::new(|action| match action {
        ArchiveAction::Archive => Ok(()),
        ArchiveAction::Inspect => Scope::get::<InspectArchive>().map(drop),
        ArchiveAction::Restore => Scope::get::<Restore>().map(drop),
    }))
}

pub trait Archive: Record {
    fn archived() -> Records<Self> {
        Self::records().archived_only()
    }

    fn including_archived() -> Records<Self> {
        Self::records().including_archived()
    }
}

impl<T: Record> Archive for T {}
