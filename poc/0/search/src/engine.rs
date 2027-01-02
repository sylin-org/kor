use kor_ai::{Embed, Error, Vector};
use std::collections::VecDeque;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

type Point = Arc<[f32]>;
type Inference<'a> = Pin<Box<dyn Future<Output = Result<Point, Error>> + Send + 'a>>;

/// An embedding space and its optional reuse policy. Supply another engine
/// in a narrower scope to replace both, even for models of the same dimension.
#[derive(Clone)]
pub struct Engine {
    dimension: usize,
    profile: Option<String>,
    embed: Arc<dyn for<'a> Fn(&'a str) -> Inference<'a> + Send + Sync>,
    memo: Option<Arc<Memo>>,
}

struct Memo {
    capacity: usize,
    entries: Mutex<VecDeque<(String, Point)>>,
}

/// Select a model and the dimension it must produce. By default each
/// call to [`Engine::point`] runs the model and retains no input or result.
pub fn using<const N: usize>(model: impl Embed + 'static) -> Engine {
    let model = Arc::new(model);
    Engine {
        dimension: usize::from(Vector::<N>::dim()),
        profile: None,
        embed: Arc::new(move |text| {
            let model = model.clone();
            Box::pin(async move {
                // Vector<N> has already checked the dimension and finiteness.
                let vector = model.embed::<N>(text).await?;
                Ok(Arc::from(vector.as_slice()))
            })
        }),
        memo: None,
    }
}

impl Engine {
    pub fn dimension(&self) -> usize {
        self.dimension
    }

    /// Identify the embedding space for persistent indexes. Choose a distinct
    /// name for each model version and preprocessing recipe. A blank name
    /// leaves the engine unversioned. Changing the name clears retained points.
    #[must_use]
    pub fn versioned(mut self, name: impl Into<String>) -> Self {
        let name = name.into();
        let profile = (!name.trim().is_empty()).then_some(name);
        if self.profile != profile {
            self.profile = profile;
            if let Some(memo) = self.memo.take() {
                self = self.memoize(memo.capacity);
            }
        }
        self
    }

    pub fn profile(&self) -> Option<&str> {
        self.profile.as_deref()
    }

    /// Retain up to `capacity` exact input strings and successful points in
    /// insertion order. Zero disables reuse. Only share this engine where
    /// retaining the text is acceptable and equal inputs mean the same thing
    /// for its lifetime. Replace it when the model or that boundary changes.
    #[must_use]
    pub fn memoize(mut self, capacity: usize) -> Self {
        self.memo = (capacity != 0).then(|| {
            Arc::new(Memo {
                capacity,
                entries: Mutex::default(),
            })
        });
        self
    }

    /// Concurrent misses may each call the model. Each caller owns its work,
    /// so dropping a pending call leaves no entry or waiting callers.
    pub async fn point(&self, text: &str) -> Result<Arc<[f32]>, Error> {
        let Some(memo) = &self.memo else {
            return (self.embed)(text).await;
        };
        {
            let entries = memo.entries.lock().unwrap();
            if let Some((_, point)) = entries.iter().find(|(key, _)| key == text) {
                return Ok(point.clone());
            }
        }

        let point = (self.embed)(text).await?;
        let mut entries = memo.entries.lock().unwrap();
        // A concurrent call may have published this input while we awaited.
        if !entries.iter().any(|(key, _)| key == text) {
            if entries.len() == memo.capacity {
                entries.pop_front();
            }
            entries.push_back((text.to_owned(), point.clone()));
        }
        Ok(point)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_executor::block_on;
    use futures_lite::future::{poll_once, yield_now};
    use kor::{App, Scope};
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    struct Model {
        calls: Arc<AtomicUsize>,
        coordinate: f32,
    }

    impl Embed for Model {
        async fn embed<const N: usize>(&self, _: &str) -> Result<Vector<N>, Error> {
            self.calls.fetch_add(1, Relaxed);
            yield_now().await;
            Ok(Vector::new([self.coordinate; N]))
        }
    }

    fn engine(coordinate: f32) -> (Engine, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let engine = using::<2>(Model {
            calls: calls.clone(),
            coordinate,
        });
        (engine, calls)
    }

    #[test]
    fn reuse_is_explicit_exact_and_bounded() {
        block_on(async {
            let (model, calls) = engine(1.);
            assert_eq!(model.dimension(), 2);
            assert_eq!(calls.load(Relaxed), 0);
            model.point("x").await.unwrap();
            model.point("x").await.unwrap();
            assert_eq!(calls.load(Relaxed), 2);

            let model = model.memoize(2);
            for text in ["x", "x ", "x", "X", "x "] {
                model.point(text).await.unwrap();
            }
            assert_eq!(calls.load(Relaxed), 5);
            model.point("x").await.unwrap();
            assert_eq!(calls.load(Relaxed), 6);

            let model = model.memoize(0);
            model.point("x").await.unwrap();
            model.point("x").await.unwrap();
            assert_eq!(calls.load(Relaxed), 8);
        });
    }

    #[test]
    fn changing_the_profile_invalidates_reuse() {
        block_on(async {
            let (model, calls) = engine(1.);
            assert_eq!(model.profile(), None);
            let model = model.memoize(1).versioned("v1");
            assert_eq!(model.profile(), Some("v1"));
            model.point("x").await.unwrap();
            let model = model.versioned("v2");
            model.point("x").await.unwrap();
            model.point("x").await.unwrap();
            assert_eq!(calls.load(Relaxed), 2);
            assert_eq!(model.versioned(" ").profile(), None);
        });
    }

    #[test]
    fn overlapping_misses_and_cancellation_leave_one_slot_per_success() {
        block_on(async {
            let (model, calls) = engine(1.);
            let model = model.memoize(2);
            model.point("y").await.unwrap();
            assert!(poll_once(model.point("x")).await.is_none());
            let mut first = Box::pin(model.point("x"));
            assert!(poll_once(&mut first).await.is_none());
            model.point("x").await.unwrap();
            first.await.unwrap();
            assert_eq!(calls.load(Relaxed), 4);
            model.point("y").await.unwrap();
            model.point("x").await.unwrap();
            assert_eq!(calls.load(Relaxed), 4);
        });
    }

    #[test]
    fn failures_are_returned_and_can_be_retried() {
        struct Retry(AtomicUsize);
        impl Embed for Retry {
            async fn embed<const N: usize>(&self, _: &str) -> Result<Vector<N>, Error> {
                match self.0.fetch_add(1, Relaxed) {
                    0 => Err(Error::Unavailable),
                    1 => Vector::try_new([f32::NAN; N]).map_err(|_| Error::InvalidOutput),
                    _ => Ok(Vector::new([1.; N])),
                }
            }
        }

        block_on(async {
            let model = using::<3>(Retry(AtomicUsize::new(0))).memoize(1);
            assert_eq!(model.point("x").await, Err(Error::Unavailable));
            assert_eq!(model.point("x").await, Err(Error::InvalidOutput));
            assert_eq!(&*model.point("x").await.unwrap(), &[1.; 3]);
        });
    }

    #[test]
    fn a_scoped_replacement_has_its_own_space_and_lifetime() {
        async fn read() -> Point {
            Scope::get::<Engine>().unwrap().point("x").await.unwrap()
        }

        block_on(async {
            let (original, calls) = engine(1.);
            let (replacement, other_calls) = engine(2.);
            let app = App::new().context(original.memoize(1));
            let mut pending = Box::pin(app.scope(read()));
            assert!(poll_once(&mut pending).await.is_none());
            let other = app
                .scope(read())
                .with(replacement.memoize(1))
                .await
                .unwrap();
            assert_eq!(&*other, &[2.; 2]);
            assert_eq!(Arc::strong_count(&other_calls), 1);
            assert_eq!(&*pending.await.unwrap(), &[1.; 2]);
            assert_eq!(&*app.scope(read()).await.unwrap(), &[1.; 2]);
            assert_eq!(calls.load(Relaxed), 1);
        });
    }
}
