//! Choices belong to one operation and take effect in its execution scope.
use crate::{Error, PartitionScope, Record, Refused, Store, provider::Intent, record};
use kor::Scope;
use linqr::BoxFuture;
use std::pin::Pin;
use std::task::{Context, Poll};

/// Choose a named store. An existing [`Store`] works directly in `.with(...)`.
pub fn store(name: impl Into<String>) -> Store {
    Store::new(name)
}

/// A local refinement of an operation's destination or source.
#[non_exhaustive]
pub enum Choice {
    Store(Store),
    Partition(PartitionScope),
}

impl From<Store> for Choice {
    fn from(store: Store) -> Self {
        Self::Store(store)
    }
}

impl From<PartitionScope> for Choice {
    fn from(partition: PartitionScope) -> Self {
        Self::Partition(partition)
    }
}

#[derive(Default)]
pub(crate) struct Choices(Vec<Choice>);

impl Choices {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn with(mut self, choice: impl Into<Choice>) -> Self {
        self.0.push(choice.into());
        self
    }

    pub(crate) async fn run<F: Future>(self, work: F) -> Result<F::Output, Error> {
        self.scoped(work)?.await.map_err(Error::Scope)
    }

    pub(crate) fn scoped<F: Future>(self, work: F) -> Result<kor::Scoped<F>, Error> {
        let scope = Scope::current().map_err(Error::Scope)?;
        let mut store = None;
        let mut path = None;
        for choice in self.0 {
            match choice {
                Choice::Partition(partition) => path = Some(partition.resolve(path)),
                Choice::Store(name) => {
                    if store.replace(name).is_some() {
                        return Err(Error::AmbiguousStore);
                    }
                }
            }
        }
        let mut scoped = scope.carry(work);
        if let Some(store) = store {
            scoped = scoped.with(store);
        }
        if let Some(path) = path {
            scoped = scoped.with(path);
        }
        Ok(scoped)
    }
}

/// An owned proposal. Polling it for the first time fixes the write choices.
#[must_use = "a write starts when polled"]
pub struct Save<T: Record> {
    pending: Option<(T, Intent, Choices)>,
    running: Option<BoxFuture<'static, Result<T, Refused<T>>>>,
}

impl<T: Record> Save<T> {
    pub(crate) fn new(value: T, intent: Intent) -> Self {
        Self {
            pending: Some((value, intent, Choices::default())),
            running: None,
        }
    }

    /// Choose one store and apply partition changes in order for this write.
    ///
    /// # Panics
    /// Panics if the future has already been polled.
    pub fn with(mut self, choice: impl Into<Choice>) -> Self {
        let (value, intent, choices) = self.pending.expect("choose a destination before polling");
        self.pending = Some((value, intent, choices.with(choice)));
        self
    }
}

// The proposal is ordinary data. Only the boxed running future is pinned.
impl<T: Record> Unpin for Save<T> {}

impl<T: Record> Future for Save<T> {
    type Output = Result<T, Refused<T>>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        if let Some((value, intent, choices)) = self.pending.take() {
            self.running = Some(Box::pin(record::persist_with(value, intent, choices)));
        }
        self.running
            .as_mut()
            .expect("write started")
            .as_mut()
            .poll(cx)
    }
}
