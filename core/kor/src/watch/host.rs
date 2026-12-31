use super::hub::Snapshot;
use super::{
    Access, Change, Observation, Reaction, Source, Subscription, Watch, WatchError, reaction,
};
use crate::{App, Capability, RequirementInfo, RunError, Status, Subject};
use linqr::{Queryable, Rule, query::IntoFilter};
use std::panic::Location;
use std::sync::{Arc, atomic::AtomicUsize};
use std::time::Duration;

type Reader = super::hub::Reader<Capability>;
pub(crate) struct Capabilities {
    source: Source<Capability, usize>,
    reader: Arc<std::sync::Mutex<Option<Reader>>>,
}

impl Default for Capabilities {
    fn default() -> Self {
        let reader: Arc<std::sync::Mutex<Option<Reader>>> = Arc::default();
        let current = reader.clone();
        let source = Source::driven(
            |c: &Capability| {
                c.id.expect("only installed offers have an observation path")
            },
            Arc::new(move || {
                let read = current.lock().unwrap().clone().ok_or(WatchError::Closed)?;
                read()
            }),
        );
        Self { source, reader }
    }
}

impl Capabilities {
    pub(crate) fn observed_readiness(
        &self,
    ) -> Vec<(Option<crate::Phase>, usize, crate::Readiness)> {
        self.source
            .hub
            .last()
            .map(|frame| {
                frame
                    .rows
                    .iter()
                    .map(|row| (row.phase, row.leases, row.readiness))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(crate) fn prepare(
        &self,
        read: impl Fn() -> Result<Vec<Capability>, WatchError> + Send + Sync + 'static,
    ) {
        let old = self.reader.lock().unwrap().replace(Arc::new(read));
        drop(old);
    }

    pub(crate) fn observed(
        &self,
        path: &[usize],
        ticket: &AtomicUsize,
        read: impl FnOnce() -> Option<Status>,
    ) {
        self.source.hub.observed(path, ticket, read)
    }
}

type Register = dyn Fn(&crate::Scope) -> Result<Subscription, WatchError> + Send + Sync;

/// A startup obligation retained by the enclosing installation. If a later
/// registration fails, the host drops every registration from that attempt.
#[must_use = "install this listener with .with(...)"]
pub struct Listener {
    register: Box<Register>,
    pub(super) origin: Option<&'static Location<'static>>,
}

impl Listener {
    pub(super) fn register(&self, scope: &crate::Scope) -> Result<Subscription, WatchError> {
        (self.register)(scope)
    }

    fn scoped(register: Box<Register>) -> Self {
        Self {
            register,
            origin: None,
        }
    }

    /// Let the host retain either an event subscription or a keyed observation.
    pub fn new<S: Into<Subscription>>(
        register: impl Fn() -> Result<S, WatchError> + Send + Sync + 'static,
    ) -> Self {
        Self::scoped(Box::new(move |_| register().map(Into::into)))
    }
}

/// Reusable capability question for installation in a module.
pub struct WatchRule(Rule<Capability>, Duration);

impl Capability {
    pub fn watch<R: IntoFilter<Self>>(
        predicate: impl Fn(&<Self as Queryable>::Proxy) -> R,
    ) -> WatchRule {
        WatchRule(Self::rule(predicate), Duration::ZERO)
    }
}

impl WatchRule {
    pub fn rule(&self) -> &Rule<Capability> {
        &self.0
    }
    pub fn watch<R: IntoFilter<Capability>>(
        &self,
        predicate: impl Fn(&<Capability as Queryable>::Proxy) -> R,
    ) -> Self {
        Self(self.0.and(predicate), self.1)
    }

    /// Require the condition to persist on the active scope's watch clock.
    pub fn for_at_least(&self, duration: Duration) -> Self {
        Self(self.0.clone(), duration)
    }

    /// Bind to the active installation or operation.
    ///
    /// # Panics
    /// A bare reaction needs a running scope or a declaration block.
    #[track_caller]
    pub fn when(
        &self,
        handler: impl Fn(&Capability) + Send + Sync + 'static,
    ) -> Reaction<Capability> {
        let rule = self.0.clone();
        let duration = self.1;
        reaction::pair(handler, move |callback, gate| {
            Listener::scoped(Box::new(move |scope| {
                let owner = scope.capabilities.upgrade().ok_or(WatchError::Closed)?;
                let callback = callback.clone();
                owner
                    .source
                    .matching(rule.clone())
                    .for_at_least(duration)
                    .listen(move |change, row| callback(change, row), gate.clone())
                    .map(Into::into)
            }))
        })
    }
}

/// A question bound to one application, idle until a reaction or observation starts.
pub struct CapabilityWatch<'a, V = Capability, T: Queryable = Capability, K = usize> {
    app: &'a App,
    query: Watch<T, K, V>,
}

impl<'a, V, T, K> CapabilityWatch<'a, V, T, K>
where
    V: PartialEq + Clone + Send + Sync + 'static,
    T: Queryable + Send + Sync,
    K: Ord + Clone + Send + Sync + 'static,
{
    pub fn rule(&self) -> &Rule<T> {
        self.query.rule()
    }
    /// Wait for continuous membership on the current scope's watch clock.
    pub fn for_at_least(&self, duration: Duration) -> Self {
        Self {
            app: self.app,
            query: self.query.for_at_least(duration),
        }
    }
    pub fn watch<R: IntoFilter<T>>(&self, predicate: impl Fn(&T::Proxy) -> R) -> Self {
        Self {
            app: self.app,
            query: self.query.watch(predicate),
        }
    }
    pub fn allowed_by(&self, access: &Access) -> Self {
        Self {
            app: self.app,
            query: self.query.allowed_by(access),
        }
    }
    pub fn select<U>(
        &self,
        project: impl Fn(&V) -> U + Send + Sync + 'static,
    ) -> CapabilityWatch<'a, U, T, K> {
        CapabilityWatch {
            app: self.app,
            query: self.query.select(project),
        }
    }
    /// Declare a reaction to this app's answer in the active scope.
    ///
    /// # Panics
    /// A bare reaction needs a running scope or a declaration block. Use [`Self::on`]
    /// to keep a subscription directly.
    #[track_caller]
    pub fn when(&self, handler: impl Fn(&V) + Send + Sync + 'static) -> Reaction<V> {
        let query = self.query.clone();
        let owner = Arc::downgrade(&self.app.app().host.capabilities);
        reaction::pair(handler, move |callback, gate| {
            Listener::scoped(Box::new(move |scope| {
                if !owner.ptr_eq(&scope.capabilities) {
                    return Err(WatchError::WrongHost);
                }
                let callback = callback.clone();
                query
                    .listen(move |change, row| callback(change, row), gate.clone())
                    .map(Into::into)
            }))
        })
    }

    /// Retain the answer and its lifetime explicitly, including a silent baseline.
    pub fn on(
        &self,
        change: Change,
        handler: impl Fn(&V) + Send + Sync + 'static,
    ) -> Result<Observation<K, V>, WatchError> {
        self.app
            .app()
            .operation()
            .enter(|| self.query.on(change, handler))
    }
}

/// A live answer keyed by the consumer's installation path and input position.
pub type ConsumerWatch<'a> =
    CapabilityWatch<'a, RequirementInfo, RequirementInfo, (Vec<usize>, usize)>;

impl<'a> Subject<'a> {
    /// Which inputs have lost every selected provider of this type?
    /// Missing evidence and absent optional dependencies do not count as failures.
    pub fn all_unavailable(&self) -> ConsumerWatch<'a> {
        self.routes(|edge, rows| edge.providers.iter().all(|&id| rows[id].unavailable()))
    }

    /// Which inputs have at least one confirmed ready provider of this type?
    pub fn any_available(&self) -> ConsumerWatch<'a> {
        self.routes(|edge, rows| edge.providers.iter().any(|&id| rows[id].available()))
    }

    fn routes(&self, matches: fn(&RequirementInfo, &[Capability]) -> bool) -> ConsumerWatch<'a> {
        let mut inputs = self.consumers();
        inputs.retain(|edge| edge.resolved && !edge.providers.is_empty());
        let hub = self.plan.app().host.capabilities.source.hub.clone();
        let query = Watch::from_frames(
            RequirementInfo::rule(|_| true),
            Arc::new(|edge: &RequirementInfo| (edge.consumer_path.clone(), edge.position)),
            false,
            Arc::new(move |control, mut receive, clock, gate| {
                let inputs = inputs.clone();
                // The host publishes one row per slot, indexed by installation ID.
                // Compare the final answer once, even if two routes swap at once.
                hub.attach(
                    control,
                    Box::new(move |frame, now| {
                        let answer = frame.map(|frame| {
                            Snapshot::new(
                                frame.revision,
                                inputs
                                    .iter()
                                    .filter(|edge| matches(edge, &frame.rows))
                                    .cloned()
                                    .collect(),
                            )
                        });
                        receive(answer.as_ref(), now)
                    }),
                    clock,
                    gate,
                )
            }),
        );
        CapabilityWatch {
            app: self.plan,
            query,
        }
    }
}

impl App {
    /// Observe the current capabilities that match this predicate. An unbound
    /// requirement has no installation and remains available in `capabilities()`.
    pub fn watch<R: IntoFilter<Capability>>(
        &self,
        predicate: impl Fn(&<Capability as Queryable>::Proxy) -> R,
    ) -> CapabilityWatch<'_> {
        self.follow(Capability::rule(predicate))
    }

    fn follow(&self, rule: Rule<Capability>) -> CapabilityWatch<'_> {
        CapabilityWatch {
            app: self,
            query: self.app().host.capabilities.source.matching(rule),
        }
    }

    /// Re-read the host's existing observations when an external source of
    /// health changed. With no active watch this performs no reads.
    pub fn refresh_capabilities(&self) {
        let _ = self.app().host.capabilities.source.refresh();
    }

    pub(crate) fn listen(&self) -> Result<Vec<Subscription>, RunError> {
        let mut active = Vec::new();
        let mut install = |scope: crate::Scope, listeners: &[Listener]| {
            scope.enter(|| {
                for listener in listeners {
                    active.push(listener.register(&scope).map_err(|source| {
                        self.app()
                            .observation_error(scope.path(), listener.origin, source)
                    })?);
                }
                Ok::<_, RunError>(())
            })
        };
        let host = self.app();
        if !host.root.reactions.is_empty() {
            install(host.installation_scope(&[]), &host.root.reactions)?;
        }
        for item in self.installations() {
            if let Some(module) = item.value::<crate::Module>() {
                if !module.reactions.is_empty() {
                    install(host.scope_at(item.path(), item.path()), &module.reactions)?;
                }
            } else if let Some(listener) = item.value::<Listener>() {
                install(
                    host.installation_scope(item.path()),
                    std::slice::from_ref(listener),
                )?;
            }
        }
        Ok(active)
    }
}

impl crate::AppBuilder {
    pub(crate) fn observation_error(
        &self,
        path: &[usize],
        origin: Option<&'static Location<'static>>,
        source: WatchError,
    ) -> RunError {
        RunError::Observation {
            path: path.to_vec(),
            address: self.diagnostic_label(path),
            origin: origin.or_else(|| (!path.is_empty()).then(|| self.root.at(path).origin)),
            source,
        }
    }
}
