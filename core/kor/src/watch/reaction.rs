//! A live scope adopts work immediately. The optional declaration block
//! collects the same listeners when there is no running host yet.
use super::{Change, Listener, Subscription, WatchError};
use crate::{App, AppBuilder, Module, Scope};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, Weak};

type Handler<V> = Box<dyn Fn(&V) + Send + Sync>;
type Dispatch<V> = Arc<dyn Fn(Change, &V) + Send + Sync>;

// Only the unfinished expression belongs to the thread running it. Each
// reentrant call, installation callback and poll gets its own boundary.
struct Declarations {
    group: Option<Vec<Listener>>,
    pending: Vec<Arc<Gate>>,
}

thread_local! {
    static DECLARING: RefCell<Declarations> = const {
        RefCell::new(Declarations { group: None, pending: Vec::new() })
    };
}

fn boundary<R>(
    group: Option<Vec<Listener>>,
    body: impl FnOnce() -> R,
) -> (R, Option<Vec<Listener>>) {
    struct Restore(Option<Declarations>);
    impl Drop for Restore {
        fn drop(&mut self) {
            if let Some(outer) = self.0.take() {
                drop(DECLARING.replace(outer));
            }
        }
    }
    let mut outer = Restore(Some(DECLARING.replace(Declarations {
        group,
        pending: Vec::new(),
    })));
    let value = body();
    let declarations = DECLARING.replace(outer.0.take().unwrap());
    // Only settle on a normal return, after releasing the thread-local borrow.
    for gate in declarations.pending {
        gate.seal();
    }
    (value, declarations.group)
}

pub(crate) fn within<R>(body: impl FnOnce() -> R) -> R {
    boundary(None, body).0
}

fn collect(body: impl FnOnce()) -> Vec<Listener> {
    boundary(Some(Vec::new()), body).1.unwrap()
}

// The temporary holds only a completion signal. Dropping it never opens a
// source or calls application code. Racing frames stay in the sink's FIFO.
pub(super) struct Gate {
    token: Weak<()>,
    sealed: AtomicBool,
    resume: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

impl Gate {
    pub(super) fn pending(&self) -> bool {
        !self.sealed.load(Ordering::Acquire) && self.token.strong_count() != 0
    }

    pub(super) fn on_resume(&self, resume: impl Fn() + Send + Sync + 'static) {
        let _ = self.resume.set(Box::new(resume));
    }

    fn seal(&self) {
        if !self.sealed.swap(true, Ordering::AcqRel)
            && let Some(resume) = self.resume.get()
        {
            resume();
        }
    }
}

/// The optional departure branch. The enclosing scope already owns the work.
pub struct Reaction<V> {
    exit: Arc<OnceLock<Handler<V>>>,
    gate: Arc<Gate>,
    _token: Arc<()>,
}

impl<V> Reaction<V> {
    /// Receive the last matching value on departure. Finish the chain in
    /// the same expression, before the operation returns or yields.
    #[track_caller]
    pub fn otherwise(self, handler: impl Fn(&V) + Send + Sync + 'static) {
        assert!(
            self.gate.pending(),
            "Declare .otherwise(...) in the same expression as .when(...)."
        );
        let _ = self.exit.set(Box::new(handler));
        self.gate.seal();
    }
}

#[track_caller]
pub(super) fn pair<V: 'static>(
    entered: impl Fn(&V) + Send + Sync + 'static,
    bind: impl FnOnce(Dispatch<V>, Option<Arc<Gate>>) -> Listener,
) -> Reaction<V> {
    let token = Arc::new(());
    let gate = Arc::new(Gate {
        token: Arc::downgrade(&token),
        sealed: AtomicBool::new(false),
        resume: OnceLock::new(),
    });
    let exit = Arc::new(OnceLock::<Handler<V>>::new());
    let exited = exit.clone();
    let dispatch = Arc::new(move |change, row: &V| match change {
        Change::Entered => entered(row),
        Change::Exited => {
            if let Some(handler) = exited.get() {
                handler(row);
            }
        }
        Change::Modified => {}
    });
    let live = DECLARING.with_borrow(|frame| frame.group.is_none());
    register(
        bind(dispatch, live.then(|| gate.clone())),
        Some(gate.clone()),
    );
    Reaction {
        exit,
        gate,
        _token: token,
    }
}

#[track_caller]
pub(super) fn declare(listener: Listener) {
    register(listener, None);
}

#[track_caller]
fn register(mut listener: Listener, gate: Option<Arc<Gate>>) {
    let origin = std::panic::Location::caller();
    if DECLARING.with_borrow(|frame| frame.group.is_some()) {
        listener.origin = Some(origin);
        DECLARING.with_borrow_mut(|frame| {
            frame.pending.extend(gate);
            frame.group.as_mut().unwrap().push(listener);
        });
        return;
    }
    let scope = Scope::current().expect("Declare .when(...) in app.run, app.scope or an installation. Outside a scope, keep a handle with .on(...) or .subscribe(...).");
    if scope.is_closed() {
        return;
    }
    if let Some(gate) = gate {
        DECLARING.with_borrow_mut(|frame| frame.pending.push(gate));
    }
    match listener.register(&scope) {
        Ok(active) => {
            active.supervise();
            // Keep a temporary producer alive through the call, and detach
            // before releasing it. This is the same handoff as any other guard.
            let _ = Scope::keep((active, listener));
        }
        Err(error) => scope.record_failure((error, Some(origin))),
    }
}

impl Scope {
    pub(crate) fn retain_reactions(&self, active: Vec<Subscription>) -> Result<(), WatchError> {
        for subscription in &active {
            subscription.supervise();
        }
        self.hold(active).map_err(|_| WatchError::Closed)
    }

    pub(crate) fn report_reaction(&self, error: WatchError) {
        self.record_failure((error, None));
    }

    pub(crate) fn record_failure(&self, failure: crate::scope::ReactionFailure) {
        if self.with_work(|work| work.failures.push(failure)).is_ok() {
            self.wake_owner();
        }
    }

    pub(crate) fn first_failure(&self) -> Option<crate::scope::ReactionFailure> {
        self.with_work(|w| w.failures.first().cloned())
            .unwrap_or(Some((WatchError::Closed, None)))
    }

    pub(crate) fn check_reactions(&self) -> Result<(), WatchError> {
        self.first_failure().map_or(Ok(()), |(error, _)| Err(error))
    }

    fn reaction_errors(&self) -> Vec<WatchError> {
        self.with_work(|w| w.failures.iter().map(|(error, _)| error.clone()).collect())
            .unwrap_or_default()
    }
}

impl Module {
    /// Declare reactions before an installation exists. No source opens before startup.
    pub fn react(mut self, declare: impl FnOnce()) -> Self {
        self.reactions.extend(collect(declare));
        self
    }
}

impl AppBuilder {
    /// Declare reactions to start in this host's root scope.
    pub fn react(self, declare: impl FnOnce()) -> Self {
        Self {
            root: self.root.react(declare),
            ..self
        }
    }
}

impl App {
    /// Explicitly register a group, for example from an unscoped caller.
    /// Inside a running scope, use the watch's when method directly.
    pub fn react(&self, declare: impl FnOnce()) -> Result<(), WatchError> {
        let scope = self.app().operation();
        scope.with_work(|_| ()).map_err(|_| WatchError::Closed)?;
        let group = scope.enter(|| collect(declare));
        let active = scope.enter(|| {
            group
                .iter()
                .map(|l| l.register(&scope))
                .collect::<Result<Vec<_>, _>>()
        })?;
        scope.retain_reactions(active)
    }

    /// Interruptions in the host and, when called from an operation, its own scope.
    pub fn listener_errors(&self) -> Vec<WatchError> {
        let root = self.app().installation_scope(&[]);
        let current = self.app().operation();
        let mut errors = root.reaction_errors();
        if !current.work.ptr_eq(&root.work) {
            errors.extend(current.reaction_errors());
        }
        errors
    }
}
