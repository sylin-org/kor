//! LinqR prepares the cursor, order, offset and lookahead. Both native
//! reads share the selected binding. Snapshot semantics belong to the source.
use super::*;
use crate::record;
use linqr::{CountedPage, FromRow, SeekPage, exec::SeekOp};

type Answer<O, M> = ObserveScalarFuture<BoxFuture<'static, Result<O, Error>>, O, M>;

fn page<T: Record, U: FromRow, C: 'static, O: 'static>(
    mut source: Records<T>,
    question: linqr::Question<T, SeekOp<U, C>>,
    count: Option<linqr::ir::LogicalPlan<T>>,
    finish: fn(SeekPage<U>, usize) -> O,
) -> BoxFuture<'static, Result<O, Error>> {
    let choices = std::mem::take(&mut source.choices);
    let work = async move {
        let prepared = question.into_prepared_seek().map_err(Error::Page)?;
        let (origin, rows) = record::selection(&source)?;
        origin.source.prepare().await?;
        let total = if let Some(count) = count {
            let value = origin.total(&source, rows, &count).await?;
            usize::try_from(value).map_err(|_| Error::Decode)?
        } else {
            0
        };
        let result = origin
            .read(
                &source,
                rows,
                prepared.logical_plan(),
                None,
                Fetch::All,
                std::any::TypeId::of::<U>() == std::any::TypeId::of::<T>(),
            )
            .await?;
        origin.check(rows)?;
        let page = prepared
            .finish_rows(result.into_iter().map(|row| row.values).collect())
            .map_err(|_| Error::Decode)?;
        #[cfg(feature = "blob")]
        for item in &page.items {
            if let Some(row) = (item as &dyn std::any::Any).downcast_ref::<T>() {
                origin.source.read.attach(&origin.partition, row)?;
            }
        }
        Ok(finish(page, total))
    };
    if choices.is_empty() {
        Box::pin(work)
    } else {
        Box::pin(async move { choices.run(work).await? })
    }
}

impl<T: Record, U: FromRow, M: Observe<SeekPage<U>>, Q: Binding<Entity = T, Op = Self>>
    QuestionAsync<Records<T>, M, Managed, Q> for SeekOp<U>
{
    type Item = SeekPage<U>;
    type Output = Self::Item;
    type Error = Error;
    type Fut = Answer<Self::Item, M>;

    fn answer_async(binding: Q, source: Records<T>, monitor: M) -> Self::Fut {
        let work = page(source, binding.detach(), None, |page, _| page);
        Self::Fut::new(work, monitor, Instant::now(), RunFacts::output(1))
    }
}

impl<T: Record, U: FromRow, M: Observe<CountedPage<U>>, Q: Binding<Entity = T, Op = Self>>
    QuestionAsync<Records<T>, M, Managed, Q> for SeekOp<U, RowCount>
{
    type Item = CountedPage<U>;
    type Output = Self::Item;
    type Error = Error;
    type Fut = Answer<Self::Item, M>;

    fn answer_async(binding: Q, source: Records<T>, monitor: M) -> Self::Fut {
        let question = binding.detach();
        let count = question.count_plan();
        let work = page(source, question, Some(count), |page, total| CountedPage {
            items: page.items,
            next: page.next,
            has_more: page.has_more,
            total,
        });
        Self::Fut::new(work, monitor, Instant::now(), RunFacts::output(1))
    }
}
