#![forbid(unsafe_code)]
//! Exact semantic ranking over an existing managed selection.
mod engine;
pub use engine::{Engine, using};
#[cfg(feature = "vector")]
pub mod index;

use kor::{Scope, ScopeError};
use kor_data::{Record, Records};
use linqr::{LinqSource, Query, Rule, ScopeExt};
use std::{fmt, marker::PhantomData, pin::Pin, sync::Arc, task::Poll};

/// Install one approved input per model with AppBuilder::context.
pub struct Text<T: Record> {
    read: fn(&T) -> &str,
    grants: Vec<Box<Grant<T>>>,
}
type Current = Box<dyn Fn() -> bool + Send + Sync>;
type Grant<T> = dyn Fn() -> Result<(Rule<T>, Current), ScopeError> + Send + Sync;

pub fn text<T: Record>(read: fn(&T) -> &str) -> Text<T> {
    Text {
        read,
        grants: Vec::new(),
    }
}

impl<T: Record> Text<T> {
    /// Intersect every search with the current audience's grant. Supply a
    /// new immutable scoped fact on login or when the assignment changes.
    #[must_use]
    pub fn under<A: Send + Sync + 'static>(mut self, rule: fn(&A) -> Rule<T>) -> Self {
        self.grants.push(Box::new(move || {
            let audience = Scope::get::<A>()?;
            let eligible = rule(&audience);
            Ok((
                eligible,
                Box::new(move || Scope::get::<A>().is_ok_and(|now| Arc::ptr_eq(&now, &audience))),
            ))
        }));
        self
    }
}

#[derive(Debug)]
pub enum Error {
    Configuration,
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
pub struct Ranking<T>(Box<Compare>, PhantomData<fn() -> T>);

impl<T: 'static> Ranking<T> {
    pub fn new(
        compare: impl for<'a> Fn(&'a Engine, &'a [f32], &'a [String]) -> Scores<'a>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self(Box::new(compare), PhantomData)
    }
    fn current() -> Result<Option<Arc<Self>>, Error> {
        match Scope::get::<Self>() {
            Ok(selected) => Ok(Some(selected)),
            Err(ScopeError::Missing { .. }) => Ok(None),
            Err(_) => Err(Error::Configuration),
        }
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

pub trait Similar<T: Record> {
    fn similar_to(self, prompt: &str) -> Ranked<'_, T>;
}
impl<T: Record> Similar<T> for Query<Records<T>> {
    fn similar_to(self, prompt: &str) -> Ranked<'_, T> {
        Ranked { rows: self, prompt }
    }
}
#[must_use]
pub struct Ranked<'a, T: Record> {
    rows: Query<Records<T>>,
    prompt: &'a str,
}
impl<T: Record> Ranked<'_, T>
where
    T::Key: Ord,
{
    /// Compare the eligible inputs, then repeat the original selection.
    /// Only the second read supplies deliverable rows.
    pub async fn take(self, limit: usize) -> Result<Vec<T>, Error> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let text = Scope::get::<Text<T>>().map_err(|_| Error::Configuration)?;
        let engine = Scope::get::<Engine>().map_err(|_| Error::Configuration)?;
        let ranking = Ranking::<T>::current()?;
        let (mut source, plan) = self.rows.into_parts();
        let mut audience = Vec::new();
        for grant in &text.grants {
            let (rule, check) = grant().map_err(|_| Error::Selection)?;
            source = source.seal(&rule);
            audience.push(check);
        }
        let binding = source.binding_check().map_err(|_| Error::Selection)?;
        let question = plan.all();
        let read = async || {
            let mut rows: Vec<T> = source
                .clone()
                .ask(&question)
                .await
                .map_err(|_| Error::Selection)?;
            rows.sort_by_key(T::key);
            Ok::<_, Error>(rows)
        };
        let search = async {
            let rows = read().await?;
            if rows.is_empty() {
                return Ok(Vec::new());
            }
            let (keys, inputs): (Vec<_>, Vec<_>) = rows
                .into_iter()
                .map(|row| (row.key(), (text.read)(&row).to_owned()))
                .unzip();
            // Even a refusal can reveal something about a revoked input.
            let answer = Ranking::compare(ranking.as_deref(), &engine, self.prompt, &inputs).await;
            let fresh = read().await?;
            if fresh.len() != inputs.len()
                || fresh
                    .iter()
                    .enumerate()
                    .any(|(i, row)| row.key() != keys[i] || (text.read)(row) != inputs[i])
            {
                return Err(Error::Changed);
            }
            let distances = answer?;
            if distances.len() != inputs.len()
                || distances.iter().any(|d| !d.is_finite() || *d < 0.0)
            {
                return Err(Error::Index);
            }
            let mut hits: Vec<_> = distances.into_iter().zip(fresh).collect();
            hits.sort_by(|a, b| a.0.total_cmp(&b.0));
            Ok(hits.into_iter().take(limit).map(|(_, row)| row).collect())
        };
        let mut search = std::pin::pin!(search);
        // A suspended future can be polled by a different scope.
        let same = || {
            binding().is_ok()
                && audience.iter().all(|check| check())
                && Scope::get::<Engine>().is_ok_and(|e| Arc::ptr_eq(&engine, &e))
                && Scope::get::<Text<T>>().is_ok_and(|t| Arc::ptr_eq(&text, &t))
                && match (&ranking, Ranking::<T>::current()) {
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
