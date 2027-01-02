//! Reuse one LinqR key predicate per distinct identity. Only Data knows
//! which output positions must receive independent observations.
use super::*;
use linqr::exec::{AllOp, Binding};
use linqr::{ExecAsync, Plan, Rule, WholeRow};
use std::collections::BTreeMap;

/// An ordered, lazy lookup. Absent and out-of-scope records both yield None.
#[must_use = "a lookup does no work until awaited"]
pub struct FindMany<T: Record> {
    positions: BTreeMap<Vec<Scalar>, Vec<usize>>,
    len: usize,
    model: std::marker::PhantomData<fn() -> T>,
}

type Answer<T> = Vec<Option<T>>;

// Reuse find's typed field mapping after taking ownership of a borrowed key.
pub(super) struct Encoded<'a>(pub(super) &'a [Scalar]);

impl<K> KeyArg<K> for Encoded<'_> {
    fn push_key_scalars(self, out: &mut Vec<Scalar>) {
        out.extend_from_slice(self.0);
    }
}

pub(super) fn key_rule<T: Record>(values: &[Scalar]) -> Result<Rule<T>, Error> {
    if values.is_empty()
        || values.len() != T::KEY_FIELDS.len()
        || !T::KEY_FIELDS
            .iter()
            .zip(values)
            .all(|(&field, value)| T::schema().col(field).domain.contains(value))
    {
        return Err(Error::InvalidValue);
    }
    let (plan, _) = T::plan().find(Encoded(values)).into_parts();
    Rule::try_from(plan).map_err(|_| Error::InvalidValue)
}

impl<T: Record> FindMany<T> {
    pub(super) fn new(keys: impl IntoIterator<Item = impl KeyArg<T::Key>>) -> Self {
        let mut positions = BTreeMap::<_, Vec<_>>::new();
        let mut len = 0;
        for key in keys {
            let mut values = Vec::with_capacity(T::KEY_FIELDS.len());
            key.push_key_scalars(&mut values);
            positions.entry(values).or_default().push(len);
            len += 1;
        }
        Self {
            positions,
            len,
            model: std::marker::PhantomData,
        }
    }

    fn batch(&self, plan: Plan<T>) -> Result<KeySelection<T>, Error> {
        let keys: Box<[_]> = self
            .positions
            .keys()
            .map(|values| key_rule::<T>(values))
            .collect::<Result<_, _>>()?;
        let question = filter_keys(&plan, &keys);
        Ok(KeySelection {
            plan,
            question,
            keys,
        })
    }

    fn arrange(mut self, rows: Vec<T>) -> Result<Answer<T>, Error> {
        let mut ordered = std::iter::repeat_with(|| None)
            .take(self.len)
            .collect::<Vec<_>>();
        for row in rows {
            let key = &identity(&row)?;
            let indices = self.positions.remove(key).ok_or(Error::Decode)?;
            let (&first, rest) = indices.split_first().ok_or(Error::Decode)?;
            for &index in rest {
                ordered[index] = Some(row.duplicate());
            }
            ordered[first] = Some(row);
        }
        Ok(ordered)
    }

    /// An empty lookup touches no store and has no binding to inspect.
    pub fn explain(&self) -> Result<Option<crate::Explanation>, Error> {
        if self.len == 0 {
            return Ok(None);
        }
        let batch = self.batch(T::plan())?;
        linqr::inspect::ExplainSource::explain(T::records(), batch.combined()).map(Some)
    }

    /// Deliver only keys still within this whole-record query. Seals and
    /// grants apply at the source. The requested keys follow every query
    /// stage, including offsets and limits. Repeated keys keep their slots.
    pub async fn within<S: WithinSelection<T>>(self, selection: S) -> Result<Answer<T>, S::Error> {
        selection.reopen(self).await
    }

    /// Check the complete lookup, including each key's use as a filter.
    #[cfg(feature = "guard")]
    pub async fn under(
        self,
        permit: &linqr::guard::Permit<'_, T>,
    ) -> Result<Answer<T>, linqr::guard::GuardedError<Error>> {
        use linqr::Under;
        self.within(T::records().under(permit).take(None)).await
    }
}

impl<T: Record> IntoFuture for FindMany<T> {
    type Output = Result<Answer<T>, Error>;
    type IntoFuture = BoxFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            if self.len == 0 {
                return Ok(Vec::new());
            }
            self.within(T::records().take(None)).await
        })
    }
}

// LinqR checks the combined question before handing its sealed source
// to Data. Retain the original pipeline solely to rebuild native chunks.
type All<T> = AllOp<T, WholeRow>;
/// A whole-record selection with its requested keys already bound.
/// A provider can run the combined question or partition the same keys
/// across statements in one native read snapshot.
pub struct KeySelection<T: HasKey> {
    plan: Plan<T>,
    question: Question<T, All<T>>,
    pub(super) keys: Box<[Rule<T>]>,
}

impl<T: Record> Binding for KeySelection<T> {
    type Entity = T;
    type Op = All<T>;
    fn question(&self) -> &Question<T, All<T>> {
        &self.question
    }
    fn detach(self) -> Question<T, All<T>> {
        self.question
    }
}

impl<T: Record> crate::query::ReadBinding for KeySelection<T> {
    fn batch(&self) -> Option<&Self> {
        Some(self)
    }
}

impl<T: HasKey> KeySelection<T> {
    pub fn combined(&self) -> &Question<T, All<T>> {
        &self.question
    }

    /// Every chunk narrows the same original window.
    pub fn chunks(
        &self,
        limit: std::num::NonZeroUsize,
    ) -> impl ExactSizeIterator<Item = Question<T, All<T>>> {
        self.keys
            .chunks(limit.get())
            .map(|keys| filter_keys(&self.plan, keys))
    }
}

fn filter_keys<T: HasKey>(plan: &Plan<T>, keys: &[Rule<T>]) -> Question<T, All<T>> {
    match any_key(keys) {
        Some(filter) => plan.query(filter.test()).all(),
        None => plan.take(0).all(),
    }
}

/// Form a balanced disjunction without making an empty lookup match all rows.
fn any_key<T: HasKey>(keys: &[Rule<T>]) -> Option<Rule<T>> {
    match keys {
        [] => None,
        [single] => Some(single.clone()),
        _ => {
            let (left, right) = keys.split_at(keys.len() / 2);
            Some(any_key(left)? | any_key(right)?)
        }
    }
}

mod private {
    pub trait Sealed {}
}

// LinqR hands us the original sealed Records only after authorizing this
// question. Return a check alongside that read, without exposing the source
// or issuing a second question to discover its retention membership.
#[cfg(feature = "store")]
struct CheckedRead<T: Record, U>(Question<T, AllOp<U, linqr::Projected>>);

#[cfg(feature = "store")]
impl<T: Record, U: kor::Projection> Binding for CheckedRead<T, U> {
    type Entity = T;
    type Op = AllOp<U, linqr::Projected>;
    fn question(&self) -> &Question<T, AllOp<U, linqr::Projected>> {
        &self.0
    }
    fn detach(self) -> Question<T, AllOp<U, linqr::Projected>> {
        self.0
    }
}

#[cfg(feature = "store")]
impl<T: Record, U: kor::Projection + Send>
    linqr::exec::QuestionAsync<Records<T>, (), crate::query::Managed, CheckedRead<T, U>>
    for AllOp<U, linqr::Projected>
{
    type Item = U;
    type Output = (Vec<U>, Box<dyn Fn() -> Result<(), Error> + Send + Sync>);
    type Error = Error;
    type Fut = BoxFuture<'static, Result<(Self::Output, linqr::RunReport), Error>>;

    fn answer_async(binding: CheckedRead<T, U>, source: Records<T>, _: ()) -> Self::Fut {
        Box::pin(async move {
            let check = source.binding_check()?;
            let result = binding.0.exec_async(source, ()).await;
            check()?;
            let (rows, report) = result?;
            Ok(((rows, Box::new(check) as _), report))
        })
    }
}

#[cfg(feature = "store")]
type CheckedRows<U, Check, E> = Result<(Vec<U>, Check), E>;

/// A whole-record query bound to managed records, with or without a permit.
pub trait WithinSelection<T: Record>: private::Sealed {
    type Error;
    /// Project once and retain a check of the route, retention grant and
    /// column permissions for work suspended between independent reads.
    /// Use outside a transaction. Reopen the selection for current rows.
    #[cfg(feature = "store")]
    fn read_checked<U: kor::Projection + Send>(
        self,
        projection: &Plan<T, U, linqr::Projected>,
    ) -> impl Future<
        Output = CheckedRows<U, impl Fn() -> Result<(), Self::Error> + Send + Sync, Self::Error>,
    > + Send;

    #[doc(hidden)]
    fn reopen(
        self,
        lookup: FindMany<T>,
    ) -> impl Future<Output = Result<Answer<T>, Self::Error>> + Send;
}

impl<T: Record> private::Sealed for Query<Records<T>> {}
impl<T: Record> WithinSelection<T> for Query<Records<T>> {
    type Error = Error;
    #[cfg(feature = "store")]
    async fn read_checked<U: kor::Projection + Send>(
        self,
        projection: &Plan<T, U, linqr::Projected>,
    ) -> CheckedRows<U, impl Fn() -> Result<(), Error> + Send + Sync, Error> {
        let (source, plan) = self.into_parts();
        let (answer, _) = CheckedRead(plan.then(projection).all())
            .exec_async(source, ())
            .await?;
        Ok(answer)
    }

    async fn reopen(self, lookup: FindMany<T>) -> Result<Answer<T>, Error> {
        let (source, plan) = self.into_parts();
        let (rows, _) = lookup.batch(plan)?.exec_async(source, ()).await?;
        lookup.arrange(rows)
    }
}

#[cfg(feature = "guard")]
use linqr::guard::{ColumnUsage, Columns, Denied, GuardedError, Restricted};

// The dispatch authorizes the complete question when it starts. Recheck
// the same column uses before releasing a result, without publishing a
// second access event or walking the disjunction for thousands of keys.
#[cfg(feature = "guard")]
fn authorized<T: Record, U, M>(
    columns: &Columns<'_, T>,
    plan: &Plan<T, U, M>,
    whole: bool,
) -> Result<(), Denied> {
    let mut result = Ok(());
    plan.visit_columns(whole, |field, usage| {
        if result.is_ok() {
            result = columns.check_column(T::schema().col(field), usage);
        }
    });
    result
}

#[cfg(feature = "guard")]
impl<T: Record> private::Sealed for Query<Restricted<'_, Records<T>>> {}
#[cfg(feature = "guard")]
impl<T: Record> WithinSelection<T> for Query<Restricted<'_, Records<T>>> {
    type Error = GuardedError<Error>;
    #[cfg(feature = "store")]
    async fn read_checked<U: kor::Projection + Send>(
        self,
        projection: &Plan<T, U, linqr::Projected>,
    ) -> CheckedRows<U, impl Fn() -> Result<(), Self::Error> + Send + Sync, Self::Error> {
        let (source, plan) = self.into_parts();
        let columns = source.columns().clone();
        let plan = plan.then(projection);
        let result = CheckedRead(plan.all()).exec_async(source, ()).await;
        authorized(&columns, &plan, false)?;
        let ((rows, binding), _) = result?;
        Ok((rows, move || {
            binding().map_err(GuardedError::Source)?;
            authorized(&columns, &plan, false).map_err(GuardedError::Denied)
        }))
    }

    async fn reopen(self, lookup: FindMany<T>) -> Result<Answer<T>, Self::Error> {
        let (source, plan) = self.into_parts();
        let batch = lookup.batch(plan.clone()).map_err(GuardedError::Source)?;
        let columns = source.columns().clone();
        let check_keys = || {
            for &key in T::KEY_FIELDS {
                columns.check_column(T::schema().col(key), ColumnUsage::Filter)?;
            }
            Ok::<_, Denied>(())
        };
        if batch.keys.is_empty() {
            check_keys()?;
        }
        let result = batch.exec_async(source, ()).await;
        authorized(&columns, &plan, true)?;
        check_keys()?;
        let (rows, _) = result?;
        lookup.arrange(rows).map_err(GuardedError::Source)
    }
}
