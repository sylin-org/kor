//! The body decides whether an error escapes. Data coordinates one owner,
//! while the family owns its native session and per-operation recovery.
use crate::Error;
use kor::Scope;
use linqr::BoxFuture;
use std::any::Any;
use std::sync::{Arc, Mutex};

/// The confirmed outcome of a transaction. A business refusal is not a
/// failed write. Operational failures travel in the outer `Result`.
#[derive(Debug, Eq, PartialEq)]
pub enum Outcome<T> {
    Committed(T),
    RolledBack(String),
}

/// End the current body without committing. Use `return rollback(reason)`.
pub fn rollback<T>(reason: impl Into<String>) -> Result<T, Error> {
    Err(Error::RollbackRequested(reason.into()))
}

/// Enlist one resource on first demand. A participant must reject a
/// different physical owner, isolate recoverable operations and roll back
/// unfinished work when dropped. A failed commit can still be asked to
/// roll back unless its reply was lost.
pub trait Participant: Any + Send + Sync {
    /// A reply polled outside its originating body cannot become a new
    /// observation, even when the worker finished before the body exited.
    fn is_current(&self) -> bool
    where
        Self: Sized,
    {
        let Some(attempt) = Attempt::current() else {
            return false;
        };
        let state = attempt.0.lock().unwrap();
        let State::Working(Some(bound)) = &*state else {
            return false;
        };
        let resource: &dyn Any = bound.as_ref();
        resource
            .downcast_ref::<Self>()
            .is_some_and(|other| std::ptr::eq(self, other))
    }

    fn commit(self: Arc<Self>) -> BoxFuture<'static, Result<(), Error>>;
    fn rollback(self: Arc<Self>) -> BoxFuture<'static, Result<(), Error>>;
}

enum State {
    Working(Option<Arc<dyn Participant>>),
    Finishing,
    Committed,
    Aborted,
    Unknown,
}

#[derive(Clone)]
pub(crate) struct Attempt(Arc<Mutex<State>>);

impl Attempt {
    pub(crate) fn current() -> Option<Self> {
        Scope::get::<Self>().ok().map(|v| (*v).clone())
    }
}

/// True inside a transaction body, including a stale captured environment.
/// A closed transaction must never silently turn into an independent write.
pub fn in_transaction() -> bool {
    Attempt::current().is_some()
}

/// Acquire the single family participant for this transaction. Outside a
/// transaction the provider performs its usual standalone operation.
pub fn enlist<P: Participant>(create: impl FnOnce() -> P) -> Result<Option<Arc<P>>, Error> {
    let Some(attempt) = Attempt::current() else {
        return Ok(None);
    };
    let existing = match &*attempt.0.lock().unwrap() {
        State::Working(binding) => binding.clone(),
        _ => return Err(Error::TransactionAborted),
    };
    let owner: Arc<dyn Any + Send + Sync> = if let Some(bound) = existing {
        bound
    } else {
        // Factories and losing candidates' destructors are contributor code.
        // Run both outside the lock. Only the winning resource receives work.
        let candidate = Arc::new(create());
        let mut state = attempt.0.lock().unwrap();
        let State::Working(binding) = &mut *state else {
            return Err(Error::TransactionAborted);
        };
        let bound = binding.get_or_insert_with(|| candidate.clone()).clone();
        drop(state);
        bound
    };
    owner
        .downcast()
        .map(Some)
        .map_err(|_| Error::SplitTransaction)
}

type Handler<'a> = Box<dyn FnOnce() + Send + 'a>;
type OnError<'a> = Box<dyn FnOnce(&Error) + Send + 'a>;

/// One lazy operation. The caller may borrow local models in the async body.
#[must_use = "await the transaction to run the work"]
pub struct Transaction<'a, F> {
    body: F,
    error: Option<OnError<'a>>,
    committed: Option<Handler<'a>>,
    rolled_back: Option<Handler<'a>>,
    finally: Option<Handler<'a>>,
}

/// Run ordinary managed operations in a single transaction in the current scope.
/// A handled operation error does not force rollback if the provider recovered.
/// Use `?` to fail the body or `return rollback(reason)` for a business decision.
/// The optional callbacks are synchronous. See [`Outcome`] for the success paths.
pub fn transaction<'a, T, F>(body: F) -> Transaction<'a, F>
where
    F: Future<Output = Result<T, Error>> + Send + 'a,
{
    Transaction {
        body,
        error: None,
        committed: None,
        rolled_back: None,
        finally: None,
    }
}

impl<'a, F> Transaction<'a, F> {
    /// Observe an escaping error before attempting rollback. A handled
    /// operation error and a requested rollback both skip this handler.
    pub fn on_error(mut self, handler: impl FnOnce(&Error) + Send + 'a) -> Self {
        self.error = Some(Box::new(handler));
        self
    }
    /// Runs only after confirmation. It cannot reverse the commit.
    pub fn on_commit(mut self, handler: impl FnOnce() + Send + 'a) -> Self {
        self.committed = Some(Box::new(handler));
        self
    }
    /// Runs after a confirmed rollback, including a deliberate one.
    pub fn on_rollback(mut self, handler: impl FnOnce() + Send + 'a) -> Self {
        self.rolled_back = Some(Box::new(handler));
        self
    }
    /// Synchronous teardown once per started transaction, including drop.
    /// On cancellation this does not imply the worker has confirmed rollback.
    pub fn finally(mut self, handler: impl FnOnce() + Send + 'a) -> Self {
        self.finally = Some(Box::new(handler));
        self
    }
}

// The callback outlives the body. Dropping an unfinished operation revokes
// captured scopes and hands cancellation to the participant's drop path.
struct Finish<'a> {
    attempt: Attempt,
    callback: Option<Handler<'a>>,
}
impl Drop for Finish<'_> {
    fn drop(&mut self) {
        let mut state = self.attempt.0.lock().unwrap();
        let abandoned = match &*state {
            State::Working(_) => Some(std::mem::replace(&mut *state, State::Aborted)),
            State::Finishing => Some(std::mem::replace(&mut *state, State::Unknown)),
            _ => None,
        };
        drop(state);
        drop(abandoned);
        if let Some(done) = self.callback.take() {
            done();
        }
    }
}

impl<'a, T: Send + 'a, F> IntoFuture for Transaction<'a, F>
where
    F: Future<Output = Result<T, Error>> + Send + 'a,
{
    type Output = Result<Outcome<T>, Error>;
    type IntoFuture = BoxFuture<'a, Self::Output>;
    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let scope = Scope::current().map_err(Error::Scope)?;
            if in_transaction() {
                return Err(Error::NestedTransaction);
            }
            #[cfg(feature = "watch")]
            let mut report = crate::outcomes::Report::start(crate::WriteUnit::Transaction);
            let tx = Attempt(Arc::new(Mutex::new(State::Working(None))));
            let _finish = Finish {
                attempt: tx.clone(),
                callback: self.finally,
            };
            let result = scope
                .carry(self.body)
                .with(tx.clone())
                .await
                .unwrap_or_else(|err| Err(Error::Scope(err)));
            let State::Working(owner) =
                std::mem::replace(&mut *tx.0.lock().unwrap(), State::Finishing)
            else {
                unreachable!()
            };
            let committing = result.is_ok();
            #[cfg(feature = "watch")]
            report.pending(1);
            let failure = match result {
                Ok(value) => {
                    let commit = match &owner {
                        Some(db) => db.clone().commit().await,
                        None => Ok(()),
                    };
                    match commit {
                        Ok(()) => {
                            *tx.0.lock().unwrap() = State::Committed;
                            #[cfg(feature = "watch")]
                            report.finish(crate::WriteStatus::Succeeded, 1, 0);
                            if let Some(handle) = self.committed {
                                handle();
                            }
                            return Ok(Outcome::Committed(value));
                        }
                        Err(error) => error,
                    }
                }
                Err(error) => error,
            };
            if !matches!(failure, Error::RollbackRequested(_))
                && let Some(report) = self.error
            {
                report(&failure);
            }
            if committing && matches!(failure, Error::UnknownCommit) {
                *tx.0.lock().unwrap() = State::Unknown;
                #[cfg(feature = "watch")]
                report.finish(crate::WriteStatus::Unknown, 0, 1);
                return Err(failure);
            }
            if let Some(db) = owner
                && let Err(rollback) = db.rollback().await
            {
                *tx.0.lock().unwrap() = State::Unknown;
                #[cfg(feature = "watch")]
                report.finish(crate::WriteStatus::Unknown, 0, 1);
                return Err(Error::RollbackFailed {
                    cause: Box::new(failure),
                    rollback: Box::new(rollback),
                });
            }
            *tx.0.lock().unwrap() = State::Aborted;
            #[cfg(feature = "watch")]
            report.finish(crate::WriteStatus::RolledBack, 0, 0);
            if let Some(handle) = self.rolled_back {
                handle();
            }
            match failure {
                Error::RollbackRequested(reason) => Ok(Outcome::RolledBack(reason)),
                other => Err(other),
            }
        })
    }
}
