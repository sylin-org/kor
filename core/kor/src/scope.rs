//! An owned operation carries its facts. Only the running poll borrows the thread.
use std::any::{Any, TypeId, type_name};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::future::poll_fn;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use crate::{App, AppBuilder, Module};

mod input;
pub use input::ScopeInput;

pub(crate) type Fact = Arc<dyn Any + Send + Sync>;

/// An operation could not enter or remain in its requested scope.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ScopeError {
    Outside,
    #[cfg(feature = "watch")]
    Observation(crate::WatchError),
    Missing {
        input: &'static str,
    },
    Deadline,
    Closed,
}

impl fmt::Display for ScopeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            #[cfg(feature = "watch")]
            Self::Observation(error) => error.fmt(f),
            Self::Outside => {
                f.write_str("No active scope. Run the operation inside app.scope(...).")
            }
            Self::Missing { input } => write!(
                f,
                "Missing {input}. Supply it with scope(...).with(...) or context(...)."
            ),
            Self::Deadline => f.write_str("The operation reached its deadline."),
            Self::Closed => f.write_str("The operation has ended or the host is shutting down."),
        }
    }
}

impl std::error::Error for ScopeError {}

#[derive(Default)]
pub(crate) struct Host {
    activity: Arc<Mutex<Activity>>,
    work: Arc<Mutex<Work>>,
    #[cfg(feature = "watch")]
    pub(crate) capabilities: Arc<crate::watch::Capabilities>,
}

#[cfg(feature = "watch")]
pub(crate) type ReactionFailure = (
    crate::WatchError,
    Option<&'static std::panic::Location<'static>>,
);

// Only the actual owner holds this strongly. Capturing facts in a callback
// must never keep that callback or its siblings alive.
#[derive(Default)]
pub(crate) struct Work {
    #[cfg(feature = "watch")]
    task: Option<usize>,
    #[cfg(feature = "watch")]
    pub(crate) failures: Vec<ReactionFailure>,
    held: Vec<(Scope, Box<dyn Send>)>,
}

impl Drop for Work {
    fn drop(&mut self) {
        while let Some((scope, guard)) = self.held.pop() {
            scope.enter(|| drop(guard));
        }
    }
}

#[derive(Default)]
struct Activity {
    #[cfg(feature = "watch")]
    listeners: crate::Access,
    closed: bool,
    next: usize,
    tasks: HashMap<usize, Option<Waker>>,
    drain: Option<Waker>,
}

impl Activity {
    fn next_id(&mut self) -> usize {
        while self.tasks.contains_key(&self.next) {
            self.next = self.next.wrapping_add(1);
        }
        let id = self.next;
        self.next = id.wrapping_add(1);
        id
    }
}

struct Retire<'a>(&'a Scope, Option<usize>);
impl Drop for Retire<'_> {
    fn drop(&mut self) {
        let Some(id) = self.1 else { return };
        let mut active = self.0.host.lock().unwrap();
        let old = active.tasks.remove(&id);
        let drain = if active.tasks.is_empty() {
            active.drain.take()
        } else {
            None
        };
        drop(active);
        drop(old);
        if let Some(wake) = drain {
            wake.wake();
        }
    }
}
#[cfg(feature = "watch")]
impl Scope {
    pub(crate) fn access(&self) -> crate::Access {
        self.host.lock().unwrap().listeners.clone()
    }

    pub(crate) fn wake_owner(&self) {
        if let Ok(Some(id)) = self.with_work(|w| w.task) {
            let wake = self
                .host
                .lock()
                .unwrap()
                .tasks
                .get_mut(&id)
                .and_then(Option::take);
            if let Some(wake) = wake {
                wake.wake();
            }
        }
    }

    // Use the same admission and drain barrier as an async operation.
    pub(crate) fn callback<R>(&self, run: impl FnOnce() -> R) -> Option<R> {
        let mut active = self.host.lock().unwrap();
        if active.closed {
            return None;
        }
        let id = active.next_id();
        active.tasks.insert(id, None);
        drop(active);
        let _retire = Retire(self, Some(id));
        Some(self.enter(run))
    }

    /// Publish a change to this installation's status. The read stays idle
    /// unless this host has active listeners. Use the scope from Lifecycle::installed.
    pub fn observed(&self, read: impl FnOnce() -> crate::Status) {
        if let Some(source) = self.capabilities.upgrade() {
            source.observed(self.path(), &self.frame.observation, || self.callback(read));
        }
    }
}

impl Host {
    pub fn closed(&self) -> bool {
        self.activity.lock().unwrap().closed
    }

    // A timed-out shutdown must release its executor even if a callback
    // never returns. Only the mutable owner of App can wait for shutdown.
    pub(crate) fn stop_waiting(&self) -> usize {
        let mut active = self.activity.lock().unwrap();
        let wait = active.drain.take();
        let count = active.tasks.len();
        drop(active);
        drop(wait);
        count
    }

    // Never run executor callbacks under the admission lock.
    fn close(&self) {
        let tasks = {
            let mut active = self.activity.lock().unwrap();
            if active.closed {
                return;
            }
            active.closed = true;
            active
                .tasks
                .values_mut()
                .filter_map(Option::take)
                .collect::<Vec<_>>()
        };
        #[cfg(feature = "watch")]
        {
            let grant = self.activity.lock().unwrap().listeners.clone();
            grant.close(crate::WatchError::Closed);
        }
        for task in tasks {
            task.wake();
        }
    }

    pub async fn stop(&self) {
        self.close();
        poll_fn(|cx| {
            let wake = cx.waker().clone();
            let mut active = self.activity.lock().unwrap();
            if active.tasks.is_empty() {
                return Poll::Ready(());
            }
            let old = active.drain.replace(wake);
            drop(active);
            drop(old);
            Poll::Pending
        })
        .await;
        // The grant stops new delivery immediately. Admitted callbacks may
        // still depend on installation guards until the drain completes.
        let work = std::mem::take(&mut *self.work.lock().unwrap());
        drop(work);
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.close();
    }
}

/// Owned facts for one host, installation or operation. Cloning this handle
/// does not enter the scope, keep the host alive or start work.
#[derive(Clone)]
pub struct Scope {
    // A callback can carry the facts of an operation, never its lifetime.
    pub(crate) work: std::sync::Weak<Mutex<Work>>,
    #[cfg(feature = "watch")]
    pub(crate) capabilities: std::sync::Weak<crate::watch::Capabilities>,
    host: Arc<Mutex<Activity>>,
    frame: Arc<Frame>,
}

// Narrowing shares the enclosing facts and their first-use results.
struct Frame {
    #[cfg(feature = "watch")]
    observation: Arc<std::sync::atomic::AtomicUsize>,
    path: Vec<usize>,
    parent: Parent,
    local: Option<Fact>,
    values: std::sync::OnceLock<Box<input::Values>>,
}

enum Parent {
    Host(Option<Arc<Vec<Fact>>>),
    Scope(Arc<Frame>),
}

impl Frame {
    fn find(&self, ty: TypeId) -> Option<(&Self, &Fact)> {
        let mut frame = self;
        loop {
            if let Some(value) = &frame.local
                && value.as_ref().type_id() == ty
            {
                return Some((frame, value));
            }
            match &frame.parent {
                Parent::Host(facts) => {
                    return facts
                        .as_ref()?
                        .iter()
                        .rev()
                        .find(|v| v.as_ref().type_id() == ty)
                        .map(|v| (frame, v));
                }
                Parent::Scope(parent) => frame = parent,
            }
        }
    }
}

thread_local! {
    static CURRENT: RefCell<Option<Scope>> = const { RefCell::new(None) };
}

impl Scope {
    /// Narrow this scope without mutating the host or any sibling.
    pub fn with(mut self, fact: impl Any + Send + Sync) -> Self {
        self.push(fact);
        self
    }

    fn push(&mut self, fact: impl Any + Send + Sync) {
        // While constructing an operation its root is normally unique.
        // No snapshots exist yet, so avoid allocating a child frame.
        if let Some(frame) = Arc::get_mut(&mut self.frame)
            && frame.values.get().is_none()
            && frame.local.is_none()
        {
            frame.local = Some(Arc::new(fact));
            return;
        }
        let parent = self.frame.clone();
        self.frame = Arc::new(Frame {
            #[cfg(feature = "watch")]
            observation: parent.observation.clone(),
            path: parent.path.clone(),
            parent: Parent::Scope(parent),
            local: Some(Arc::new(fact)),
            values: Default::default(),
        });
    }

    /// Capture the running scope, for example before handing work to an executor.
    pub fn current() -> Result<Self, ScopeError> {
        CURRENT.with(|slot| slot.borrow().clone().ok_or(ScopeError::Outside))
    }

    /// Get the innermost value for this type in the running scope.
    pub fn get<T: Any + Send + Sync>() -> Result<Arc<T>, ScopeError> {
        CURRENT.with(|slot| {
            let active = slot.borrow();
            let scope = active.as_ref().ok_or(ScopeError::Outside)?;
            scope
                .frame
                .find(TypeId::of::<T>())
                .map(|(_, value)| value.clone().downcast::<T>().unwrap())
                .ok_or(ScopeError::Missing {
                    input: type_name::<T>(),
                })
        })
    }

    pub(crate) fn root_facts(&self) -> &[Fact] {
        let mut frame = self.frame.as_ref();
        loop {
            match &frame.parent {
                Parent::Host(facts) => return facts.as_deref().map_or(&[], Vec::as_slice),
                Parent::Scope(parent) => frame = parent,
            }
        }
    }

    /// Installation coordinates in the owning application. The root path is empty.
    pub fn path(&self) -> &[usize] {
        &self.frame.path
    }

    /// True once the operation has ended or the host begins shutdown.
    pub fn is_closed(&self) -> bool {
        self.work.strong_count() == 0 || self.host.lock().unwrap().closed
    }

    /// Hand the current facts to work that may move between executor threads.
    pub fn carry<F: IntoFuture>(&self, future: F) -> Scoped<F::IntoFuture> {
        let (scope, work) = self.clone().owned();
        Scoped {
            scope,
            work: Some(work),
            future: Some(Box::pin(future.into_future())),
            required: Vec::new(),
            deadline: None,
            id: None,
        }
    }

    fn owned(mut self) -> (Self, Arc<Mutex<Work>>) {
        let owner = Arc::default();
        self.work = Arc::downgrade(&owner);
        (self, owner)
    }

    /// Give a guard to the current operation or installation. The owner
    /// releases guards in reverse order. A saved scope cannot extend its life.
    pub fn keep(guard: impl Send + 'static) -> Result<(), ScopeError> {
        Self::current()?.hold(guard)
    }

    pub(crate) fn hold(&self, guard: impl Send + 'static) -> Result<(), ScopeError> {
        self.with_work(|work| work.held.push((self.clone(), Box::new(guard))))
    }

    // Only move values under this lock. Run callbacks and destructors outside.
    pub(crate) fn with_work<R>(
        &self,
        update: impl FnOnce(&mut Work) -> R,
    ) -> Result<R, ScopeError> {
        let owner = self.work.upgrade().ok_or(ScopeError::Closed)?;
        let mut work = owner.lock().unwrap();
        if self.is_closed() {
            return Err(ScopeError::Closed);
        }
        Ok(update(&mut work))
    }

    pub(crate) fn invoke<R>(
        &self,
        run: impl FnOnce() -> R,
        finish: impl FnOnce(R, &Scope) -> R,
    ) -> R {
        let (scope, _work) = self.clone().owned();
        finish(scope.enter(run), &scope)
    }

    /// Run a synchronous callback with these facts, including during cleanup.
    /// This restores context only. Use [carry](Self::carry) to admit async work.
    pub fn enter<R>(&self, f: impl FnOnce() -> R) -> R {
        Self::within(Some(self.clone()), f)
    }

    pub(crate) fn within<R>(scope: Option<Scope>, f: impl FnOnce() -> R) -> R {
        struct Restore(Option<Scope>);
        impl Drop for Restore {
            fn drop(&mut self) {
                let prior = CURRENT.with(|slot| slot.replace(self.0.take()));
                drop(prior);
            }
        }
        let _restore = Restore(CURRENT.with(|slot| slot.replace(scope)));
        #[cfg(feature = "watch")]
        let f = || crate::watch::within(f);
        f()
    }
}

impl Module {
    pub(crate) fn add_fact(&mut self, fact: Fact) {
        Arc::make_mut(self.facts.get_or_insert_with(Default::default)).push(fact);
    }

    pub(crate) fn facts(&self) -> &[Fact] {
        self.facts.as_deref().map_or(&[], Vec::as_slice)
    }

    /// Supply a typed fact for resources owned by this module and its children.
    pub fn context(mut self, fact: impl Any + Send + Sync) -> Self {
        self.add_fact(Arc::new(fact));
        self
    }
}

impl AppBuilder {
    pub(crate) fn call<R>(
        &self,
        run: impl FnOnce() -> Result<R, crate::RunError>,
    ) -> Result<R, crate::RunError> {
        self.operation().invoke(run, |value, _scope| {
            #[cfg(feature = "watch")]
            if let Some((source, origin)) = _scope.first_failure() {
                return Err(self.observation_error(_scope.path(), origin, source));
            }
            value
        })
    }

    /// Supply a host fact, such as an application clock. No scope is entered.
    pub fn context(mut self, fact: impl Any + Send + Sync) -> Self {
        self.root = self.root.context(fact);
        self
    }

    pub(crate) fn installation_scope(&self, path: &[usize]) -> Scope {
        let parents = &path[..path.len().saturating_sub(1)];
        self.scope_at(path, parents)
    }

    pub(crate) fn scope_at(&self, path: &[usize], parents: &[usize]) -> Scope {
        // The host is immutable after assembly. An operation can borrow the whole
        // set with one Arc. Only a module adding its own facts needs a new list.
        let mut facts = self.root.facts.clone();
        for module in self.root.ancestors(parents).skip(1) {
            if !module.facts().is_empty() {
                Arc::make_mut(facts.get_or_insert_with(Default::default))
                    .extend_from_slice(module.facts());
            }
        }
        Scope {
            work: Arc::downgrade(&self.host.work),
            host: self.host.activity.clone(),
            #[cfg(feature = "watch")]
            capabilities: Arc::downgrade(&self.host.capabilities),
            frame: Arc::new(Frame {
                #[cfg(feature = "watch")]
                observation: Arc::default(),
                path: path.into(),
                values: Default::default(),
                parent: Parent::Host(facts),
                local: None,
            }),
        }
    }

    pub(crate) fn operation(&self) -> Scope {
        if let Ok(scope) = Scope::current()
            && Arc::ptr_eq(&self.host.activity, &scope.host)
        {
            return scope;
        }
        self.installation_scope(&[])
    }

    /// Run a future in this host, inheriting only facts from the same host.
    pub fn scope<F: IntoFuture>(&self, future: F) -> Scoped<F::IntoFuture> {
        self.operation().carry(future)
    }
}

impl App {
    /// Run a future in this host. Dropping it cancels this operation alone.
    pub fn scope<F: IntoFuture>(&self, future: F) -> Scoped<F::IntoFuture> {
        self.app().scope(future)
    }
}

/// A future whose body and cancellation run inside the same scope on every thread.
#[must_use = "an operation starts when polled"]
pub struct Scoped<F> {
    scope: Scope,
    work: Option<Arc<Mutex<Work>>>,
    future: Option<Pin<Box<F>>>,
    required: Vec<(TypeId, &'static str)>,
    deadline: Option<Pin<Box<dyn Future<Output = ()> + Send>>>,
    id: Option<usize>,
}

impl<F> Scoped<F> {
    /// Narrow this operation without mutating the host or any sibling.
    pub fn with(mut self, fact: impl Any + Send + Sync) -> Self {
        self.scope.push(fact);
        self
    }

    /// Refuse to poll the body unless this fact is present.
    pub fn requiring<T: Any + Send + Sync>(mut self) -> Self {
        self.required.push((TypeId::of::<T>(), type_name::<T>()));
        self
    }

    /// Cancel when this signal resolves. The embedding runtime supplies the timer.
    pub fn until(mut self, signal: impl Future + Send + 'static) -> Self {
        self.deadline = Some(Box::pin(async move {
            signal.await;
        }));
        self
    }

    fn admit(&mut self, cx: &Context<'_>) -> Result<(), ScopeError> {
        let wake = cx.waker().clone();
        let mut active = self.scope.host.lock().unwrap();
        if active.closed {
            return Err(ScopeError::Closed);
        }
        let id = *self.id.get_or_insert_with(|| active.next_id());
        let old = active.tasks.insert(id, Some(wake));
        drop(active);
        drop(old);
        #[cfg(feature = "watch")]
        self.scope.with_work(|w| w.task = Some(id))?;
        Ok(())
    }

    fn finish(&mut self) {
        let _retire = Retire(&self.scope, self.id.take());
        let work = (self.future.take(), self.deadline.take());
        self.scope.enter(|| {
            drop(self.work.take());
            drop(work);
        });
    }
}

impl<F: Future> Future for Scoped<F> {
    type Output = Result<F::Output, ScopeError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        let result = this.admit(cx).map_or_else(
            |e| Poll::Ready(Err(e)),
            |()| {
                let result = this.scope.enter(|| {
                    for &(ty, input) in &this.required {
                        if this.scope.frame.find(ty).is_none() {
                            return Poll::Ready(Err(ScopeError::Missing { input }));
                        }
                    }
                    if let Some(timer) = &mut this.deadline
                        && timer.as_mut().poll(cx).is_ready()
                    {
                        return Poll::Ready(Err(ScopeError::Deadline));
                    }
                    #[cfg(feature = "watch")]
                    if let Err(error) = this.scope.check_reactions() {
                        return Poll::Ready(Err(ScopeError::Observation(error)));
                    }
                    this.future
                        .as_mut()
                        .expect("operation already completed")
                        .as_mut()
                        .poll(cx)
                        .map(Ok)
                });
                #[cfg(feature = "watch")]
                if !matches!(result, Poll::Ready(Err(_)))
                    && let Err(error) = this.scope.check_reactions()
                {
                    return Poll::Ready(Err(ScopeError::Observation(error)));
                }
                result
            },
        );
        if result.is_ready() {
            this.finish();
        }
        result
    }
}

impl<F> Drop for Scoped<F> {
    fn drop(&mut self) {
        self.finish();
    }
}
