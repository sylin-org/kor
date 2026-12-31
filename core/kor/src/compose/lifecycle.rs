use std::pin::Pin;
use std::task::{Context, Poll};

use super::{App, Catalog, Graph, Input, Provider, Selection};
use crate::lifecycle::{Cleanup, HeldValue, Inspect, Owner};
use crate::{AppBuilder, CompositionError, Managed, Scope, ShutdownTimeout, Status};

impl Catalog {
    pub(super) fn managed_roots<'a>(
        &'a self,
        app: &'a AppBuilder,
    ) -> impl Iterator<Item = (usize, Input)> + 'a {
        self.slots.iter().enumerate().filter_map(move |(id, slot)| {
            let item = self.item(app, id);
            if let Some(provider) = item.value::<Provider>() {
                provider.lifecycle?;
            } else {
                item.value::<Managed>()?.constructor.as_ref()?;
            }
            Some((id, slot.output))
        })
    }

    pub(super) fn managed_value<'a>(
        &self,
        app: &'a AppBuilder,
        id: usize,
    ) -> Option<(&'a HeldValue, Inspect)> {
        let item = self.item(app, id);
        if let Some(direct) = item.value::<Managed>() {
            return Some((&direct.value, direct.inspect));
        }
        let inspect = item.value::<Provider>()?.lifecycle?;
        Some((app.startup.as_ref()?.stored(id)?, inspect))
    }

    pub(super) fn owner<'a>(&self, app: &'a AppBuilder, id: usize) -> Option<&'a dyn Owner> {
        let (value, inspect) = self.managed_value(app, id)?;
        Some(inspect(value.as_ref()))
    }

    pub(super) fn status(&self, app: &AppBuilder, id: usize) -> Option<Status> {
        let owner = self.owner(app, id)?;
        Some(
            app.installation_scope(self.path(Some(id)))
                .enter(|| owner.observe()),
        )
    }
}

impl Graph<'_, '_> {
    pub(super) fn check_owner(&mut self, id: usize, input: Input) -> Result<(), CompositionError> {
        self.request = "installation";
        self.use_slot(self.request, input, id, Selection::Unique)
            .map(|_| ())
    }
}

impl App {
    pub(super) fn install_owners(&mut self) {
        for id in 0..self.catalog.slots.len() {
            if let Some(owner) = self.catalog.owner(&self.app, id) {
                let scope = self.app.installation_scope(self.catalog.path(Some(id)));
                scope.enter(|| owner.attach(scope.clone()));
                self.cleanup.push(id);
            }
        }
        self.cleanup.sort_by_key(|&id| self.catalog.slots[id].order);
    }

    pub(super) fn install_startup(&mut self) {
        let startup = self.app.startup.as_ref().expect("startup committed");
        // A role installed before startup can depend on a startup-owned pool.
        // Keep every prerequisite through the last dependent's cleanup.
        self.cleanup.extend(startup.retained());
        self.cleanup.sort_by_key(|&id| self.catalog.slots[id].order);
    }

    /// Run this application to completion on the caller's executor.
    ///
    /// Start declared work, give the body a root operation, then await shutdown
    /// on success or error. A failed start skips the body. No report is printed.
    /// If the future is dropped or the body panics, the caller still owns the
    /// app and can resume cleanup with [`shutdown`](Self::shutdown).
    pub async fn launch<E>(
        &mut self,
        body: impl AsyncFnOnce(&Self) -> Result<(), E>,
    ) -> Result<(), E>
    where
        E: From<super::RunError> + From<crate::ScopeError>,
    {
        let result = async {
            self.start()?;
            self.scope(body(self)).await?
        }
        .await;
        self.shutdown().await;
        result
    }

    /// Stop admissions, cancel scoped work and wait for it to retire. Then
    /// close dependents before their prerequisites. Release outstanding
    /// leases to let this complete. A canceled shutdown can be awaited again.
    pub async fn shutdown(&mut self) {
        self.app.host.stop().await;
        while let Some(&id) = self.cleanup.last() {
            let scope = self.app.installation_scope(self.catalog.path(Some(id)));
            if let Some(owner) = self.catalog.owner(&self.app, id) {
                let task = scope.enter(|| owner.close());
                Closing {
                    scope: &scope,
                    task: Some(task),
                }
                .await;
                self.catalog.slots[id].stopped = true;
            }
            self.cleanup.pop();
            if let Some(startup) = self.app.startup.as_mut()
                && startup.get(id).is_some()
            {
                scope.enter(|| startup.release(id));
            }
        }
        self.app.startup = None;
    }

    /// Stop accepting work and wait for shutdown until `deadline` resolves.
    /// Supply a timer or other signal from your runtime. Ready shutdown wins
    /// a tie. A deadline can only interrupt work that yields.
    ///
    /// A timeout leaves admissions closed and the remaining owners intact.
    /// Release any outstanding leases and call [`Self::shutdown`] to resume.
    pub async fn shutdown_until(&mut self, deadline: impl Future) -> Result<(), ShutdownTimeout> {
        {
            let mut shutdown = std::pin::pin!(self.shutdown());
            let mut deadline = std::pin::pin!(deadline);
            let complete = std::future::poll_fn(|cx| {
                if shutdown.as_mut().poll(cx).is_ready() {
                    Poll::Ready(true)
                } else {
                    deadline.as_mut().poll(cx).map(|_| false)
                }
            })
            .await;
            if complete {
                return Ok(());
            }
        }
        let in_flight = self.app.host.stop_waiting();
        let pending_cleanup = self.cleanup.len();
        if in_flight == 0 && pending_cleanup == 0 {
            // The last callback retired while the signal was being polled.
            self.shutdown().await;
            return Ok(());
        }
        Err(ShutdownTimeout {
            in_flight,
            pending_cleanup,
        })
    }
}

// Cleanup runs after admissions have closed. A canceled cleanup must drop
// its future in the same scope that polled it, even on another thread.
struct Closing<'a> {
    scope: &'a Scope,
    task: Option<Cleanup<'a>>,
}

impl Future for Closing<'_> {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        self.scope
            .enter(|| self.task.as_mut().unwrap().as_mut().poll(cx))
    }
}

impl Drop for Closing<'_> {
    fn drop(&mut self) {
        self.scope.enter(|| drop(self.task.take()));
    }
}
