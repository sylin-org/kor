//! Shared acquisition driven by the host's own executor.

use std::collections::HashMap;
use std::fmt;
use std::future::poll_fn;
use std::ops::Deref;
use std::pin::Pin;
#[cfg(feature = "watch")]
use std::sync::Weak;
use std::sync::{Arc, Mutex, OnceLock};
use std::task::{Context, Poll, Waker};

use crate::{
    Lifecycle, Phase as ResourcePhase, Readiness, ResourceChange as Change, ResourceEvidence,
    Scope, Status,
};

type Task<R> = Pin<Box<dyn Future<Output = R> + Send>>;
type Open<T, E> = Task<Result<T, E>>;
type Retry<E> = dyn Fn(&E, usize) -> Option<Task<()>> + Send + Sync;
type Close<T> = Box<dyn Fn(T) -> Task<()> + Send + Sync>;
type Health = dyn Fn() -> Readiness + Send + Sync;

/// All waiters on one failed attempt share the original contributor error.
#[derive(Debug)]
pub enum LeaseError<E> {
    Open(Arc<E>),
    /// Shutdown stopped admission before this request received a lease.
    Closed,
}

impl<E: fmt::Display> fmt::Display for LeaseError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open(error) => error.fmt(f),
            Self::Closed => {
                f.write_str("The resource is closed. Request a lease from a running host.")
            }
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for LeaseError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Open(error) => Some(error.as_ref()),
            Self::Closed => None,
        }
    }
}

/// One compatibility boundary for a resource. Install a separate owner for
/// each distinct source, authority or consistency requirement. Construction
/// and inspection never call the opener.
pub struct Shared<T, E> {
    core: Arc<Core<T, E>>,
    readiness: Option<Arc<Health>>,
}

impl<T: Send + Sync + 'static, E: Send + Sync + 'static> Shared<T, E> {
    /// Open on first demand. The last user releases the value through Rust's `Drop`.
    pub fn new<F, Fut>(open: F) -> Self
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<T, E>> + Send + 'static,
    {
        Self::make(open, None)
    }

    /// Use when final release needs asynchronous work. Await [`Lease::release`]
    /// or [`Self::drain`] to finish it. A later acquisition also drives any
    /// unfinished close before it can open a replacement.
    pub fn with_shutdown<F, Fut, C, Done>(open: F, close: C) -> Self
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<T, E>> + Send + 'static,
        C: Fn(T) -> Done + Send + Sync + 'static,
        Done: Future<Output = ()> + Send + 'static,
    {
        Self::make(open, Some(Box::new(move |value| Box::pin(close(value)))))
    }

    fn make<F, Fut>(open: F, close: Option<Close<T>>) -> Self
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<T, E>> + Send + 'static,
    {
        Self {
            readiness: None,
            core: Arc::new(Core {
                scope: OnceLock::new(),
                #[cfg(feature = "watch")]
                readiness: OnceLock::new(),
                open: Box::new(move || Box::pin(open())),
                close,
                state: Mutex::new(State {
                    phase: Phase::Idle,
                    retry: None,
                    stopping: false,
                    failure: None,
                    last_change: None,
                    next: 0,
                    users: HashMap::new(),
                }),
            }),
        }
    }

    /// After an open fails, return a signal to wait for before trying again.
    /// The first failure is attempt 1. Returning `None` gives all waiters the
    /// original error, which is also the default without this option.
    ///
    /// Waiters share one signal. Losing the last waiter cancels recovery.
    /// The contributor chooses which failures are transient and supplies
    /// the delay or external notification.
    pub fn retry_when<W>(
        self,
        retry: impl Fn(&E, usize) -> Option<W> + Send + Sync + 'static,
    ) -> Self
    where
        W: Future<Output = ()> + Send + 'static,
    {
        let retry: Arc<Retry<E>> = Arc::new(move |error, attempt| {
            retry(error, attempt).map(|signal| Box::pin(signal) as Task<()>)
        });
        let old = self.core.state.lock().unwrap().retry.replace(retry);
        drop(old);
        self
    }

    /// Read an existing health observation while open. This callback must
    /// neither probe the service nor acquire a lease. An open resource with
    /// no observation has unknown readiness.
    pub fn readiness(mut self, read: impl Fn() -> Readiness + Send + Sync + 'static) -> Self {
        self.readiness = Some(Arc::new(read));
        self
    }

    /// Announce a change to the health observation of an open resource.
    /// Opening, lease count and release changes announce themselves. Without
    /// a live observer the host skips the read. This never requests a lease.
    #[cfg(feature = "watch")]
    pub fn health_changed(&self) {
        {
            let mut state = self.core.state.lock().unwrap();
            if matches!(state.phase, Phase::Ready(_)) {
                state.last_change = Some(Change::HealthChanged);
            }
        }
        self.core.changed();
    }

    /// Register on first poll. Dropping a pending request cancels only that
    /// request. A failed attempt returns the same error to all of its waiters.
    pub fn lease(
        &self,
    ) -> impl Future<Output = Result<Lease<T, E>, LeaseError<E>>> + Send + use<T, E> {
        let core = self.core.clone();
        async move {
            let claim = core.join(User::Waiting);
            let value = poll_fn(|cx| claim.poll(cx))
                .await?
                .expect("resource requested");
            Ok(Lease { value, claim })
        }
    }

    /// Finish pending shutdown. This does not revoke leases or open a resource.
    pub async fn drain(&self) {
        self.core.drain().await;
    }
}

impl<T: Send + Sync + 'static, E: Send + Sync + 'static> Lifecycle for Shared<T, E> {
    fn installed(&self, scope: Scope) {
        // Leases can outlive the host. Only the installation owns its reader.
        #[cfg(feature = "watch")]
        if let Some(read) = &self.readiness {
            let _ = self.core.readiness.set(Arc::downgrade(read));
        }
        let _ = self.core.scope.set(scope);
    }

    fn status(&self) -> Status {
        self.core.status(self.readiness.as_deref())
    }

    fn evidence(&self) -> Option<ResourceEvidence> {
        let state = self.core.state.lock().unwrap();
        let stopped = state.stopping || self.core.host_closed();
        let phase = state.resource_phase(stopped);
        Some(ResourceEvidence {
            phase,
            leases: state.lease_count(),
            waiting: if stopped {
                0
            } else {
                state
                    .users
                    .values()
                    .filter(|(user, _)| matches!(user, User::Waiting))
                    .count()
            },
            retrying: !stopped
                && phase == ResourcePhase::Opening
                && matches!(state.failure, Some(Failure::Retrying)),
            last_change: if phase == ResourcePhase::Closed {
                Some(Change::Stopped)
            } else {
                state.last_change
            },
        })
    }

    async fn shutdown(&self) {
        let claim = self.core.join(User::Shutdown);
        let _ = poll_fn(|cx| claim.poll(cx)).await;
    }
}

impl<T, E> Core<T, E> {
    fn status(&self, read: Option<&Health>) -> Status {
        let state = self.state.lock().unwrap();
        let stopped = state.stopping || self.host_closed();
        let phase = state.resource_phase(stopped);
        let leases = state.lease_count();
        let failed = state.failure.is_some();
        drop(state);
        let readiness = if stopped || failed {
            Readiness::Unavailable
        } else if phase == ResourcePhase::Open
            && let Some(read) = read
        {
            self.scoped(read)
        } else {
            Readiness::Unknown
        };
        Status {
            phase,
            leases,
            readiness,
        }
    }

    // Read current state rather than sending a value captured before
    // releasing the lock. Waking another caller may itself change the owner.
    #[cfg(feature = "watch")]
    fn changed(&self) {
        if let Some(scope) = self.scope.get()
            && !std::thread::panicking()
        {
            scope.observed(|| {
                let read = self.readiness.get().and_then(Weak::upgrade);
                self.status(read.as_deref())
            });
        }
    }
}

/// Access to a resource for the lifetime of this demand. Borrow the value
/// through `Deref`. Request another lease for another independent lifetime.
#[must_use]
pub struct Lease<T, E> {
    // Release the borrow before the claim can retire the owner's copy.
    value: Arc<T>,
    claim: Claim<T, E>,
}

impl<T, E> Deref for Lease<T, E> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T, E> Lease<T, E> {
    /// Release this demand. Only the last user waits for this resource's shutdown.
    pub async fn release(self) {
        let Self { value, claim } = self;
        drop(value);
        claim.retire(true);
        let _ = poll_fn(|cx| claim.poll(cx)).await;
    }
}

struct Core<T, E> {
    scope: OnceLock<Scope>,
    #[cfg(feature = "watch")]
    readiness: OnceLock<Weak<Health>>,
    open: Box<dyn Fn() -> Open<T, E> + Send + Sync>,
    close: Option<Close<T>>,
    state: Mutex<State<T, E>>,
}

// A missing task means a caller is polling it outside the lock. A caller
// can only cancel between polls, when the owner holds the task again.
enum Phase<T, E> {
    Idle,
    Opening(Option<Attempt<T, E>>),
    Ready(Arc<T>),
    Closing(Option<Task<()>>),
}

// Recovery occupies the same slot as a pending open, so cancellation and
// handoff follow the same path for either one.
enum Attempt<T, E> {
    Open(Open<T, E>, usize),
    Wait(Task<()>, usize),
}

enum User<E> {
    Waiting,
    Holding,
    Failed(Arc<E>),
    Draining,
    Drained,
    Shutdown,
}

// A fresh request after a terminal failure differs from an owner-driven retry.
enum Failure {
    Terminal,
    Retrying,
}

struct State<T, E> {
    phase: Phase<T, E>,
    retry: Option<Arc<Retry<E>>>,
    stopping: bool,
    failure: Option<Failure>,
    last_change: Option<Change>,
    next: usize,
    users: HashMap<usize, (User<E>, Option<Waker>)>,
}

impl<T, E> State<T, E> {
    fn resource_phase(&self, stopped: bool) -> ResourcePhase {
        match self.phase {
            Phase::Idle if stopped => ResourcePhase::Closed,
            Phase::Idle => ResourcePhase::Idle,
            Phase::Opening(_) => ResourcePhase::Opening,
            Phase::Ready(_) => ResourcePhase::Open,
            Phase::Closing(_) => ResourcePhase::Closing,
        }
    }

    fn lease_count(&self) -> usize {
        self.users
            .values()
            .filter(|(user, _)| matches!(user, User::Holding))
            .count()
    }

    // On shutdown, outstanding requests lose their claim on the resource.
    // Already issued leases must still release it before cleanup can run.
    fn take_unused(&mut self) -> Option<Phase<T, E>> {
        if matches!(self.phase, Phase::Opening(Some(_)) | Phase::Ready(_))
            && !self.users.values().any(|(user, _)| {
                matches!(user, User::Holding) || (!self.stopping && matches!(user, User::Waiting))
            })
        {
            Some(std::mem::replace(&mut self.phase, Phase::Closing(None)))
        } else {
            None
        }
    }

    // A wake consumes the registration. The next poll supplies a fresh one.
    fn take_wakers(&mut self) -> Vec<Waker> {
        self.users
            .values_mut()
            .filter_map(|(_, wake)| wake.take())
            .collect()
    }
}

fn notify(wakers: Vec<Waker>) {
    for waker in wakers {
        waker.wake();
    }
}

impl<T, E> Core<T, E> {
    fn host_closed(&self) -> bool {
        self.scope.get().is_some_and(Scope::is_closed)
    }

    fn scoped<R>(&self, f: impl FnOnce() -> R) -> R {
        match self.scope.get() {
            Some(scope) => scope.enter(f),
            None => f(),
        }
    }

    // The task can switch drivers after any poll. Enter the owner's scope
    // for construction, polling and destruction, never for the waiter's wake.
    fn drive<R>(&self, task: impl FnOnce() -> Task<R>, cx: &mut Context<'_>) -> Result<R, Task<R>> {
        self.scoped(move || {
            let mut task = task();
            match task.as_mut().poll(cx) {
                Poll::Ready(result) => Ok(result),
                Poll::Pending => Err(task),
            }
        })
    }

    fn close(&self, prior: Phase<T, E>) -> Phase<T, E> {
        self.scoped(move || {
            if let Phase::Ready(value) = prior {
                let value = Arc::into_inner(value).expect("last claim owns the value");
                if let Some(close) = &self.close {
                    return Phase::Closing(Some(close(value)));
                }
                drop(value);
            } else {
                // Cancel a partially opened resource before another start.
                drop(prior);
            }
            Phase::Idle
        })
    }

    fn join(self: &Arc<Self>, mut user: User<E>) -> Claim<T, E> {
        let mut state = self.state.lock().unwrap();
        while state.users.contains_key(&state.next) {
            state.next = state.next.wrapping_add(1);
        }
        let id = state.next;
        state.next = id.wrapping_add(1);
        if matches!(user, User::Draining) && !matches!(state.phase, Phase::Closing(_)) {
            user = User::Drained;
        }
        if matches!(user, User::Waiting) && !state.stopping && !self.host_closed() {
            state.last_change = Some(Change::Requested);
        }
        let wake = if matches!(user, User::Shutdown) && !state.stopping {
            state.stopping = true;
            state.take_wakers()
        } else {
            Vec::new()
        };
        state.users.insert(id, (user, None));
        let claim = Claim {
            core: self.clone(),
            id,
        };
        drop(state);
        notify(wake);
        claim
    }

    async fn drain(self: &Arc<Self>) {
        let claim = self.join(User::Draining);
        let _ = poll_fn(|cx| claim.poll(cx)).await;
    }

    fn publish(&self, next: Phase<T, E>, error: Option<Arc<E>>, change: Change) {
        // Report a successful open with its first issued lease. Otherwise
        // an immediate acquisition would expose a transient zero-lease row.
        #[cfg(feature = "watch")]
        let changed = !matches!(next, Phase::Ready(_));
        let wakers = {
            let mut state = self.state.lock().unwrap();
            let closed = matches!(state.phase, Phase::Closing(_)) && matches!(next, Phase::Idle);
            for (user, _) in state.users.values_mut() {
                match (&*user, &error) {
                    (User::Waiting, Some(err)) => *user = User::Failed(err.clone()),
                    (User::Draining, _) if closed => *user = User::Drained,
                    _ => {}
                }
            }
            state.failure = if error.is_some() {
                Some(Failure::Terminal)
            } else if matches!(next, Phase::Opening(Some(Attempt::Wait(..)))) {
                Some(Failure::Retrying)
            } else {
                None
            };
            state.last_change = Some(change);
            state.phase = next;
            state.take_wakers()
        };
        notify(wakers);
        #[cfg(feature = "watch")]
        if changed {
            self.changed();
        }
    }
}

impl<T, E> Drop for Core<T, E> {
    fn drop(&mut self) {
        // An abandoned async close can still own values with scoped Drop.
        let state = self.state.get_mut().unwrap();
        let task = std::mem::replace(&mut state.phase, Phase::Idle);
        self.scoped(move || drop(task));
    }
}

// A panic in a factory, poll or destructor must not leave a busy slot behind.
struct Driver<'a, T, E> {
    core: &'a Core<T, E>,
    busy: bool,
}

impl<'a, T, E> Driver<'a, T, E> {
    fn new(core: &'a Core<T, E>) -> Self {
        Self { core, busy: true }
    }

    fn publish(mut self, phase: Phase<T, E>, error: Option<Arc<E>>, change: Change) {
        self.busy = false;
        self.core.publish(phase, error, change);
    }

    fn close(self, prior: Phase<T, E>) {
        let canceled = matches!(prior, Phase::Opening(_));
        let phase = self.core.close(prior);
        let change = if canceled {
            Change::Canceled
        } else if matches!(phase, Phase::Closing(_)) {
            Change::Closing
        } else {
            Change::Released
        };
        self.publish(phase, None, change);
    }

    fn park(mut self, phase: Phase<T, E>, driver: usize) {
        let mut state = self.core.state.lock().unwrap();
        state.phase = phase;
        // An admission stopped during this poll can no longer drive the
        // opener or previous close. Hand either task to shutdown instead.
        let wake = if state.stopping && matches!(state.users[&driver].0, User::Waiting) {
            state.take_wakers()
        } else {
            Vec::new()
        };
        self.busy = false;
        drop(state);
        notify(wake);
    }
}

impl<T, E> Drop for Driver<'_, T, E> {
    fn drop(&mut self) {
        if self.busy {
            self.core.publish(Phase::Idle, None, Change::Failed);
        }
    }
}

struct Claim<T, E> {
    core: Arc<Core<T, E>>,
    id: usize,
}

impl<T, E> Claim<T, E> {
    fn poll(&self, cx: &mut Context<'_>) -> Poll<Result<Option<Arc<T>>, LeaseError<E>>> {
        loop {
            // Cloning and dropping a raw waker may run executor code.
            let wake = cx.waker().clone();
            let mut state = self.core.state.lock().unwrap();
            let State {
                phase,
                users,
                stopping,
                ..
            } = &mut *state;
            let (user, slot) = users.get_mut(&self.id).expect("registered claim");
            match user {
                User::Failed(err) => return Poll::Ready(Err(LeaseError::Open(err.clone()))),
                User::Waiting if *stopping || self.core.host_closed() => {
                    return Poll::Ready(Err(LeaseError::Closed));
                }
                User::Shutdown if matches!(phase, Phase::Idle) => return Poll::Ready(Ok(None)),
                User::Drained => return Poll::Ready(Ok(None)),
                _ => {}
            }
            let old = slot.replace(wake);
            if matches!(user, User::Shutdown) && !matches!(phase, Phase::Closing(_)) {
                let prior = state.take_unused();
                drop(state);
                let Some(prior) = prior else {
                    return Poll::Pending;
                };
                let driver = Driver::new(&self.core);
                drop(old);
                driver.close(prior);
                continue;
            }
            match phase {
                Phase::Ready(value) => {
                    let value = value.clone();
                    *user = User::Holding;
                    let wake = slot.take();
                    if state.last_change != Some(Change::Opened) || state.lease_count() > 1 {
                        state.last_change = Some(Change::Leased);
                    }
                    drop(state);
                    drop((old, wake));
                    #[cfg(feature = "watch")]
                    self.core.changed();
                    return Poll::Ready(Ok(Some(value)));
                }
                Phase::Opening(None) | Phase::Closing(None) => {
                    drop(state);
                    drop(old);
                    return Poll::Pending;
                }
                Phase::Idle | Phase::Opening(Some(_)) => {
                    let driver = Driver::new(&self.core);
                    let prior = std::mem::replace(phase, Phase::Opening(None));
                    #[cfg(feature = "watch")]
                    let starting = matches!(prior, Phase::Idle);
                    drop(state);
                    drop(old);
                    let (task, number) = match prior {
                        Phase::Opening(Some(Attempt::Open(task, n))) => (Some(task), n),
                        Phase::Opening(Some(Attempt::Wait(wait, n))) => {
                            if let Err(wait) = self.core.drive(|| wait, cx) {
                                driver.park(Phase::Opening(Some(Attempt::Wait(wait, n))), self.id);
                                return Poll::Pending;
                            }
                            // The signal itself may have admitted shutdown.
                            if self.core.host_closed() || self.core.state.lock().unwrap().stopping {
                                driver.publish(Phase::Idle, None, Change::Canceled);
                                continue;
                            }
                            (None, n)
                        }
                        _ => (None, 1),
                    };
                    let open = || task.unwrap_or_else(|| (self.core.open)());
                    match self.core.drive(open, cx) {
                        Ok(Ok(value)) => {
                            driver.publish(Phase::Ready(Arc::new(value)), None, Change::Opened)
                        }
                        Ok(Err(error)) => {
                            let retry = self.core.state.lock().unwrap().retry.clone();
                            let wait = retry.and_then(|f| self.core.scoped(|| f(&error, number)));
                            if let Some(wait) = wait {
                                let next = Attempt::Wait(wait, number.saturating_add(1));
                                driver.publish(Phase::Opening(Some(next)), None, Change::Retrying);
                                // Even an immediately ready signal yields between attempts.
                                return Poll::Pending;
                            }
                            driver.publish(Phase::Idle, Some(Arc::new(error)), Change::Failed);
                        }
                        Err(open) => {
                            let next = Attempt::Open(open, number);
                            driver.park(Phase::Opening(Some(next)), self.id);
                            #[cfg(feature = "watch")]
                            if starting {
                                self.core.changed();
                            }
                            return Poll::Pending;
                        }
                    }
                }
                Phase::Closing(task) => {
                    // A panicking task must drop before the driver admits a replacement.
                    let driver = Driver::new(&self.core);
                    let close = task.take().expect("shutdown available");
                    drop(state);
                    drop(old);
                    if let Err(close) = self.core.drive(|| close, cx) {
                        driver.park(Phase::Closing(Some(close)), self.id);
                        return Poll::Pending;
                    }
                    driver.publish(Phase::Idle, None, Change::Closed);
                }
            }
        }
    }
}

impl<T, E> Drop for Claim<T, E> {
    fn drop(&mut self) {
        self.retire(false);
    }
}

impl<T, E> Claim<T, E> {
    fn retire(&self, await_close: bool) {
        let mut state = self.core.state.lock().unwrap();
        // Convert the last lease into a waiter for exactly its own close in
        // the same critical section. A later lifetime cannot inherit it.
        let removed = if await_close {
            state.users.insert(self.id, (User::Drained, None))
        } else {
            state.users.remove(&self.id)
        }
        .expect("registered claim");
        match removed.0 {
            User::Holding => state.last_change = Some(Change::Released),
            User::Waiting if !state.stopping && !self.core.host_closed() => {
                state.last_change = Some(Change::Canceled);
            }
            _ => {}
        }
        if let Some(prior) = state.take_unused() {
            if await_close {
                state.users.get_mut(&self.id).unwrap().0 = User::Draining;
            }
            let driver = Driver::new(&self.core);
            drop(state);
            drop(removed);
            driver.close(prior);
        } else {
            // The parked task may have registered this caller's waker. Let a
            // surviving waiter take over polling with its own waker.
            let wake = if matches!(
                state.phase,
                Phase::Opening(Some(_)) | Phase::Closing(Some(_))
            ) && matches!(removed.0, User::Waiting | User::Draining | User::Shutdown)
            {
                state.take_wakers()
            } else {
                Vec::new()
            };
            drop(state);
            #[cfg(feature = "watch")]
            let released = matches!(removed.0, User::Holding);
            drop(removed);
            notify(wake);
            #[cfg(feature = "watch")]
            if released {
                self.core.changed();
            }
        }
    }
}
