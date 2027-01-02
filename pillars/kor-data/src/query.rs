//! LinqR owns query construction, lazy dispatch and observation. Data chooses
//! which results need content readers and how to read them from the current scope.
mod page;
use linqr::scoped::{NarrowScope, OneShotSource};
use linqr::{Query, Rule, ScopeExt};
use std::time::Instant;

use linqr::exec::{
    AllOp, Answer, Binding, Dispatch, FirstOp, ObserveRowsFuture, ObserveScalarFuture,
    QuestionAsync,
};
use linqr::monitor::Reporting;
use linqr::query::ComposeMode;
use linqr::question::RowCount;
use linqr::{
    BoxFuture, ExecAsync, Fetch, HasKey, LinqSource, Observe, Predicate, Projected, RunFacts,
    WholeRow,
};

use crate::{Error, Record, Row};

/// A LinqR source for a managed entity. Building a question starts no work.
pub struct Records<T: HasKey> {
    pub(crate) choices: crate::operation::Choices,
    pub(crate) rows: crate::provider::Rows,
    pub(crate) visible: Option<Rule<T>>,
}

impl<T: HasKey> Clone for Records<T> {
    fn clone(&self) -> Self {
        Self {
            choices: self.choices.clone(),
            rows: self.rows,
            visible: self.visible.clone(),
        }
    }
}

impl<T: HasKey> Records<T> {
    pub(crate) fn new() -> Self {
        Self {
            choices: Default::default(),
            rows: crate::provider::Rows::Live,
            visible: None,
        }
    }
}

/// Refine the source of this operation, preserving its query and delivery.
pub trait QueryChoice: Sized {
    fn with(self, choice: impl Into<crate::Choice>) -> Self;
}
impl<S: linqr::Refine<crate::Choice>, U, M, D> QueryChoice for Query<S, U, M, S, D> {
    fn with(self, choice: impl Into<crate::Choice>) -> Self {
        self.refine(choice.into())
    }
}
impl<T: Record> linqr::Refine<crate::Choice> for Records<T> {
    fn refine(mut self, choice: crate::Choice) -> Self {
        self.choices = self.choices.with(choice);
        self
    }
}

pub struct Managed;

impl<T: Record> LinqSource for Records<T> {
    type Entity = T;
    type Family = Managed;
}

impl<T: Record> linqr::FirstRow for Records<T> {}
impl<T: Record> OneShotSource for Records<T> {}

impl<T: Record> ScopeExt for Records<T> {
    type Scoped = Self;

    fn seal(self, filter: &Rule<T>) -> Self {
        self.narrow(filter)
    }
}

impl<T: Record> NarrowScope for Records<T> {
    type Entity = T;
    type OwnedSource = Self;

    fn narrow(self, filter: &Rule<T>) -> Self {
        let visible = Some(match self.visible {
            Some(prior) => prior & filter,
            None => filter.clone(),
        });
        Self { visible, ..self }
    }

    fn into_owned_source(self) -> Self {
        self
    }
}

// The local family chooses T for complete answers. LinqR supplies
// dispatch and the optional reporting receiver. Rust requires foreign source
// wrappers to cover K inside Question<T, K> in each implementation.
macro_rules! dispatch {
    ([$($life:lifetime),*] $source:ty, $question:ty) => {
        impl<$($life,)* T: Record, K> Answer<$source, $question, Managed> for ()
        where
            $question: ExecAsync<$source, Self>,
        {
            type Output = Dispatch<$source, $question, Self>;

            fn answer(self, source: $source, question: $question) -> Self::Output {
                Dispatch::new(source, question, self)
            }
        }

        impl<$($life,)* T: Record, K, M> Answer<$source, $question, Managed> for Reporting<M>
        where
            $question: ExecAsync<$source, Self>,
            M: Observe<<$question as ExecAsync<$source, Self>>::Item>,
        {
            type Output = Dispatch<$source, $question, Self>;

            fn answer(self, source: $source, question: $question) -> Self::Output {
                Dispatch::new(source, question, self)
            }
        }
    };
}

dispatch!([] Records<T>, K);

#[cfg(feature = "guard")]
mod guarded {
    use super::*;
    use linqr::{
        Question,
        guard::{OwnedRestricted, Restricted},
    };

    dispatch!(['g] Restricted<'g, Records<T>>, Question<T, K>);
    dispatch!(['g, 'q] Restricted<'g, Records<T>>, &'q Question<T, K>);
    dispatch!(['g] OwnedRestricted<'g, Records<T>>, Question<T, K>);
}

// A saved rule carries Predicate. A bound query or a sorted rule carries
// WholeRow. Both decode the model and attach any content readers.
pub(crate) trait ReadAs<T: HasKey, U>: ComposeMode<Projected> + 'static {
    type Row: 'static;
    const WHOLE: bool;
    fn decode(row: Row<T>) -> Result<Self::Row, Error>;
}

impl<T: HasKey> ReadAs<T, T> for Predicate {
    type Row = T;
    const WHOLE: bool = true;

    fn decode(row: Row<T>) -> Result<Self::Row, Error> {
        row.entity()
    }
}

impl<T: HasKey> ReadAs<T, T> for WholeRow {
    type Row = T;
    const WHOLE: bool = true;

    fn decode(row: Row<T>) -> Result<Self::Row, Error> {
        row.entity()
    }
}

// distinct() switches to Projected even for an unchanged entity. Accepting
// every FromRow here would silently turn that read into a detached entity.
impl<T: HasKey, U: kor::Projection> ReadAs<T, U> for Projected {
    type Row = U;
    const WHOLE: bool = false;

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

// Guarded dispatch passes the checked binding through to the managed
// executor. Keep batching information with its question, never in Scope
// or on a source that the caller could later reuse for a different query.
pub(crate) trait ReadBinding: Binding<Entity: Record> {
    fn batch(&self) -> Option<&crate::record::KeySelection<Self::Entity>> {
        None
    }
}
impl<T: Record, K> ReadBinding for linqr::Question<T, K> {}
impl<T: Record, K> ReadBinding for &linqr::Question<T, K> {}

impl<T, U, Mode, R, M, Q> QuestionAsync<Records<T>, M, Managed, Q> for AllOp<U, Mode>
where
    T: Record,
    U: 'static,
    R: 'static,
    Mode: ReadAs<T, U, Row = R>,
    M: Observe<R>,
    Q: ReadBinding<Entity = T, Op = Self>,
{
    type Item = R;
    type Output = Vec<Self::Item>;
    type Error = Error;
    type Fut = Rows<Self::Item, Self::Output, M>;

    fn answer_async(binding: Q, source: Records<T>, monitor: M) -> Self::Fut {
        let start = Instant::now();
        let rows = crate::fetch::<T, _, Mode::Row>(
            &source,
            binding.question(),
            binding.batch(),
            Fetch::All,
            Mode::WHOLE,
            Mode::decode,
        );
        Self::Fut::new(rows, monitor, start, RunFacts::unknown(), Ok)
    }
}

impl<T, U, Mode, R, M, Q> QuestionAsync<Records<T>, M, Managed, Q> for FirstOp<U, Mode>
where
    T: Record,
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

    fn answer_async(binding: Q, source: Records<T>, monitor: M) -> Self::Fut {
        let start = Instant::now();
        let rows = crate::fetch::<T, _, Mode::Row>(
            &source,
            binding.question(),
            None,
            Fetch::First,
            Mode::WHOLE,
            Mode::decode,
        );
        Self::Fut::new(rows, monitor, start, RunFacts::unknown(), |rows| {
            Ok(rows.into_iter().next())
        })
    }
}

impl<T: Record, M: Observe<usize>, Q> QuestionAsync<Records<T>, M, Managed, Q> for RowCount
where
    Q: Binding<Entity = T, Op = Self>,
{
    type Item = usize;
    type Output = usize;
    type Error = Error;
    type Fut = ObserveScalarFuture<BoxFuture<'static, Result<usize, Error>>, usize, M>;

    fn answer_async(binding: Q, source: Records<T>, monitor: M) -> Self::Fut {
        let start = Instant::now();
        // The question carries the reduction through the same scoped read.
        // Fetch the single scalar the store returns, including for zero matches.
        let result = crate::fetch(
            &source,
            binding.question(),
            None,
            Fetch::All,
            false,
            Row::plain::<u64>,
        );
        let count = async move {
            match result.await?.as_slice() {
                [n] => usize::try_from(*n).map_err(|_| Error::Decode),
                _ => Err(Error::Decode),
            }
        };
        Self::Fut::new(Box::pin(count), monitor, start, RunFacts::output(1))
    }
}
