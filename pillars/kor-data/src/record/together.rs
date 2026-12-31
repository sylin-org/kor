use super::{Error, Intent, Record, Route, Tracked, prepare};
use crate::provider::StagedWrite;

/// An observed record ready for a grouped edit. Only Data can supply it.
pub trait Edit: Stage + Send {}

impl<T: Record> Edit for Tracked<T> {}

// Keep the handles and speculative revisions private. Preparation borrows
// each original for the duration of the call, without altering its receipt.
pub trait Stage {
    fn stage(&mut self) -> Result<Prepared<'_>, Error>;
}

pub struct Prepared<'a>(Box<dyn StagedWrite>, Advance<'a>);

struct Advance<'a> {
    revision: &'a mut i64,
    route: &'a mut Route,
    selected: Route,
}

impl<T: Record> Stage for Tracked<T> {
    fn stage(&mut self) -> Result<Prepared<'_>, Error> {
        let (checked, write) = prepare(
            &self.value,
            Some(&self.receipt),
            Intent::Edit(self.receipt.revision),
            |writer, proposal| writer.stage(proposal),
        )?;
        Ok(Prepared(
            write,
            Advance {
                revision: &mut self.receipt.revision,
                route: &mut self.receipt.route,
                selected: checked.route,
            },
        ))
    }
}

/// Save tracked edits together in one transaction. All proposals remain
/// editable on refusal. After an unknown commit, reconcile before retrying.
pub async fn save_together<const N: usize>(edits: [&mut dyn Edit; N]) -> Result<(), Error> {
    let mut writes = Vec::with_capacity(N);
    let mut receipts = Vec::with_capacity(N);
    for edit in edits {
        let Prepared(write, receipt) = edit.stage()?;
        writes.push(write);
        receipts.push(receipt);
    }
    if writes.is_empty() {
        return Ok(());
    }
    let first = writes.remove(0);
    let revisions = first.commit(writes).await?;
    if revisions.len() != N
        || receipts
            .iter()
            .zip(&revisions)
            .any(|(old, new)| *new <= *old.revision)
    {
        return Err(Error::UnknownCommit);
    }
    for (receipt, revision) in receipts.into_iter().zip(revisions) {
        *receipt.revision = revision;
        *receipt.route = receipt.selected;
    }
    Ok(())
}
