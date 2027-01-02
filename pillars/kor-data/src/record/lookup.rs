//! LinqR owns key dispatch and ordered reconciliation. Data applies the
//! original source restrictions and window before narrowing by requested keys.
use super::*;
use linqr::exec::{AllOp, Binding, Dispatch, FirstOp};
use linqr::{ExecAsync, Plan, Queryable, Rule, WholeRow, lookup::Lookup};

type Single<T> = Dispatch<Records<T>, Question<T, FirstOp<T, WholeRow>>, ()>;
type Answer<T> = Lookup<<T as HasKey>::Key, T>;

#[must_use]
pub struct Get<T: Record>(pub(super) Single<T>);
impl<T: Record> Get<T> {
    pub async fn require(self) -> Result<T, Error> {
        self.await?.ok_or(Error::NotFound)
    }
}
impl<T: Record> IntoFuture for Get<T> {
    type Output = Result<Option<T>, Error>;
    type IntoFuture = <Single<T> as IntoFuture>::IntoFuture;
    fn into_future(self) -> Self::IntoFuture {
        self.0.into_future()
    }
}

/// A batch owns its encoded keys, so borrowed strings need not outlive the call.
#[must_use]
pub struct GetMany<T: Record> {
    keys: Vec<Vec<Scalar>>,
    model: std::marker::PhantomData<fn() -> T>,
}

#[must_use]
pub struct MappedLookup<T: Record>(GetMany<T>);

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

impl<T: Record> GetMany<T> {
    pub(super) fn new(keys: impl IntoIterator<Item = impl KeyArg<T::Key>>) -> Self {
        let keys = keys
            .into_iter()
            .map(|key| {
                let mut values = Vec::with_capacity(T::KEY_FIELDS.len());
                key.push_key_scalars(&mut values);
                values
            })
            .collect();
        Self {
            keys,
            model: std::marker::PhantomData,
        }
    }

    fn batch(&self, plan: Plan<T>) -> Result<KeySelection<T>, Error> {
        let mut seen = std::collections::HashSet::new();
        let keys: Box<[_]> = self
            .keys
            .iter()
            .filter(|values| seen.insert(*values))
            .map(|values| key_rule::<T>(values))
            .collect::<Result<_, _>>()?;
        let question = filter_keys(&plan, &keys);
        Ok(KeySelection {
            plan,
            question,
            keys,
        })
    }

    fn arrange(self, rows: Vec<T>) -> Result<Answer<T>, Error>
    where
        T::Key: Queryable,
    {
        Lookup::try_new(self.keys.iter().map(|k| Encoded(k)), rows).map_err(|_| Error::Decode)
    }

    /// An empty lookup touches no store and has no binding to inspect.
    pub fn explain(&self) -> Result<Option<crate::Explanation>, Error> {
        if self.keys.is_empty() {
            return Ok(None);
        }
        let batch = self.batch(T::plan())?;
        linqr::inspect::ExplainSource::explain(T::records(), batch.combined()).map(Some)
    }

    /// Retain one entry per distinct key, including absent records.
    pub fn mapped(self) -> MappedLookup<T> {
        MappedLookup(self)
    }
}

impl<T: Record<Key: Queryable>> GetMany<T> {
    pub async fn require(self) -> Result<Vec<T>, Error> {
        let rows = self.mapped().await?;
        if rows.missing_keys().next().is_some() {
            return Err(Error::NotFound);
        }
        Ok(rows.into_values().collect())
    }
}

impl<T: Record<Key: Queryable>> IntoFuture for GetMany<T> {
    type Output = Result<Vec<T>, Error>;
    type IntoFuture = BoxFuture<'static, Self::Output>;
    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move { Ok(self.mapped().await?.into_values().collect()) })
    }
}

impl<T: Record<Key: Queryable>> MappedLookup<T> {
    /// Apply the requested keys after all stages of the bound query.
    pub async fn within<S: WithinSelection<T>>(self, selection: S) -> Result<Answer<T>, S::Error> {
        selection.reopen(self.0).await
    }

    #[cfg(feature = "guard")]
    pub async fn under(
        self,
        permit: &linqr::guard::Permit<'_, T>,
    ) -> Result<Answer<T>, linqr::guard::GuardedError<Error>> {
        use linqr::Under;
        self.within(linqr::Query::from_input(
            T::records().under(permit),
            Plan::new(),
        ))
        .await
    }
}

impl<T: Record<Key: Queryable>> IntoFuture for MappedLookup<T> {
    type Output = Result<Answer<T>, Error>;
    type IntoFuture = BoxFuture<'static, Self::Output>;
    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            if self.0.keys.is_empty() {
                return self.0.arrange(Vec::new());
            }
            self.within(T::all()).await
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
        lookup: GetMany<T>,
    ) -> impl Future<Output = Result<Answer<T>, Self::Error>> + Send
    where
        T::Key: Queryable;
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

    async fn reopen(self, lookup: GetMany<T>) -> Result<Answer<T>, Error>
    where
        T::Key: Queryable,
    {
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

    async fn reopen(self, lookup: GetMany<T>) -> Result<Answer<T>, Self::Error>
    where
        T::Key: Queryable,
    {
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
