//! LinqR supplies the plan. Authorize each individual delivery, even when
//! the caller drops a pending pull and resumes in another scope.
use crate::provider::{Cursor, ReadScope, Rows};
use crate::record::{Selected, current};
use crate::{Error, Record, Records, Row, retention, rules};
use futures_lite::Stream;
use kor::Scope;
use linqr::Query;
use std::task::{Context, Poll};

pub(crate) fn selected<T: Record>() -> Result<Selected<T>, Error> {
    rules::<T>().map_err(Error::Access)?;
    if crate::provider::in_transaction() {
        return Err(Error::SplitTransaction);
    }
    let selected = current::<T>()?;
    if Scope::get::<std::sync::Arc<Selected<T>>>().is_ok_and(|p| !selected.same_binding(&p)) {
        return Err(Error::RouteChanged);
    }
    Ok(selected)
}

impl<T: Record> Records<T> {
    /// Capture a check of this selection's live binding and retention grant.
    /// Call it on resumption and before releasing a retained result. It
    /// holds no lock between calls and does not check individual rows or freeze a route.
    pub fn binding_check(&self) -> Result<impl Fn() -> Result<(), Error> + use<T>, Error> {
        let origin = selected::<T>()?;
        let membership = retention::selection::<T>(self.rows)?;
        Ok(move || check(&origin, membership))
    }
}

fn check<T: Record>(origin: &Selected<T>, membership: Option<Rows>) -> Result<(), Error> {
    if !origin.same_binding(&selected::<T>()?)
        || retention::selection::<T>(membership.unwrap_or(Rows::Live))? != membership
    {
        return Err(Error::RouteChanged);
    }
    Ok(())
}

struct Reading<T: Record> {
    cursor: Cursor,
    origin: Selected<T>,
    membership: Option<Rows>,
}

impl<T: Record> Reading<T> {
    fn poll_row(&mut self, cx: &mut Context<'_>) -> Poll<Result<Option<Row<T>>, Error>> {
        check(&self.origin, self.membership)?;
        let Some(data) = std::task::ready!(self.cursor.as_mut().poll_next(cx)) else {
            return Poll::Ready(Ok(None));
        };
        Poll::Ready(Ok(Some(Row {
            data: data?,
            partition: self.origin.partition.clone(),
            source: self.origin.source.clone(),
        })))
    }
}

/// Read a managed selection one item at a time. The first pull opens the
/// source. Later pulls must still have the same binding and inspection grant.
pub trait ReadRows {
    type Item;
    fn rows(self) -> impl Stream<Item = Result<Self::Item, Error>> + Send + Unpin;
}

impl<T: Record, U: 'static, R: 'static + Send, Mode> ReadRows for Query<Records<T>, U, Mode>
where
    Mode: crate::query::ReadAs<T, U, Row = R>,
{
    type Item = R;
    fn rows(self) -> impl Stream<Item = Result<R, Error>> + Send + Unpin {
        let (request, plan) = self.into_parts();
        // Never leave a decoded page above the authority check. A suspended
        // producer can resume under a different host, even within one pull.
        let open = async move {
            if !request.keys.is_empty() {
                return Err(Error::Incompatible);
            }
            let origin = selected::<T>()?;
            let membership = retention::selection::<T>(request.rows)?;
            origin.source.prepare().await?;
            let scope = ReadScope {
                partition: &origin.partition,
                visible: request.visible.as_ref(),
                rows: membership,
            };
            let cursor = origin.source.read.scan(&scope, &plan.all(), Mode::WHOLE)?;
            Ok(Reading {
                cursor,
                origin,
                membership,
            })
        };
        enum State<F, T: Record> {
            Opening(F),
            Active(Reading<T>),
        }
        Box::pin(futures_lite::stream::try_unfold(
            State::Opening(open),
            |state| async move {
                let mut reader = match state {
                    State::Opening(open) => open.await?,
                    State::Active(reader) => reader,
                };
                let row = std::future::poll_fn(|cx| reader.poll_row(cx)).await?;
                row.map(|row| Mode::decode(row).map(|value| (value, State::Active(reader))))
                    .transpose()
            },
        ))
    }
}
