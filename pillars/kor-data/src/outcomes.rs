use kor::{
    Scope,
    watch::{Diagnostics, EventWatch},
};
use linqr::{Queryable, query::IntoFilter};
use std::sync::Arc;

/// The outer operation determines which unit can be confirmed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Queryable)]
pub enum WriteUnit {
    Record,
    Batch,
    Transaction,
}

/// An interrupted batch may have earlier confirmed inputs even on failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Queryable)]
pub enum WriteStatus {
    Succeeded,
    Failed,
    RolledBack,
    Unknown,
    Cancelled,
}

/// Batch counts are inputs. Record and transaction counts are zero or one.
/// Cancellation reports an upper bound on a possible outstanding effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Queryable)]
pub struct WriteOutcome {
    pub unit: WriteUnit,
    pub status: WriteStatus,
    pub confirmed: usize,
    pub uncertain: usize,
}

/// Install one source per authorized audience. Pass a narrowed watch to consumers.
#[derive(Default)]
pub struct Writes(Diagnostics<WriteOutcome>);

impl Writes {
    pub fn watch<R: IntoFilter<WriteOutcome>>(
        &self,
        predicate: impl Fn(&<WriteOutcome as Queryable>::Proxy) -> R,
    ) -> EventWatch<WriteOutcome> {
        self.0.watch(predicate)
    }

    /// Publications refused or interrupted, including partial deliveries.
    pub fn missed(&self) -> usize {
        self.0.missed()
    }
}

// Provider work inside a batch contributes to that batch's single outcome.
#[cfg(feature = "store")]
pub(crate) struct Submission;

pub(crate) struct Report {
    audience: Option<Arc<Writes>>,
    outcome: WriteOutcome,
}

impl Report {
    pub fn start(unit: WriteUnit) -> Self {
        let audience = Scope::get::<Writes>()
            .ok()
            .filter(|_| !crate::provider::in_transaction());
        #[cfg(feature = "store")]
        let audience = audience.filter(|_| Scope::get::<Submission>().is_err());
        Self {
            audience,
            outcome: WriteOutcome {
                unit,
                status: WriteStatus::Cancelled,
                confirmed: 0,
                uncertain: 0,
            },
        }
    }

    pub fn pending(&mut self, count: usize) {
        self.outcome.uncertain = count;
    }

    pub fn record(&mut self, result: &Result<(), crate::Error>) {
        match result {
            Ok(()) => self.finish(WriteStatus::Succeeded, 1, 0),
            Err(crate::Error::UnknownCommit | crate::Error::RollbackFailed { .. }) => {
                self.finish(WriteStatus::Unknown, 0, 1)
            }
            Err(_) => self.finish(WriteStatus::Failed, 0, 0),
        }
    }

    pub fn finish(&mut self, status: WriteStatus, confirmed: usize, uncertain: usize) {
        self.outcome.status = status;
        self.outcome.confirmed = confirmed;
        self.outcome.uncertain = uncertain;
        self.send();
    }

    #[cfg(feature = "store")]
    pub fn acknowledged(&mut self, confirmed: usize) {
        self.outcome.confirmed = confirmed;
        self.outcome.uncertain = 0;
    }

    fn send(&mut self) {
        if let Some(writes) = self.audience.take() {
            writes.0.publish(self.outcome);
        }
    }
}

impl Drop for Report {
    fn drop(&mut self) {
        self.send();
    }
}
