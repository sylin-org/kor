#![forbid(unsafe_code)]
//! Exact semantic ranking over an existing managed selection.
mod engine;
pub use engine::{Engine, using};
#[cfg(feature = "vector")]
pub mod index;

use kor::{AppBuilder, Contribution, Module, Scope, ScopeError, assemble};
use kor_data::{Record, Records, WithinSelection};
use linqr::{
    FromRow, HasKey, LinqSource, Plan, Projected, Query,
    capture::{Leaf, LeafTerm, Val},
    exec::KeyArg,
    guard::{ColumnUsage, Restricted},
    ir::FieldId,
    query::SelectShape,
};
use std::{fmt, marker::PhantomData, panic::Location, pin::Pin, sync::Arc, task::Poll};

/// Only identity and the chosen text cross the ranking boundary.
struct Candidate<K> {
    key: K,
    text: String,
}

impl<K: FromRow> kor::Projection for Candidate<K> {}

impl<K: FromRow> FromRow for Candidate<K> {
    const WIDTH: usize = K::WIDTH + 1;

    fn try_from_row(
        it: &mut dyn Iterator<Item = linqr::ir::Scalar>,
    ) -> Result<Self, linqr::DecodeError> {
        Ok(Self {
            key: K::try_from_row(it)?,
            text: String::try_from_row(it)?,
        })
    }
}

struct Fields<T>(Val<String>, PhantomData<fn() -> T>);

impl<T: HasKey> SelectShape for Fields<T>
where
    T::Key: FromRow,
{
    type Out = Candidate<T::Key>;
    const ARITY: usize = T::KEY_FIELDS.len() + 1;

    fn terms(&self) -> Vec<LeafTerm> {
        T::KEY_FIELDS
            .iter()
            .copied()
            .map(LeafTerm::Field)
            .chain([self.0.term()])
            .collect()
    }
}

/// The text this host selects for its ranking provider.
pub struct Text<T: Record>(Plan<T, Candidate<T::Key>, Projected>);

pub fn text<T: Record>(read: impl Fn(&T::Proxy) -> Val<String>) -> Text<T>
where
    T::Key: FromRow,
{
    Text(T::plan().select(|t| Fields::<T>(read(t), PhantomData)))
}

impl<T: Record> Clone for Text<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

// A shared engine can serve multiple models, each with its own text and
// optional ranking implementation. Expose the resolved choices to Scope.
struct Bound<T, V>(Option<Arc<V>>, PhantomData<fn() -> T>);

fn resolve<T, V: Clone>(
    optional: bool,
) -> impl Fn(&[Contribution<'_, V>]) -> Result<Bound<T, V>, Error> {
    move |parts| {
        let value = match parts {
            [] if optional => None,
            [] => return Err(Error::Configuration),
            [only] => Some(Arc::new(only.value.clone())),
            [first, second, ..] => {
                return Err(Error::Duplicate(
                    std::any::type_name::<V>(),
                    first.origin,
                    second.origin,
                ));
            }
        };
        Ok(Bound(value, PhantomData))
    }
}

/// Install once per searchable model. Supply one text declaration and
/// engine with `.with(...)`. A ranking provider is optional.
pub fn install<T: Record>(app: AppBuilder) -> AppBuilder {
    let module = Module::new()
        .with(assemble(resolve::<T, Text<T>>(false)))
        .with(assemble(resolve::<T, Engine>(false)))
        .with(assemble(resolve::<T, Ranking<T>>(true)));
    app.with(module)
        .context_from::<Bound<T, Text<T>>>()
        .context_from::<Bound<T, Engine>>()
        .context_from::<Bound<T, Ranking<T>>>()
}

fn current<T: Record, V: Send + Sync + 'static>() -> Result<Option<Arc<V>>, Error> {
    let installed = Scope::get::<Bound<T, V>>().map_err(|_| Error::Configuration)?;
    match Scope::get::<V>() {
        Ok(selected) => Ok(Some(selected)),
        Err(ScopeError::Missing { .. }) => Ok(installed.0.clone()),
        Err(_) => Err(Error::Configuration),
    }
}

#[derive(Debug)]
pub enum Error {
    Configuration,
    Duplicate(
        &'static str,
        &'static Location<'static>,
        &'static Location<'static>,
    ),
    Selection,
    Changed,
    Embedding(kor_ai::Error),
    Index,
}

impl From<kor_ai::Error> for Error {
    fn from(error: kor_ai::Error) -> Self {
        Self::Embedding(error)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Configuration => "Provide searchable text and an embedding engine in this scope.",
            Self::Duplicate(input, a, b) => return write!(f, "Duplicate {input} at {a} and {b}."),
            Self::Selection => "The selection could not be read.",
            Self::Changed => "The search could not be confirmed. Repeat it in the current scope.",
            Self::Embedding(e) => return e.fmt(f),
            Self::Index => "The selected index could not supply this comparison.",
        })
    }
}
impl std::error::Error for Error {}

type Scores<'a> = Pin<Box<dyn Future<Output = Result<Vec<f64>, Error>> + Send + 'a>>;
type Compare = dyn for<'a> Fn(&'a Engine, &'a [f32], &'a [String]) -> Scores<'a> + Send + Sync;

/// Optional exact L2 comparison over the eligible inputs.
/// Return one finite, nonnegative distance per input in the original order.
pub struct Ranking<T>(Arc<Compare>, PhantomData<fn() -> T>);

impl<T> Clone for Ranking<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone(), PhantomData)
    }
}

impl<T: 'static> Ranking<T> {
    pub fn new(
        compare: impl for<'a> Fn(&'a Engine, &'a [f32], &'a [String]) -> Scores<'a>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self(Arc::new(compare), PhantomData)
    }
    async fn compare(
        selected: Option<&Self>,
        engine: &Engine,
        prompt: &str,
        inputs: &[String],
    ) -> Result<Vec<f64>, Error> {
        let query = engine.point(prompt).await?;
        if let Some(r) = selected {
            return (r.0)(engine, &query, inputs).await;
        }
        let mut scores = Vec::with_capacity(inputs.len());
        for s in inputs {
            let point = engine.point(s).await?;
            scores.push(
                query
                    .iter()
                    .zip(point.iter())
                    .map(|(&a, &b)| (f64::from(a) - f64::from(b)).powi(2))
                    .sum::<f64>()
                    .sqrt(),
            );
        }
        Ok(scores)
    }
}

pub trait Similar: Sized {
    fn similar_to(self, prompt: &str) -> Ranked<'_, Self> {
        Ranked { rows: self, prompt }
    }
}
impl<T: Record> Similar for Query<Records<T>> {}
impl<T: Record> Similar for Query<Restricted<'_, Records<T>>> {}

#[must_use]
pub struct Ranked<'a, Q> {
    rows: Q,
    prompt: &'a str,
}

impl<T: Record> Ranked<'_, Query<Records<T>>>
where
    T::Key: Ord + KeyArg<T::Key> + linqr::Queryable + Send,
{
    /// Rank eligible inputs and deliver up to `limit` current winners.
    pub async fn take(self, limit: usize) -> Result<Vec<T>, Error> {
        self.rank(limit, |_, _| true).await
    }
}

impl<T: Record> Ranked<'_, Query<Restricted<'_, Records<T>>>>
where
    T::Key: Ord + KeyArg<T::Key> + linqr::Queryable + Send,
{
    /// A score orders the results. Check that use before submitting any text.
    pub async fn take(self, limit: usize) -> Result<Vec<T>, Error> {
        self.rank(limit, |source, fields| {
            fields.iter().all(|&field| {
                source
                    .columns()
                    .allows(T::schema().col(field), ColumnUsage::Sort)
            })
        })
        .await
    }
}

impl<T, S> Ranked<'_, Query<S>>
where
    T: Record,
    T::Key: Ord + KeyArg<T::Key> + linqr::Queryable + Send,
    S: LinqSource<Entity = T> + Clone,
    Query<S>: WithinSelection<T>,
{
    /// Rank eligible inputs, then reopen at most the requested winners.
    /// Skip gaps and stale inputs without starting another ranking.
    async fn rank(
        self,
        limit: usize,
        allowed: impl Fn(&S, &[FieldId]) -> bool,
    ) -> Result<Vec<T>, Error> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let text = Scope::get::<Bound<T, Text<T>>>().map_err(|_| Error::Configuration)?;
        let projection = &text.0.as_ref().ok_or(Error::Configuration)?.0;
        projection.prepare().map_err(|_| Error::Configuration)?;
        let fields = projection.needed_fields(false);
        let question = projection.first();
        let candidate = |row: &T| {
            std::slice::from_ref(row)
                .ask(&question)
                .map_err(|_| Error::Selection)?
                .ok_or(Error::Selection)
        };
        let engine = current::<T, Engine>()?.ok_or(Error::Configuration)?;
        let ranking = current::<T, Ranking<T>>()?;
        // Check the source's column grants before selecting any text.
        // Both executions retain the same restrictions and window.
        let (source, plan) = self.rows.into_parts();
        if !allowed(&source, &fields) {
            return Err(Error::Selection);
        }
        let read = async || {
            let (mut rows, binding) = plan
                .on(source.clone())
                .read_checked(projection)
                .await
                .map_err(|_| Error::Selection)?;
            rows.sort_by(|a, b| a.key.cmp(&b.key));
            let inputs: Vec<_> = rows.into_iter().map(|c| (c.key, c.text)).collect();
            Ok::<_, Error>((inputs, binding))
        };
        let (rows, binding) = read().await?;
        let search = async {
            if rows.is_empty() {
                return Ok(Vec::new());
            }
            let (keys, inputs): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
            let answer = Ranking::compare(ranking.as_deref(), &engine, self.prompt, &inputs).await;
            let distances = match answer {
                Ok(values)
                    if values.len() == inputs.len()
                        && values.iter().all(|d| d.is_finite() && *d >= 0.0) =>
                {
                    values
                }
                result => {
                    // A content-dependent failure cannot identify which input
                    // caused it. Check all of them before disclosing it.
                    let (fresh, _) = read().await?;
                    if fresh.len() != inputs.len()
                        || fresh
                            .iter()
                            .enumerate()
                            .any(|(i, (key, text))| *key != keys[i] || *text != inputs[i])
                    {
                        return Err(Error::Changed);
                    }
                    return Err(result.err().unwrap_or(Error::Index));
                }
            };
            let mut hits: Vec<_> = distances
                .into_iter()
                .zip(keys.into_iter().zip(inputs))
                .collect();
            // Stable order keeps equal distances in ascending key order.
            hits.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (winners, expected): (Vec<_>, Vec<_>) =
                hits.into_iter().take(limit).map(|(_, pair)| pair).unzip();
            let rows = T::get(winners)
                .mapped()
                .within(plan.on(source.clone()))
                .await
                .map_err(|_| Error::Selection)?;
            let mut delivered = Vec::new();
            for (row, expected) in rows.into_entries().into_iter().zip(expected) {
                if let Some(row) = row.value
                    && candidate(&row)?.text == expected
                {
                    delivered.push(row);
                }
            }
            Ok(delivered)
        };
        let mut search = std::pin::pin!(search);
        // A suspended future can be polled by a different scope.
        let same = || {
            allowed(&source, &fields)
                && binding().is_ok()
                && matches!(current::<T, Engine>(), Ok(Some(e)) if Arc::ptr_eq(&engine, &e))
                && Scope::get::<Bound<T, Text<T>>>().is_ok_and(|t| Arc::ptr_eq(&text, &t))
                && match (&ranking, current::<T, Ranking<T>>()) {
                    (None, Ok(None)) => true,
                    (Some(a), Ok(Some(b))) => Arc::ptr_eq(a, &b),
                    _ => false,
                }
        };
        std::future::poll_fn(|cx| {
            if !same() {
                return Poll::Ready(Err(Error::Changed));
            }
            let result = search.as_mut().poll(cx);
            if result.is_ready() && !same() {
                return Poll::Ready(Err(Error::Changed));
            }
            result
        })
        .await
    }
}
