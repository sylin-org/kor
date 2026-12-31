//! LinqR owns query construction, lazy dispatch and observation. Data chooses
//! which rows carry a revision and how to read them from the current scope.
use std::marker::PhantomData;
use std::time::Instant;

use linqr::exec::{AllOp, Answer, Binding, Dispatch, FirstOp, ObserveRowsFuture, QuestionAsync};
use linqr::monitor::Reporting;
use linqr::query::ComposeMode;
use linqr::{
    BoxFuture, ColumnType, ExecAsync, Fetch, HasKey, LinqSource, Observe, Predicate, Projected,
    RunFacts, WholeRow,
};

use crate::{Error, Row, Tracked};

/// A LinqR source for a managed entity. Building a question starts no work.
pub struct Records<T>(PhantomData<fn() -> T>);

impl<T> Records<T> {
    pub(crate) fn new() -> Self {
        Self(PhantomData)
    }
}

pub struct Managed;

impl<T: HasKey + Send + Sync> LinqSource for Records<T> {
    type Entity = T;
    type Family = Managed;
}

// Dispatch starts the question on first poll. The reporting receiver keeps
// the same result shape alongside LinqR's own execution report.
impl<T, K> Answer<Records<T>, K, Managed> for ()
where
    T: HasKey + Send + Sync,
    K: ExecAsync<Records<T>, Self>,
{
    type Output = Dispatch<Records<T>, K, Self>;

    fn answer(self, source: Records<T>, question: K) -> Self::Output {
        Dispatch::new(source, question, self)
    }
}

impl<T, K, M> Answer<Records<T>, K, Managed> for Reporting<M>
where
    T: HasKey + Send + Sync,
    K: ExecAsync<Records<T>, Self>,
    M: Observe<K::Item>,
{
    type Output = Dispatch<Records<T>, K, Self>;

    fn answer(self, source: Records<T>, question: K) -> Self::Output {
        Dispatch::new(source, question, self)
    }
}

// A saved rule carries Predicate. A bound query or a sorted rule carries
// WholeRow. Both decode the entity and its stamp from the same row.
trait ReadAs<T: HasKey, U>: ComposeMode<Projected> + 'static {
    type Row: 'static;
    const TRACKED: bool;
    fn decode(row: Row<T>) -> Result<Self::Row, Error>;
}

impl<T: HasKey> ReadAs<T, T> for Predicate {
    type Row = Tracked<T>;
    const TRACKED: bool = true;

    fn decode(row: Row<T>) -> Result<Self::Row, Error> {
        row.tracked()
    }
}

impl<T: HasKey> ReadAs<T, T> for WholeRow {
    type Row = Tracked<T>;
    const TRACKED: bool = true;

    fn decode(row: Row<T>) -> Result<Self::Row, Error> {
        row.tracked()
    }
}

// distinct() switches to Projected even for an unchanged entity. Accepting
// every FromRow here would silently turn that read into a detached entity.
impl<T: HasKey, U: ColumnType> ReadAs<T, U> for Projected {
    type Row = U;
    const TRACKED: bool = false;

    fn decode(row: Row<T>) -> Result<U, Error> {
        row.plain()
    }
}

type Rows<R, V, M> = ObserveRowsFuture<
    BoxFuture<'static, Result<Vec<R>, Error>>,
    R,
    V,
    M,
    fn(Vec<R>) -> Result<V, Error>,
>;

impl<T, U, Mode, R, M, Q> QuestionAsync<Records<T>, M, Managed, Q> for AllOp<U, Mode>
where
    T: HasKey + Send + Sync,
    U: 'static,
    R: 'static,
    Mode: ReadAs<T, U, Row = R>,
    M: Observe<R>,
    Q: Binding<Entity = T, Op = Self>,
{
    type Item = R;
    type Output = Vec<Self::Item>;
    type Error = Error;
    type Fut = Rows<Self::Item, Self::Output, M>;

    fn answer_async(binding: Q, _: Records<T>, monitor: M) -> Self::Fut {
        let start = Instant::now();
        let rows = crate::fetch::<T, _, Mode::Row>(
            binding.detach(),
            Fetch::All,
            Mode::TRACKED,
            Mode::decode,
        );
        Self::Fut::new(rows, monitor, start, RunFacts::unknown(), Ok)
    }
}

impl<T, U, Mode, R, M, Q> QuestionAsync<Records<T>, M, Managed, Q> for FirstOp<U, Mode>
where
    T: HasKey + Send + Sync,
    U: 'static,
    R: 'static,
    Mode: ReadAs<T, U, Row = R>,
    M: Observe<R>,
    Q: Binding<Entity = T, Op = Self>,
{
    type Item = R;
    type Output = Option<Self::Item>;
    type Error = Error;
    type Fut = Rows<Self::Item, Self::Output, M>;

    fn answer_async(binding: Q, _: Records<T>, monitor: M) -> Self::Fut {
        let start = Instant::now();
        let rows = crate::fetch::<T, _, Mode::Row>(
            binding.detach(),
            Fetch::First,
            Mode::TRACKED,
            Mode::decode,
        );
        Self::Fut::new(rows, monitor, start, RunFacts::unknown(), |rows| {
            Ok(rows.into_iter().next())
        })
    }
}
