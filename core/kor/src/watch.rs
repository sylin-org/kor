//! Observe occurrences and changing answers. A question stays idle until its first listener.
//! Use [`Change::Entered`], [`Change::Modified`] or [`Change::Exited`] when you want
//! to own a subscription directly.
use crate::Scope;
use std::fmt;
use std::sync::{Arc, Mutex, Weak};
use std::task::{Poll, Waker};

mod answer;
mod time;
pub use time::WatchClock;
mod reaction;
pub use reaction::Reaction;
pub(crate) use reaction::within;
mod events;
mod hub;
pub use events::{Diagnostics, EventWatch, Events};
mod source;
pub use source::{Observation, Signal, Source, Watch};
mod host;
pub(crate) use host::Capabilities;
pub use host::{CapabilityWatch, ConsumerWatch, Listener, WatchRule};

/// Which change to the listener's visible answer deserves a callback?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Entered,
    Modified,
    Exited,
}

/// A failed registration or an interruption to an active observation.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WatchError {
    Closed,
    WrongHost,
    MissingClock,
    ClockRegression,
    Revoked,
    Full,
    Incomplete,
    Capacity { limit: usize },
    Gap { expected: u64, observed: u64 },
    Eval(String),
    Source(String),
}

impl fmt::Display for WatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => f.write_str("The observation has ended."),
            Self::MissingClock => f.write_str("Supply a WatchClock in the scope of a timed watch."),
            Self::ClockRegression => f.write_str("Watch time cannot move backwards."),
            Self::WrongHost => f.write_str("This watch belongs to a different app. Use Capability::watch for a reusable declaration."),
            Self::Revoked => f.write_str("Access ended. Establish a new baseline under the current grant."),
            Self::Full => f.write_str("The pending queue is full. Retry a refused publication or subscribe to a new baseline for a stopped listener."),
            Self::Incomplete => f.write_str("A partial answer cannot establish exits. Supply a complete snapshot."),
            Self::Capacity { limit } => write!(f, "The visible answer exceeds its limit of {limit} rows."),
            Self::Gap { expected, observed } => write!(f, "Expected revision {expected}, received {observed}. Subscribe again from a complete baseline."),
            Self::Eval(message) => write!(f, "Invalid watch predicate. {message}"),
            Self::Source(message) => f.write_str(message),
        }
    }
}
impl std::error::Error for WatchError {}

/// A revocable grant. Give each independently revocable group its own grant.
/// Revoking wakes all its listeners even when their sources are idle.
#[derive(Clone, Default)]
pub struct Access(Arc<Mutex<Grant>>);

#[derive(Default)]
struct Grant {
    ended: Option<WatchError>,
    users: Vec<Weak<Control>>,
}

impl Access {
    pub fn new() -> Self {
        Self::default()
    }

    /// Refuse subsequent admissions. Previously admitted callbacks can finish.
    pub fn revoke(&self) {
        self.close(WatchError::Revoked);
    }

    pub(crate) fn close(&self, reason: WatchError) {
        let users = {
            let mut grant = self.0.lock().unwrap();
            if grant.ended.is_some() {
                return;
            }
            grant.ended = Some(reason.clone());
            std::mem::take(&mut grant.users)
        };
        for control in users.into_iter().filter_map(|w| w.upgrade()) {
            control.fail(reason.clone());
        }
    }

    fn attach(&self, control: &Arc<Control>) -> Result<(), WatchError> {
        if control
            .state
            .lock()
            .unwrap()
            .grants
            .iter()
            .any(|g| Arc::ptr_eq(&g.0, &self.0))
        {
            return control.check();
        }
        let mut grant = self.0.lock().unwrap();
        if let Some(error) = &grant.ended {
            return Err(error.clone());
        }
        grant.users.retain(|w| w.strong_count() != 0);
        grant.users.push(Arc::downgrade(control));
        drop(grant);
        control.state.lock().unwrap().grants.push(self.clone());
        control.check()
    }
}

#[derive(Default)]
struct State {
    ended: bool,
    supervised: bool,
    error: Option<WatchError>,
    detach: Option<Box<dyn FnOnce() + Send>>,
    grants: Vec<Access>,
    running: usize,
    waiters: Vec<Weak<Waker>>,
}

struct Control {
    scope: Option<Scope>,
    state: Mutex<State>,
}

impl State {
    fn check(&self) -> Result<(), WatchError> {
        if self.ended {
            return Err(self.error.clone().unwrap_or(WatchError::Closed));
        }
        for grant in &self.grants {
            if let Some(error) = &grant.0.lock().unwrap().ended {
                return Err(error.clone());
            }
        }
        Ok(())
    }

    fn wakes(&mut self) -> Vec<Weak<Waker>> {
        if self.ended && self.running == 0 {
            std::mem::take(&mut self.waiters)
        } else {
            Vec::new()
        }
    }
}

struct Admission<'a>(&'a Control);
impl Drop for Admission<'_> {
    fn drop(&mut self) {
        let mut state = self.0.state.lock().unwrap();
        state.running -= 1;
        let wake = state.wakes();
        drop(state);
        for w in wake.into_iter().filter_map(|w| w.upgrade()) {
            w.wake_by_ref();
        }
    }
}

impl Control {
    fn on_stop(&self, remove: impl FnOnce() + Send + 'static) {
        let mut state = self.state.lock().unwrap();
        if state.ended {
            drop(state);
            remove();
        } else {
            state.detach = Some(Box::new(remove));
        }
    }

    fn finish(&self, error: Option<WatchError>) {
        let mut state = self.state.lock().unwrap();
        if state.ended {
            return;
        }
        state.ended = true;
        state.error = error;
        let failure = state.error.clone().filter(|_| state.supervised);
        let remove = state.detach.take();
        state.running += 1;
        drop(state);
        let _release = Admission(self);
        if let Some(remove) = remove {
            remove();
        }
        if let (Some(scope), Some(error)) = (&self.scope, failure) {
            scope.report_reaction(error);
        }
    }

    fn fail(&self, error: WatchError) {
        self.finish(Some(error));
    }
    fn stop(&self) {
        self.finish(None);
    }
    fn check(&self) -> Result<(), WatchError> {
        self.state.lock().unwrap().check()
    }

    fn enter(&self) -> Option<Admission<'_>> {
        let mut state = self.state.lock().unwrap();
        state.check().ok()?;
        state.running += 1;
        Some(Admission(self))
    }

    fn invoke<R>(&self, f: impl FnOnce() -> R) -> Option<R> {
        let _active = self.enter()?;
        match &self.scope {
            Some(scope) => scope.callback(f),
            None => Some(Scope::within(None, f)),
        }
    }
}

/// An owned registration. Dropping it stops new callbacks. Use [`Self::finished`]
/// to wait for admitted work, including when access changes in a quiet period.
#[must_use = "hold the subscription for as long as the listener is wanted"]
pub struct Subscription {
    control: Arc<Control>,
    // A scope can own an optional diagnostic without adopting its failures.
    independent: bool,
    // A manual listener may be the only owner of a temporary source. Keep
    // the producer on the external handle, outside the hub and its sinks.
    _producer: Option<Box<dyn Send + Sync>>,
}

impl Subscription {
    // Manual handles report their own failures. An adopted handle also
    // interrupts its owner, including when the next poll is otherwise idle.
    fn supervise(&self) {
        if self.independent {
            return;
        }
        let mut state = self.control.state.lock().unwrap();
        state.supervised = true;
        let failed = state.error.clone();
        drop(state);
        if let (Some(scope), Some(error)) = (&self.control.scope, failed) {
            scope.report_reaction(error);
        }
    }

    fn new() -> Self {
        let scope = Scope::current().ok();
        let control = Arc::new(Control {
            scope,
            state: Mutex::default(),
        });
        if let Some(scope) = &control.scope
            && let Err(error) = scope.access().attach(&control)
        {
            control.fail(error);
        }
        Self {
            control,
            independent: false,
            _producer: None,
        }
    }

    pub fn stop(&self) {
        self.control.stop();
    }
    pub fn is_active(&self) -> bool {
        self.control.check().is_ok()
    }
    pub fn error(&self) -> Option<WatchError> {
        self.control.state.lock().unwrap().error.clone()
    }

    /// Wait for detachment and for all callbacks already admitted to return.
    pub async fn finished(&self) -> Result<(), WatchError> {
        // A cancelled wait must release its executor even on a quiet source.
        let mut waiting = None;
        std::future::poll_fn(|cx| {
            let waker = Arc::new(cx.waker().clone());
            let mut state = self.control.state.lock().unwrap();
            if state.ended && state.running == 0 {
                return Poll::Ready(state.error.clone().map_or(Ok(()), Err));
            }
            state.waiters.retain(|w| w.strong_count() > 0);
            state.waiters.push(Arc::downgrade(&waker));
            drop(state);
            waiting = Some(waker);
            Poll::Pending
        })
        .await
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.stop();
    }
}
