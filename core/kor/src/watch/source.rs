use super::answer::{Answer, Key};
use super::hub::{Hub, Open, Reader, Receive, Snapshot};
use super::{Access, Change, Listener, Reaction, Subscription, WatchError, reaction};
use super::{Control, WatchClock};
use linqr::{Delta, Queryable, Rule, query::IntoFilter};
use linqr_stream::KeyedChange;
use std::collections::BTreeMap;
use std::ops::Deref;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A weak invalidation handle. A signal during a read requests one more read.
/// An old handle cannot reach a later acquisition.
#[derive(Clone)]
pub struct Signal(pub(super) Arc<dyn Fn(Refresh) -> Result<(), WatchError> + Send + Sync>);

#[derive(Clone, Copy)]
pub(super) enum Refresh {
    Invalidate,
    Sample,
}

impl Signal {
    pub fn refresh(&self) -> Result<(), WatchError> {
        (self.0)(Refresh::Invalidate)
    }

    /// Sample the latest answer when idle. A timer tick carries no evidence
    /// of a change and can be skipped while an existing read is in flight.
    /// Use `refresh` for a known change that must invalidate an earlier read.
    pub fn sample(&self) -> Result<(), WatchError> {
        (self.0)(Refresh::Sample)
    }
}

/// One shareable source of complete keyed answers. Use a separate instance
/// for each incompatible binding, authority or consistency contract.
pub struct Source<T, K> {
    pub(super) hub: Arc<Hub<T>>,
    key: Key<T, K>,
}

impl<T, K> Clone for Source<T, K> {
    fn clone(&self) -> Self {
        Self {
            hub: self.hub.clone(),
            key: self.key.clone(),
        }
    }
}

impl<T: Queryable + Send + Sync, K: 'static> Source<T, K> {
    /// Read the current complete answer at first demand and on refresh.
    /// Use [`Self::connect`] if the source needs to subscribe first.
    pub fn new(
        key: impl Fn(&T) -> K + Send + Sync + 'static,
        read: impl Fn() -> Result<Vec<T>, WatchError> + Send + Sync + 'static,
    ) -> Self {
        let read: Reader<T> = Arc::new(read);
        Self::from_open(key, Arc::new(move |_| Ok(read.clone())))
    }

    /// Subscribe before reading. Return a reader which owns the connection
    /// until the final listener leaves. Fail a partial read with [`WatchError::Incomplete`].
    pub fn connect<F>(
        key: impl Fn(&T) -> K + Send + Sync + 'static,
        open: impl Fn(Signal) -> Result<F, WatchError> + Send + Sync + 'static,
    ) -> Self
    where
        F: Fn() -> Result<Vec<T>, WatchError> + Send + Sync + 'static,
    {
        Self::from_open(key, Arc::new(move |signal| Ok(Arc::new(open(signal)?))))
    }

    fn from_open(key: impl Fn(&T) -> K + Send + Sync + 'static, open: Open<T>) -> Self {
        Self {
            hub: Hub::new(Some(open), None, crate::Scope::current().ok()),
            key: Arc::new(key),
        }
    }

    /// The producer supplies the initial state and every consecutive commit.
    pub fn ordered(
        key: impl Fn(&T) -> K + Send + Sync + 'static,
        revision: u64,
        rows: Vec<T>,
    ) -> Self {
        Self {
            hub: Hub::new(None, Some(Snapshot::new(revision, rows)), None),
            key: Arc::new(key),
        }
    }

    /// A host has no enclosing reader scope, even when built inside another app.
    pub(super) fn driven(key: impl Fn(&T) -> K + Send + Sync + 'static, read: Reader<T>) -> Self {
        Self {
            hub: Hub::new(Some(Arc::new(move |_| Ok(read.clone()))), None, None),
            key: Arc::new(key),
        }
    }

    /// Submit the complete final rows of one ordered commit. An interrupted
    /// history stops current listeners. A newer complete snapshot can seed a new one.
    pub fn commit(&self, revision: u64, rows: Vec<T>) -> Result<(), WatchError> {
        self.hub.commit(revision, rows)
    }

    /// Mark a refreshable source dirty. No demand means no read.
    pub fn refresh(&self) -> Result<(), WatchError> {
        self.hub.refresh(None, Refresh::Invalidate)
    }

    pub fn watch<R: IntoFilter<T>>(&self, predicate: impl Fn(&T::Proxy) -> R) -> Watch<T, K, T> {
        self.matching(T::rule(predicate))
    }

    /// Reuse an existing LinqR rule, including one from another contributor.
    pub fn matching(&self, rule: Rule<T>) -> Watch<T, K, T> {
        let hub = self.hub.clone();
        Watch::from_frames(
            rule,
            self.key.clone(),
            hub.ordered,
            Arc::new(move |control, receive, clock, gate| {
                hub.attach(control, receive, clock, gate)
            }),
        )
    }
}

// The same subscription owns delivery, cancellation and the baseline for
// direct answers and for views derived from the host's complete snapshots.
pub(super) type Attach<T> = dyn Fn(
        Arc<Control>,
        Receive<T>,
        Option<Arc<WatchClock>>,
        Option<Arc<reaction::Gate>>,
    ) -> Result<(), WatchError>
    + Send
    + Sync;

impl<T: Queryable, K> Watch<T, K> {
    pub(super) fn from_frames(
        rule: Rule<T>,
        key: Key<T, K>,
        ordered: bool,
        attach: Arc<Attach<T>>,
    ) -> Self {
        Self {
            attach,
            key,
            ordered,
            duration: Duration::ZERO,
            rule,
            project: Arc::new(T::duplicate),
            limit: usize::MAX,
            access: vec![],
        }
    }
}

/// An inert question. Refining a branch leaves its parent unchanged.
pub struct Watch<T: Queryable, K, V = T> {
    attach: Arc<Attach<T>>,
    key: Key<T, K>,
    ordered: bool,
    duration: Duration,
    rule: Rule<T>,
    project: Key<T, V>,
    limit: usize,
    access: Vec<Access>,
}

impl<T: Queryable, K, V> Clone for Watch<T, K, V> {
    fn clone(&self) -> Self {
        Self {
            attach: self.attach.clone(),
            key: self.key.clone(),
            ordered: self.ordered,
            duration: self.duration,
            rule: self.rule.clone(),
            project: self.project.clone(),
            limit: self.limit,
            access: self.access.clone(),
        }
    }
}

impl<T: Queryable, K, V> Watch<T, K, V> {
    pub fn rule(&self) -> &Rule<T> {
        &self.rule
    }

    pub fn watch<R: IntoFilter<T>>(&self, predicate: impl Fn(&T::Proxy) -> R) -> Self {
        Self {
            rule: self.rule.and(predicate),
            ..self.clone()
        }
    }

    pub fn allowed_by(&self, access: &Access) -> Self {
        let mut next = self.clone();
        next.access.push(access.clone());
        next
    }

    /// Require continuous membership for this long. Time starts with the
    /// baseline or entry. The active scope supplies a [WatchClock].
    pub fn for_at_least(&self, duration: Duration) -> Self {
        Self {
            duration,
            ..self.clone()
        }
    }

    /// Bound the number of visible rows in a complete answer.
    pub fn limit(&self, limit: usize) -> Self {
        Self {
            limit,
            ..self.clone()
        }
    }

    /// Compare only what this listener can see. Later projections operate
    /// on that result, so a projection cannot recover a discarded field.
    pub fn select<U>(&self, project: impl Fn(&V) -> U + Send + Sync + 'static) -> Watch<T, K, U>
    where
        V: 'static,
    {
        let prior = self.project.clone();
        Watch {
            attach: self.attach.clone(),
            key: self.key.clone(),
            ordered: self.ordered,
            duration: self.duration,
            rule: self.rule.clone(),
            limit: self.limit,
            access: self.access.clone(),
            project: Arc::new(move |row| project(&prior(row))),
        }
    }
}

type Rows<K, V> = Arc<BTreeMap<K, V>>;
struct View<K, V> {
    initial: Rows<K, V>,
    current: Rows<K, V>,
    revision: u64,
}
type SharedView<K, V> = Arc<Mutex<Option<View<K, V>>>>;

/// The listener owns its baseline, cursor and materialized answer.
#[must_use = "keep the observation while you want updates"]
pub struct Observation<K, V> {
    subscription: Subscription,
    view: SharedView<K, V>,
}

impl<K, V> From<Observation<K, V>> for Subscription {
    fn from(observation: Observation<K, V>) -> Self {
        observation.subscription
    }
}

impl<K, V> Deref for Observation<K, V> {
    type Target = Subscription;
    fn deref(&self) -> &Subscription {
        &self.subscription
    }
}

impl<K, V: Clone> Observation<K, V> {
    pub fn initial(&self) -> Result<Vec<V>, WatchError> {
        self.read(|v| v.initial.clone())
    }
    pub fn current(&self) -> Result<Vec<V>, WatchError> {
        self.read(|v| v.current.clone())
    }
    fn read(&self, which: impl FnOnce(&View<K, V>) -> Rows<K, V>) -> Result<Vec<V>, WatchError> {
        self.control.check()?;
        let rows = which(
            self.view
                .lock()
                .unwrap()
                .as_ref()
                .expect("established baseline"),
        );
        let values = rows.values().cloned().collect();
        self.control.check()?;
        Ok(values)
    }
    pub fn revision(&self) -> Result<u64, WatchError> {
        self.control.check()?;
        let revision = self
            .view
            .lock()
            .unwrap()
            .as_ref()
            .expect("established baseline")
            .revision;
        self.control.check()?;
        Ok(revision)
    }
}

impl<T: Queryable + Send + Sync, K: Ord + Clone + Send + Sync + 'static, V: Send + 'static>
    Watch<T, K, V>
{
    /// In the enclosing scope, respond when a key starts matching. Chain
    /// [`otherwise`](Reaction::otherwise) for the last visible value when
    /// it stops matching. Both branches share one silent baseline.
    ///
    /// # Panics
    /// A bare reaction needs a running scope or a declaration block. Use [`Self::on`]
    /// to keep a subscription directly.
    #[track_caller]
    pub fn when(&self, handler: impl Fn(&V) + Send + Sync + 'static) -> Reaction<V> {
        let query = self.clone();
        reaction::pair(handler, move |callback, gate| {
            Listener::new(move || {
                let callback = callback.clone();
                query.membership(move |change, row| callback(change, row), gate.clone())
            })
        })
    }

    fn membership(
        &self,
        handler: impl Fn(Change, &V) + Send + 'static,
        gate: Option<Arc<reaction::Gate>>,
    ) -> Result<Subscription, WatchError> {
        // LinqR compares keys and positions. Keep the actual projected values
        // for departure even when a silent refresh updates an existing row.
        let (mut previous, mut incoming) = (Vec::new(), Vec::new());
        let project = self.project.clone();
        let ordered = self.ordered;
        self.subscribe(gate, move |control, answer, frame, now| {
            let update = match frame {
                Some(frame) => {
                    answer.observe(frame.revision, &frame.rows, ordered, now, |row| {
                        control.check()?;
                        let index = incoming.len();
                        incoming.push(project(row));
                        Ok(index)
                    })?
                }
                None => answer.tick(now)?,
            };
            control.check()?;
            if let Some(KeyedChange::Batch(edits)) = update {
                // A tick admits values already projected at the last read.
                let current = if frame.is_some() {
                    &incoming
                } else {
                    &previous
                };
                for edit in edits {
                    let (kind, row) = match edit {
                        Delta::Entered((_, i)) => (Change::Entered, &current[i]),
                        Delta::Exited((_, i)) => (Change::Exited, &previous[i]),
                        Delta::Modified { .. } => continue,
                    };
                    control.check()?;
                    handler(kind, row);
                }
            }
            if frame.is_some() {
                std::mem::swap(&mut previous, &mut incoming);
                incoming.clear();
            }
            Ok(())
        })
    }

    fn subscribe<W: PartialEq + Clone + Send + 'static>(
        &self,
        gate: Option<Arc<reaction::Gate>>,
        mut receive: impl FnMut(
            &Control,
            &mut Answer<T, K, W>,
            Option<&Snapshot<T>>,
            Duration,
        ) -> Result<(), WatchError>
        + Send
        + 'static,
    ) -> Result<Subscription, WatchError> {
        self.rule
            .validate()
            .map_err(|e| WatchError::Eval(e.to_string()))?;
        let mut subscription = Subscription::new();
        subscription._producer = Some(Box::new(self.attach.clone()));
        let control = subscription.control.clone();
        for access in &self.access {
            access.attach(&control)?;
        }
        control.check()?;
        let mut answer = Answer::new(self.rule.clone(), self.key.clone(), self.limit);
        let clock = if self.duration.is_zero() {
            None
        } else {
            answer.for_at_least(self.duration);
            Some(crate::Scope::get::<WatchClock>().map_err(|_| WatchError::MissingClock)?)
        };
        (self.attach)(
            subscription.control.clone(),
            Box::new(move |frame, now| receive(&control, &mut answer, frame, now)),
            clock,
            gate,
        )?;
        Ok(subscription)
    }
}

impl<
    T: Queryable + Send + Sync,
    K: Ord + Clone + Send + Sync + 'static,
    V: PartialEq + Clone + Send + Sync + 'static,
> Watch<T, K, V>
{
    /// Keep an observation yourself, including its initial answer. Only
    /// subsequent transitions invoke the handler. Modified supplies the new
    /// visible value.
    pub fn on(
        &self,
        change: Change,
        handler: impl Fn(&V) + Send + Sync + 'static,
    ) -> Result<Observation<K, V>, WatchError> {
        self.listen(
            move |kind, row| {
                if kind == change {
                    handler(row);
                }
            },
            None,
        )
    }

    pub(super) fn listen(
        &self,
        handler: impl Fn(Change, &V) + Send + Sync + 'static,
        gate: Option<Arc<reaction::Gate>>,
    ) -> Result<Observation<K, V>, WatchError> {
        let view: SharedView<K, V> = Arc::new(Mutex::new(None));
        let output = view.clone();
        let project = self.project.clone();
        let ordered = self.ordered;
        let subscription = self.subscribe(gate, move |control, answer, frame, now| {
            let next = match frame {
                Some(frame) => {
                    answer.observe(frame.revision, &frame.rows, ordered, now, |row| {
                        control.check()?;
                        Ok(project(row))
                    })?
                }
                None => answer.tick(now)?,
            };
            let revision = answer.revision();
            control.check()?;
            let mut state = output.lock().unwrap();
            if let Some(visible) = state.as_mut() {
                let Some(update) = next else {
                    visible.revision = revision;
                    return Ok(());
                };
                let current = visible.current.clone();
                drop(state);
                let mut rows = (*current).clone();
                update.apply(&mut rows);
                control.check()?;
                {
                    // Publish the new cursor and rows together. The local
                    // Arc keeps the old values alive until the lock is free.
                    let mut published = output.lock().unwrap();
                    let view = published.as_mut().unwrap();
                    view.current = Arc::new(rows);
                    view.revision = revision;
                }
                if let KeyedChange::Batch(edits) = update {
                    for edit in edits {
                        let (kind, item) = match edit {
                            Delta::Entered(pair) => (Change::Entered, pair),
                            Delta::Exited(pair) => (Change::Exited, pair),
                            Delta::Modified { after, .. } => (Change::Modified, after),
                        };
                        control.check()?;
                        handler(kind, &item.1);
                    }
                }
            } else {
                let Some(KeyedChange::Baseline(rows)) = next else {
                    unreachable!("first answer is a baseline")
                };
                drop(state);
                let rows = Arc::new(rows.into_iter().collect::<BTreeMap<_, _>>());
                *output.lock().unwrap() = Some(View {
                    initial: rows.clone(),
                    current: rows,
                    revision,
                });
            }
            Ok(())
        })?;
        Ok(Observation { subscription, view })
    }
}
