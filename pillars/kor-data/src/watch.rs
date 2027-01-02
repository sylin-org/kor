//! Keep a managed LinqR question open in its declaring scope.

use crate::{Record, Records, operation::Choices, record};
use futures_lite::future::block_on;
use kor::watch::{Source, Watch, WatchError};
use linqr::{LinqSource, Rule, query::Query};
use std::sync::Arc;

/// Follow the latest complete answer by record identity. Call `watch` inside
/// the scope that supplies the store and partition. The first listener waits for
/// the initial read. Refreshes can coalesce.
///
/// Every read executes the original question including its permit. A
/// subsequent `watch.select(...)` chooses which changes matter to a listener.
/// The underlying query must still permit reading the complete record.
/// Sorting and limits affect membership. Observations list members in key order.
/// A change of store or partition ends the subscription. Start a new watch
/// for a fresh baseline in the new location.
pub trait WatchQuery<T: Record> {
    fn watch(self) -> Watch<T, T::Key>;
}

impl<T: Record> WatchQuery<T> for Query<Records<T>> {
    fn watch(self) -> Watch<T, T::Key> {
        let mut choices = Choices::default();
        let (records, plan) = self.refine(ObserveBinding(&mut choices)).into_parts();
        let question = plan.all();
        live(choices, move || {
            block_on(records.clone().ask(&question).into_future()).map_err(failed)
        })
    }
}

#[cfg(feature = "guard")]
impl<T: Record> WatchQuery<T> for Query<linqr::guard::Restricted<'static, Records<T>>> {
    fn watch(self) -> Watch<T, T::Key> {
        use linqr::guard::GuardedError;
        let mut choices = Choices::default();
        let (records, plan) = self.refine(ObserveBinding(&mut choices)).into_parts();
        let question = plan.all();
        live(choices, move || {
            block_on(records.clone().ask(&question).into_future()).map_err(|error| match error {
                GuardedError::Denied(_) => WatchError::Revoked,
                other => failed(other),
            })
        })
    }
}

fn failed(error: impl std::fmt::Display) -> WatchError {
    WatchError::Source(error.to_string())
}

// Observe the same binding as the query, including through a permit.
// The subscription and every subsequent read retain the original source.
struct ObserveBinding<'a>(&'a mut Choices);

impl<T: Record> linqr::Refine<ObserveBinding<'_>> for Records<T> {
    fn refine(self, target: ObserveBinding<'_>) -> Self {
        *target.0 = self.choices.clone();
        self
    }
}

fn live<T: Record>(
    choices: Choices,
    read: impl Fn() -> Result<Vec<T>, WatchError> + Send + Sync + 'static,
) -> Watch<T, T::Key> {
    let read = Arc::new(read);
    Source::connect(T::key, move |signal| {
        let choices = choices.clone();
        let original = Arc::new(choices.enter(record::current::<T>).map_err(failed)?);
        let connection = original.source.read.observe(signal)?;
        let read = read.clone();
        Ok(move || {
            // The last listener drops the reader and its upstream registration.
            let _keep = &connection;
            // Even a fixed store can change its effective table in scope.
            let scope = kor::Scope::current().map_err(failed)?;
            let work = scope.carry(async { read() }).with(original.clone());
            let rows = block_on(work).map_err(failed)??;
            let now = choices.enter(record::current::<T>).map_err(failed)?;
            if !now.same_binding(&original) {
                return Err(failed(crate::Error::RouteChanged));
            }
            Ok(rows)
        })
    })
    .matching(Rule::empty())
}
