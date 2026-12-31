//! Host ownership of resources, independent of the resource or error type.
use std::any::{Any, type_name};
use std::pin::Pin;

use crate::{Readiness, Scope};

/// Work still outstanding when the host stopped waiting for shutdown.
/// No new work is admitted. Resume with [`App::shutdown`](crate::App::shutdown).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShutdownTimeout {
    /// Scoped operations and callbacks that have yet to return.
    pub in_flight: usize,
    /// Installation cleanup steps still to finish, including the current one.
    pub pending_cleanup: usize,
}

impl std::fmt::Display for ShutdownTimeout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Shutdown timed out with {} in flight and {} cleanup steps pending. Resume with app.shutdown().await.",
            self.in_flight, self.pending_cleanup
        )
    }
}

impl std::error::Error for ShutdownTimeout {}

/// Resource lifetime is independent of the service's ability to do work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, linqr::Queryable)]
pub enum Phase {
    #[default]
    Idle,
    Opening,
    Open,
    Closing,
    Closed,
}

/// The most recent transition reported by a resource owner. Only one is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, linqr::Queryable)]
pub enum ResourceChange {
    Initialized,
    Requested,
    Opened,
    Leased,
    Released,
    Retrying,
    Failed,
    Canceled,
    Closing,
    Closed,
    Stopped,
    HealthChanged,
}

/// Passive facts about ownership. A snapshot never holds a resource or a lease.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, linqr::Queryable)]
pub struct ResourceEvidence {
    pub phase: Phase,
    pub leases: usize,
    pub waiting: usize,
    pub retrying: bool,
    pub last_change: Option<ResourceChange>,
}

/// An owner's latest observation. Reading it must not start work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub phase: Phase,
    pub leases: usize,
    pub readiness: Readiness,
}

impl Default for Status {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            leases: 0,
            readiness: Readiness::Unknown,
        }
    }
}

/// Participate in host observation and orderly shutdown. The default hooks
/// require no work. An owner can retain its installation scope for later polls.
pub trait Lifecycle: Send + Sync + 'static {
    /// Called once per constructed owner, before it is supplied to a consumer.
    fn installed(&self, _scope: Scope) {}

    /// Report an existing observation. Never acquire a resource here.
    fn status(&self) -> Status {
        Status::default()
    }

    /// Return only facts already held by this owner. [App::explain](crate::App::explain)
    /// calls this without an active scope. Never probe health, construct
    /// a provider or start an acquisition here.
    fn evidence(&self) -> Option<ResourceEvidence> {
        None
    }

    /// Finish outstanding cleanup. If the host stops awaiting shutdown, it
    /// can call this again. Preserve any unfinished work in the owner.
    fn shutdown(&self) -> impl Future<Output = ()> + Send {
        std::future::ready(())
    }
}

pub(crate) type Value = dyn Any + Send + Sync;
// A detached reader holds only weak references into the host. Without
// observation the original single-owner allocation is sufficient.
pub(crate) struct HeldValue(
    #[cfg(not(feature = "watch"))] Box<Value>,
    #[cfg(feature = "watch")] std::sync::Arc<Value>,
);

impl HeldValue {
    pub(crate) fn new(value: impl Any + Send + Sync) -> Self {
        #[cfg(not(feature = "watch"))]
        return Self(Box::new(value));
        #[cfg(feature = "watch")]
        Self(std::sync::Arc::new(value))
    }

    #[cfg(feature = "watch")]
    pub(crate) fn downgrade(&self) -> std::sync::Weak<Value> {
        std::sync::Arc::downgrade(&self.0)
    }
}

impl AsRef<Value> for HeldValue {
    fn as_ref(&self) -> &Value {
        self.0.as_ref()
    }
}

pub(crate) type Inspect = fn(&Value) -> &dyn Owner;
pub(crate) type Cleanup<'a> = Pin<Box<dyn Future<Output = ()> + Send + 'a>>;

// Erase only at the heterogeneous installation boundary.
pub(crate) trait Owner: Sync {
    fn attach(&self, scope: Scope);
    fn observe(&self) -> Status;
    fn evidence(&self) -> Option<ResourceEvidence>;
    fn close(&self) -> Cleanup<'_>;
}

impl<T: Lifecycle> Owner for T {
    fn attach(&self, scope: Scope) {
        self.installed(scope);
    }
    fn observe(&self) -> Status {
        self.status()
    }
    fn evidence(&self) -> Option<ResourceEvidence> {
        Lifecycle::evidence(self)
    }
    fn close(&self) -> Cleanup<'_> {
        Box::pin(self.shutdown())
    }
}

pub(crate) fn inspect<T: Lifecycle>(value: &Value) -> &dyn Owner {
    value
        .downcast_ref::<T>()
        .expect("hook paired with its own value")
}

/// An installation that delegates cleanup to the host.
#[must_use]
pub struct Managed {
    pub(crate) value: HeldValue,
    pub(crate) name: &'static str,
    pub(crate) inspect: Inspect,
    // Only the private owner of a role block has an installation constructor.
    pub(crate) constructor: Option<Box<crate::Provider>>,
}

/// Let the host observe and shut down this owner. Consumers still ask for `&T`.
pub fn managed<T: Lifecycle>(owner: T) -> Managed {
    Managed {
        value: HeldValue::new(owner),
        name: type_name::<T>(),
        inspect: inspect::<T>,
        constructor: None,
    }
}
