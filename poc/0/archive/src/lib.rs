#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use kor::{Module, Scope};
use kor_data::{Record, Records, Refused, Retention, RetentionAction, Tracked, provider::Rows};

/// The host lets this caller inspect retained records.
pub struct InspectArchive;

/// The host lets this caller return a record to active use.
pub struct Restore;

/// Keep removed records for this model. Ordinary writers may archive.
/// The host grants inspection and restoration independently.
pub fn archive<T: Record>() -> Module {
    Module::new().with(Retention::<T>::new(|action| match action {
        RetentionAction::Retain => Ok(()),
        RetentionAction::Inspect => Scope::get::<InspectArchive>().map(drop),
        RetentionAction::Release => Scope::get::<Restore>().map(drop),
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

/// Change which members of an existing source to request.
pub trait ArchiveQuery: Sized {
    fn archived_only(self) -> Self;
    fn including_archived(self) -> Self;
}

impl<T: Record> ArchiveQuery for Records<T> {
    fn archived_only(self) -> Self {
        Retention::select(self, Rows::Archived)
    }

    fn including_archived(self) -> Self {
        Retention::select(self, Rows::All)
    }
}

/// Keep the same identity and values while moving a record into or out of the bin.
pub trait ArchiveRecord: Sized {
    fn is_archived(&self) -> bool;
    fn archive(self) -> impl Future<Output = Result<Self, Box<Refused<Self>>>> + Send;
    fn restore(self) -> impl Future<Output = Result<Self, Box<Refused<Self>>>> + Send;
}

impl<T: Record> ArchiveRecord for Tracked<T> {
    fn is_archived(&self) -> bool {
        Retention::is_retained(self)
    }

    async fn archive(self) -> Result<Self, Box<Refused<Self>>> {
        Retention::retain(self).await
    }

    async fn restore(self) -> Result<Self, Box<Refused<Self>>> {
        Retention::release(self).await
    }
}

/// Run the caller's operation on the archive partition. This chooses
/// a destination only. It never moves a record or changes its membership.
pub async fn in_archive<F: Future>(work: F) -> Result<F::Output, kor::ScopeError> {
    kor_data::partition("archive").scope(work).await
}
