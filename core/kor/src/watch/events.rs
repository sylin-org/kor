//! Occurrences keep their publication boundaries, even for identical payloads.

use std::collections::{BTreeMap, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use linqr::prelude::{Queryable, Router, Rule, SubId};
use linqr::query::IntoFilter;

use super::{Access, Control, Subscription, WatchError};

/// Optional, synchronous evidence for one audience. Pass only a filtered
/// [EventWatch] to listeners. Use a fresh source for each separate audience.
/// A handler runs on the publishing thread, so keep it short. A concurrent
/// or recursive publication never queues behind an active delivery.
pub struct Diagnostics<T: Queryable> {
    events: Events<T>,
    missed: AtomicUsize,
}

impl<T: Queryable> Default for Diagnostics<T> {
    fn default() -> Self {
        Self {
            events: Events::bounded(0),
            missed: AtomicUsize::new(0),
        }
    }
}

impl<T: Queryable> Diagnostics<T> {
    /// The scope owns a reaction's lifetime. A failed diagnostic handler
    /// detaches without interrupting that scope.
    pub fn watch<R: IntoFilter<T>>(&self, predicate: impl Fn(&T::Proxy) -> R) -> EventWatch<T> {
        let mut watch = self.events.watch(predicate);
        watch.independent = true;
        watch
    }

    /// Offer once. A busy source, routing error or unwinding handler cannot
    /// reverse the effect being reported. No replay or durability is implied.
    pub fn publish(&self, event: T) {
        if !matches!(
            catch_unwind(AssertUnwindSafe(|| self.events.publish(event))),
            Ok(Ok(_))
        ) {
            self.missed.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Publications refused or interrupted, including partial delivery.
    /// Normal listener departure or revocation does not count as a gap.
    pub fn missed(&self) -> usize {
        self.missed.load(Ordering::Relaxed)
    }
}

/// Publish occurrences to interested listeners. Each `Events::new()` creates
/// an independent source. Cloning the source shares that one set of listeners.
///
/// ```
/// use kor::Events;
/// use std::sync::mpsc::channel;
///
/// #[derive(linqr::Queryable)]
/// struct Reading { pressure: i32 }
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let sensor = Events::<Reading>::new();
/// let high = sensor.watch(|r| r.pressure > 40);
/// let (send, recv) = channel();
/// let listener = high.subscribe(move |r| send.send(r.pressure).unwrap())?;
/// sensor.publish(Reading { pressure: 44 })?;
/// sensor.publish(Reading { pressure: 44 })?;
/// assert_eq!(recv.try_iter().collect::<Vec<_>>(), [44, 44]);
/// listener.stop();
/// # Ok(())
/// # }
/// ```
pub struct Events<T: Queryable> {
    state: Arc<Mutex<State<T>>>,
}

impl<T: Queryable> Clone for Events<T> {
    fn clone(&self) -> Self {
        Self {
            state: self.state.clone(),
        }
    }
}

struct State<T: Queryable> {
    router: Arc<Router<T>>,
    listeners: BTreeMap<SubId, Arc<Listener<T>>>,
    capacity: usize,
    pending: VecDeque<(T, Vec<SubId>)>,
    dispatching: bool,
}

struct Listener<T> {
    control: Arc<Control>,
    receive: Arc<dyn Fn(&T) + Send + Sync>,
}

impl<T: Queryable> Drop for State<T> {
    fn drop(&mut self) {
        for listener in self.listeners.values() {
            listener.control.fail(WatchError::Closed);
        }
    }
}

impl<T: Queryable> Default for Events<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Queryable> Events<T> {
    /// Allow up to 64 waiting occurrences while a handler runs.
    pub fn new() -> Self {
        Self::bounded(64)
    }

    /// Bound the waiting queue. A capacity of zero accepts a matching
    /// publication only if the caller can deliver it immediately.
    pub fn bounded(capacity: usize) -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                router: Arc::new(Router::new()),
                listeners: BTreeMap::new(),
                capacity,
                pending: VecDeque::new(),
                dispatching: false,
            })),
        }
    }

    /// Capture a rule. Declaring or refining it leaves the source idle.
    pub fn watch<R: IntoFilter<T>>(&self, predicate: impl Fn(&T::Proxy) -> R) -> EventWatch<T> {
        self.matching(T::rule(predicate))
    }

    /// Reuse a captured condition from another listener or contributor.
    pub fn matching(&self, rule: Rule<T>) -> EventWatch<T> {
        EventWatch {
            source: self.clone(),
            rule,
            access: Vec::new(),
            independent: false,
        }
    }

    /// Return the number of matches at admission. A listener can detach
    /// before its turn. The first publisher drives delivery on its thread.
    /// Concurrent and nested publications queue in admission order, or return
    /// [`WatchError::Full`] without accepting the occurrence.
    /// A panic detaches the failing listener. The driving publisher resumes
    /// unwinding after finishing accepted deliveries to other listeners.
    pub fn publish(&self, event: T) -> Result<usize, WatchError> {
        // Routing reads application-defined fields. Copy on write lets it run
        // outside the lock, while registration and removal stay infrequent.
        let matches = loop {
            let router = self.state.lock().unwrap().router.clone();
            let routed = router
                .route(&event)
                .map_err(|e| WatchError::Eval(e.to_string()));
            let mut state = self.state.lock().unwrap();
            // Admission fixes both listener membership and FIFO order. If a
            // listener arrived or left during routing, use the updated index.
            if !Arc::ptr_eq(&state.router, &router) {
                continue;
            }
            let matches = routed?;
            let count = matches.len();
            if count == 0 {
                return Ok(0);
            }
            if state.dispatching {
                if state.pending.len() == state.capacity {
                    return Err(WatchError::Full);
                }
                state.pending.push_back((event, matches));
                return Ok(count);
            }
            state.dispatching = true;
            break matches;
        };
        let count = matches.len();
        self.drain(event, matches);
        Ok(count)
    }

    fn drain(&self, event: T, matches: Vec<SubId>) {
        let mut next = Some((event, matches));
        let mut panic = None;
        while let Some((event, matches)) = next {
            for id in matches {
                let listener = self.state.lock().unwrap().listeners.get(&id).cloned();
                if let Some(listener) = listener {
                    // Preserve accepted work and hand the panic back to the
                    // driving publisher once the queue is consistent again.
                    let delivered = catch_unwind(AssertUnwindSafe(|| {
                        listener.control.invoke(|| (listener.receive)(&event));
                    }));
                    if let Err(payload) = delivered {
                        listener
                            .control
                            .fail(WatchError::Source("listener panicked".into()));
                        panic.get_or_insert(payload);
                    }
                }
            }
            let mut state = self.state.lock().unwrap();
            next = state.pending.pop_front();
            state.dispatching = next.is_some();
        }
        if let Some(payload) = panic {
            resume_unwind(payload);
        }
    }
}

/// A reusable question about future occurrences from a specific source.
pub struct EventWatch<T: Queryable> {
    source: Events<T>,
    rule: Rule<T>,
    access: Vec<Access>,
    independent: bool,
}

impl<T: Queryable> Clone for EventWatch<T> {
    fn clone(&self) -> Self {
        Self {
            source: self.source.clone(),
            rule: self.rule.clone(),
            access: self.access.clone(),
            independent: self.independent,
        }
    }
}

impl<T: Queryable> EventWatch<T> {
    /// Inspect the captured rule without attaching a listener.
    pub fn rule(&self) -> &Rule<T> {
        &self.rule
    }

    /// Narrow the question. The original branch remains available.
    pub fn watch<R: IntoFilter<T>>(&self, predicate: impl Fn(&T::Proxy) -> R) -> Self {
        Self {
            source: self.source.clone(),
            rule: self.rule.and(predicate),
            access: self.access.clone(),
            independent: self.independent,
        }
    }

    /// Require this grant in addition to any inherited from the parent.
    pub fn allowed_by(&self, grant: &Access) -> Self {
        let mut next = self.clone();
        next.access.push(grant.clone());
        next
    }
}

impl<T: Queryable + Send + Sync> EventWatch<T> {
    /// React to every matching occurrence in the active scope.
    /// The scope owns the subscription. An occurrence has no corresponding exit.
    ///
    /// ```
    /// use kor::{App, Events};
    /// use std::sync::mpsc::channel;
    ///
    /// #[derive(linqr::Queryable)]
    /// struct Reading { pressure: i32 }
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let sensor = Events::<Reading>::new();
    /// let high = sensor.watch(|r| r.pressure > 40);
    /// let (send, recv) = channel();
    /// let app = App::builder().build()?;
    /// app.run(|| {
    ///     let send = send.clone();
    ///     high.when(move |r| send.send(r.pressure).unwrap());
    ///     sensor.publish(Reading { pressure: 44 }).unwrap();
    ///     sensor.publish(Reading { pressure: 44 }).unwrap();
    /// })?;
    /// assert_eq!(sensor.publish(Reading { pressure: 44 })?, 0);
    /// assert_eq!(recv.try_iter().collect::<Vec<_>>(), [44, 44]);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Panics
    /// A bare reaction needs a running scope or a declaration block. Use
    /// [`Self::subscribe`] to keep a subscription directly.
    #[track_caller]
    pub fn when(&self, receive: impl Fn(&T) + Send + Sync + 'static) {
        let events = self.clone();
        let receive = Arc::new(receive);
        super::reaction::declare(super::Listener::new(move || {
            let mut subscription = Subscription::new();
            subscription.independent = events.independent;
            if let Err(error) = events.attach(&subscription.control, receive.clone()) {
                if !events.independent {
                    return Err(error);
                }
                // A grant may have ended before installation. The reaction
                // stays closed without interrupting the operation it observes.
                subscription.control.fail(error);
            }
            Ok(subscription)
        }));
    }

    /// Subscribe immediately. Keep the returned handle for as long as
    /// delivery should continue, or use [`Self::when`] for scoped ownership.
    pub fn subscribe(
        &self,
        receive: impl Fn(&T) + Send + Sync + 'static,
    ) -> Result<Subscription, WatchError> {
        let subscription = Subscription::new();
        self.attach(&subscription.control, Arc::new(receive))?;
        Ok(subscription)
    }

    fn attach(
        &self,
        control: &Arc<Control>,
        receive: Arc<dyn Fn(&T) + Send + Sync>,
    ) -> Result<(), WatchError> {
        control.check()?;
        for grant in &self.access {
            grant.attach(control)?;
        }
        let listener = Arc::new(Listener {
            control: control.clone(),
            receive,
        });
        let source = Arc::downgrade(&self.source.state);
        let id = {
            let mut state = self.source.state.lock().unwrap();
            let id = Arc::make_mut(&mut state.router)
                .subscribe(self.rule.clone())
                .map_err(|e| WatchError::Eval(e.to_string()))?;
            state.listeners.insert(id, listener);
            id
        };
        control.on_stop(move || {
            if let Some(source) = source.upgrade() {
                let mut state = source.lock().unwrap();
                Arc::make_mut(&mut state.router).unsubscribe(id);
                let listener = state.listeners.remove(&id);
                drop(state);
                drop(listener);
            }
        });
        control.check()
    }
}
