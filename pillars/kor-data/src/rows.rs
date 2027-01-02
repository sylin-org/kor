//! LinqR supplies the plan. Authorize each individual delivery, even when
//! the caller drops a pending pull and resumes in another scope.
use crate::provider::{Cursor, ReadScope, Rows};
use crate::record::Selected;
use crate::{Error, Record, Records, Row, retention};
use linqr::{AsyncCursor, BoxFuture, Plan, RowSource, RunFacts};
use std::task::{Context, Poll};

pub(crate) fn selected<T: Record>() -> Result<Selected<T>, Error> {
    outside_transaction()?;
    crate::record::selected::<T>()
}

fn outside_transaction() -> Result<(), Error> {
    if crate::provider::in_transaction() {
        return Err(Error::SplitTransaction);
    }
    Ok(())
}

impl<T: Record> Records<T> {
    /// Capture a check of this selection's live binding and retention grant.
    /// Call it on resumption and before releasing a retained result. It
    /// holds no lock between calls and does not check individual rows or freeze a route.
    pub(crate) fn binding_check(&self) -> Result<impl Fn() -> Result<(), Error> + use<T>, Error> {
        let (origin, membership) = self
            .choices
            .enter(|| Ok((selected::<T>()?, retention::selection::<T>(self.rows)?)))?;
        let choices = self.choices.clone();
        Ok(move || {
            choices.enter(|| {
                outside_transaction()?;
                origin.check(membership)
            })
        })
    }
}

impl linqr::rows::RowFamily for crate::query::Managed {
    type Timing = linqr::exec::AsyncAdapter;
}

/// Own only the native read. LinqR owns traversal, buffering and observation.
pub struct Reading<T: Record, U> {
    cursor: Cursor,
    origin: Selected<T>,
    membership: Option<Rows>,
    choices: crate::operation::Choices,
    decode: fn(Row<T>) -> Result<U, Error>,
    total: Option<u64>,
}

impl<T: Record, U> AsyncCursor for Reading<T, U> {
    type Item = U;
    type Error = Error;
    fn output_total(&self) -> Option<u64> {
        self.total
    }
    fn check_delivery(&self) -> Result<(), Error> {
        self.choices.enter(|| {
            outside_transaction()?;
            self.origin.check(self.membership)
        })
    }
    fn poll_next_item(&mut self, cx: &mut Context<'_>) -> Poll<Result<Option<U>, Error>> {
        self.check_delivery()?;
        let Some(data) = std::task::ready!(self.cursor.as_mut().poll_next(cx)) else {
            return Poll::Ready(Ok(None));
        };
        Poll::Ready(
            (self.decode)(Row {
                data: data?,
                #[cfg(feature = "blob")]
                partition: self.origin.partition.clone(),
                #[cfg(feature = "blob")]
                source: self.origin.source.clone(),
                #[cfg(not(feature = "blob"))]
                model: std::marker::PhantomData,
            })
            .map(Some),
        )
    }
}

impl<T: Record, U: 'static, Mode> RowSource<U, Mode> for Records<T>
where
    Mode: crate::query::ReadAs<T, U, Row = U>,
{
    type Item = U;
    type Error = Error;
    type Cursor<'a> = Reading<T, U>;
    type OpenFuture<'a> = BoxFuture<'a, Result<(RunFacts, Reading<T, U>), Error>>;
    fn open_rows<'a>(mut self, plan: Plan<T, U, Mode>, with_total: bool) -> Self::OpenFuture<'a>
    where
        Self: 'a,
        U: 'a,
        Mode: 'a,
    {
        let choices = std::mem::take(&mut self.choices);
        Box::pin(async move {
            let open = async {
                let origin = selected::<T>()?;
                let membership = retention::selection::<T>(self.rows)?;
                origin.source.prepare().await?;
                let total = if with_total {
                    Some(origin.total(&self, membership, plan.count().plan()).await?)
                } else {
                    None
                };
                let scope = ReadScope {
                    partition: &origin.partition,
                    rows: membership,
                };
                let cursor = crate::provider::select(
                    scope,
                    self.visible.as_ref(),
                    plan.all().plan(),
                    None,
                    linqr::Fetch::All,
                    Mode::WHOLE,
                    |q| origin.source.read.scan(q),
                )?;
                Ok::<_, Error>((cursor, origin, membership, total))
            };
            let (cursor, origin, membership, total) = if choices.is_empty() {
                open.await?
            } else {
                choices.clone().run(open).await??
            };
            Ok((
                RunFacts::unknown(),
                Reading {
                    cursor,
                    origin,
                    membership,
                    choices,
                    decode: Mode::decode,
                    total,
                },
            ))
        })
    }
}

impl From<linqr::PageError<Error>> for Error {
    fn from(error: linqr::PageError<Error>) -> Self {
        match error {
            linqr::PageError::Source(reason) => reason,
            other => Error::Provider(Box::new(other)),
        }
    }
}
