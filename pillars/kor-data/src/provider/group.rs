//! The destination can opt into one acknowledgement for several checked writes.
use super::Proposal;
use crate::Error;
use linqr::{BoxFuture, HasKey};
use std::num::NonZeroUsize;

/// A scoped ceiling on an eligible provider group. One requests individual
/// writes. Omission leaves the choice with the provider.
pub struct GroupLimit(pub NonZeroUsize);

type Submit<T> =
    dyn Fn(Vec<Proposal<'_, T>>) -> BoxFuture<'static, Result<(), Error>> + Send + Sync;

/// An offer for one operation. Data sends at most this many proposals in
/// order and waits for the whole group before submitting more.
pub struct Group<T: HasKey> {
    pub(crate) size: NonZeroUsize,
    pub(crate) submit: Option<Box<Submit<T>>>,
}

impl<T: HasKey> Group<T> {
    /// Submit the nonempty group atomically. Confirm every proposal on
    /// success. On error guarantee no effects or return UnknownCommit or
    /// RollbackFailed. Never acknowledge a partially applied group as success.
    pub fn new(
        size: NonZeroUsize,
        write: impl Fn(Vec<Proposal<'_, T>>) -> BoxFuture<'static, Result<(), Error>>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self {
            size,
            submit: Some(Box::new(write)),
        }
    }

    /// Use the ordinary writes in one Data transaction. Offer this only
    /// when each write enlists and end-of-transaction checks preserve the
    /// rules required by the individual proposals.
    pub fn transactional(size: NonZeroUsize) -> Self {
        Self { size, submit: None }
    }
}
