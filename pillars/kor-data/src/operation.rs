//! Choices belong to one operation and take effect in its execution scope.
use crate::{Error, PartitionScope, Record, Refused, Store, provider::Intent, record};
use kor::Scope;
use linqr::BoxFuture;

/// Choose a named store. An existing [`Store`] works directly in `.with(...)`.
pub fn store(name: impl Into<String>) -> Store {
    Store::new(name)
}

/// A local refinement of an operation's destination or source.
#[non_exhaustive]
#[derive(Clone)]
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

#[derive(Clone, Default)]
pub(crate) struct Choices(Vec<Choice>);

impl Choices {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn with(mut self, choice: impl Into<Choice>) -> Self {
        self.0.push(choice.into());
        self
    }

    pub(crate) fn enter<R>(&self, work: impl FnOnce() -> Result<R, Error>) -> Result<R, Error> {
        if self.is_empty() {
            work()
        } else {
            self.clone().scope()?.enter(work)
        }
    }

    pub(crate) async fn run<F: Future>(self, work: F) -> Result<F::Output, Error> {
        self.scoped(work)?.await.map_err(Error::Scope)
    }

    pub(crate) fn scoped<F: Future>(self, work: F) -> Result<kor::Scoped<F>, Error> {
        Ok(self.scope()?.carry(work))
    }

    pub(crate) fn scope(self) -> Result<Scope, Error> {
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
        let mut scoped = scope;
        if let Some(store) = store {
            scoped = scoped.with(store);
        }
        if let Some(path) = path {
            scoped = scoped.with(path);
        }
        Ok(scoped)
    }
}

/// An owned write proposal. Awaiting it consumes the choices.
///
/// ```compile_fail,E0382
/// use std::future::IntoFuture;
/// use kor_data::{Record, Save, partition};
/// fn redirect<T: Record>(write: Save<T>) {
///     let _running = write.into_future();
///     let _ = write.with(partition("archive"));
/// }
/// ```
#[must_use = "a write starts when awaited"]
pub struct Save<T: Record> {
    value: T,
    intent: Intent,
    choices: Choices,
}

impl<T: Record> Save<T> {
    pub(crate) fn new(value: T, intent: Intent) -> Self {
        Self {
            value,
            intent,
            choices: Choices::default(),
        }
    }

    /// Inspect the binding and validate this proposal without submitting it.
    /// Awaiting the write checks the then-current scope again.
    pub fn explain(&self) -> Result<crate::Explanation, Error> {
        self.choices.clone().scope()?.enter(|| {
            let policy = crate::rules::<T>().map_err(Error::Access)?;
            let selected = record::current::<T>()?;
            let supplier = selected.supplier;
            let (source, proposal) =
                record::prepare(selected, &self.value, self.intent, &policy, None)?;
            crate::explain::describe(
                &source,
                &proposal.partition,
                supplier,
                crate::Action::Write {
                    intent: proposal.intent,
                    retained: proposal.retained,
                },
            )
        })
    }

    /// Choose one store and apply partition changes in order for this write.
    pub fn with(mut self, choice: impl Into<Choice>) -> Self {
        self.choices = self.choices.with(choice);
        self
    }
}

impl<T: Record> IntoFuture for Save<T> {
    type Output = Result<T, Refused<T>>;
    type IntoFuture = BoxFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(record::persist_with(self.value, self.intent, self.choices))
    }
}
