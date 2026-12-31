//! One acquisition per source lifetime. Installing the first listener and
//! reserving the first read are a single operation. User work always runs unlocked.
use super::WatchClock;
use super::reaction::Gate;
use super::source::Refresh;
use super::{Control, Scope, Signal, WatchError};
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::ThreadId;
use std::time::Duration;

pub(super) type Reader<T> = Arc<dyn Fn() -> Result<Vec<T>, WatchError> + Send + Sync>;
pub(super) type Open<T> = Arc<dyn Fn(Signal) -> Result<Reader<T>, WatchError> + Send + Sync>;
pub(super) type Receive<T> =
    Box<dyn FnMut(Option<&Snapshot<T>>, Duration) -> Result<(), WatchError> + Send>;

pub(super) struct Snapshot<T> {
    pub revision: u64,
    pub rows: Vec<T>,
}

impl<T> Snapshot<T> {
    pub fn new(revision: u64, rows: Vec<T>) -> Self {
        Self { revision, rows }
    }
}

struct Sink<T> {
    control: Arc<Control>,
    gate: Option<Arc<Gate>>,
    clock: Option<Arc<WatchClock>>,
    ready: Condvar,
    queue: Mutex<Queue<T>>,
}

struct Queue<T> {
    receive: Option<Receive<T>>,
    pending: VecDeque<(Option<Arc<Snapshot<T>>>, Duration)>,
    started: bool,
    ready: bool,
    overflow: bool,
}

impl<T> Sink<T> {
    fn enqueue(&self, frame: &Arc<Snapshot<T>>) {
        self.push(Some(frame.clone()));
    }

    fn push(&self, frame: Option<Arc<Snapshot<T>>>) {
        let mut q = self.queue.lock().unwrap();
        // A tick before the first answer has no membership to advance.
        if frame.is_none() && !q.started {
            return;
        }
        q.started = true;
        let now = self.clock.as_ref().map_or(Duration::ZERO, |c| c.elapsed());
        if q.pending.len() >= 64 {
            q.overflow = true;
        } else {
            q.pending.push_back((frame, now));
        }
    }

    fn wake(&self) {
        self.queue.lock().unwrap().ready = true;
        self.ready.notify_all();
    }

    fn drain(&self) {
        let Some(mut receive) = self.queue.lock().unwrap().receive.take() else {
            return;
        };
        loop {
            let mut q = self.queue.lock().unwrap();
            if q.overflow {
                drop(q);
                self.control.fail(WatchError::Full);
                return;
            }
            // The silent baseline must complete even while the caller is
            // assembling a reaction. Keep later frames in the bounded FIFO.
            if q.ready && self.gate.as_ref().is_some_and(|gate| gate.pending()) {
                q.receive = Some(receive);
                return;
            }
            let Some((frame, now)) = q.pending.pop_front() else {
                q.receive = Some(receive);
                return;
            };
            drop(q);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.control.invoke(|| receive(frame.as_deref(), now))
            }));
            match result {
                Ok(Some(Ok(()))) => self.wake(),
                Ok(Some(Err(e))) => {
                    self.control.fail(e);
                    return;
                }
                Ok(None) => {
                    self.control
                        .fail(self.control.check().err().unwrap_or(WatchError::Closed));
                    return;
                }
                Err(payload) => {
                    self.control
                        .fail(WatchError::Source("listener panicked".into()));
                    std::panic::resume_unwind(payload)
                }
            }
        }
    }
}

pub(super) struct Hub<T> {
    pub ordered: bool,
    open: Option<Open<T>>,
    scope: Option<Scope>,
    state: Mutex<State<T>>,
}

struct State<T> {
    generation: u64,
    reads: u64,
    next: u64,
    sinks: BTreeMap<u64, Arc<Sink<T>>>,
    last: Option<Arc<Snapshot<T>>>,
    reader: Option<Reader<T>>,
    driving: Option<ThreadId>,
    dirty: bool,
}

impl<T> Drop for Hub<T> {
    fn drop(&mut self) {
        for sink in self.state.get_mut().unwrap().sinks.values() {
            sink.control.fail(WatchError::Closed);
        }
    }
}

// Retire the previous answer and drive listeners only after releasing the
// publication lock. This includes arbitrary destructors on application rows.
struct Delivery<T> {
    previous: Option<Arc<Snapshot<T>>>,
    sinks: Vec<Arc<Sink<T>>>,
}

impl<T> Delivery<T> {
    fn run(self) {
        if let Err(payload) = self.drain() {
            std::panic::resume_unwind(payload);
        }
    }

    fn drain(self) -> std::thread::Result<()> {
        drop(self.previous);
        let mut outcome = Ok(());
        for sink in self.sinks {
            outcome = outcome.and(std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                || sink.drain(),
            )));
        }
        outcome
    }
}

impl<T> State<T> {
    fn publish(&mut self, frame: Snapshot<T>) -> Delivery<T> {
        let frame = Arc::new(frame);
        let sinks: Vec<_> = self.sinks.values().cloned().collect();
        for sink in &sinks {
            sink.enqueue(&frame);
        }
        Delivery {
            previous: self.last.replace(frame),
            sinks,
        }
    }

    fn active(&self, generation: u64) -> bool {
        self.generation == generation && !self.sinks.is_empty()
    }
}

// An unwinding opener/reader must wake anyone waiting for its baseline.
// Only the failed generation is affected, even if a callback reconnected.
struct Driving<'a, T: Send + Sync + 'static>(&'a Hub<T>, u64);
impl<T: Send + Sync + 'static> Drop for Driving<'_, T> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.fail(
                self.1,
                WatchError::Source("source interrupted during delivery".into()),
            );
        }
    }
}

impl<T: Send + Sync + 'static> Hub<T> {
    pub fn new(
        open: Option<Open<T>>,
        first: Option<Snapshot<T>>,
        scope: Option<Scope>,
    ) -> Arc<Self> {
        Arc::new(Self {
            ordered: first.is_some(),
            scope,
            open,
            state: Mutex::new(State {
                generation: 0,
                reads: 0,
                next: 0,
                sinks: BTreeMap::new(),
                last: first.map(Arc::new),
                reader: None,
                driving: None,
                dirty: false,
            }),
        })
    }

    fn in_source<R>(&self, read: impl FnOnce() -> Result<R, WatchError>) -> Result<R, WatchError> {
        match &self.scope {
            Some(scope) => scope.callback(read).ok_or(WatchError::Closed)?,
            None => Scope::within(None, read),
        }
    }

    pub fn attach(
        self: &Arc<Self>,
        control: Arc<Control>,
        receive: Receive<T>,
        clock: Option<Arc<WatchClock>>,
        gate: Option<Arc<Gate>>,
    ) -> Result<(), WatchError> {
        if let Some(owner) = &self.scope {
            owner.access().attach(&control)?;
        }
        let sink = Arc::new(Sink {
            control: control.clone(),
            gate,
            clock,
            ready: Condvar::new(),
            queue: Mutex::new(Queue {
                receive: Some(receive),
                pending: VecDeque::new(),
                started: false,
                ready: false,
                overflow: false,
            }),
        });
        let ticks = if let Some(clock) = &sink.clock {
            let weak = Arc::downgrade(&sink);
            Some(clock.listen(move || {
                if let Some(sink) = weak.upgrade() {
                    sink.push(None);
                    sink.drain();
                }
            })?)
        } else {
            None
        };
        if let Some(gate) = &sink.gate {
            let weak = Arc::downgrade(&sink);
            gate.on_resume(move || {
                if let Some(sink) = weak.upgrade() {
                    sink.drain();
                }
            });
        }
        let (id, lead, generation) = {
            let mut s = self.state.lock().unwrap();
            let lead = s.sinks.is_empty() && !self.ordered;
            if lead {
                s.generation += 1;
                s.driving = Some(std::thread::current().id());
            } else if let Some(last) = &s.last {
                sink.enqueue(last);
            } else if s.driving == Some(std::thread::current().id()) {
                return Err(WatchError::Source(
                    "cannot wait recursively for the first read".into(),
                ));
            }
            let id = s.next;
            s.next += 1;
            s.sinks.insert(id, sink.clone());
            (id, lead, s.generation)
        };
        let weak = Arc::downgrade(self);
        let waiter = Arc::downgrade(&sink);
        control.on_stop(move || {
            drop(ticks);
            if let Some(hub) = weak.upgrade() {
                hub.remove(id);
            }
            if let Some(sink) = waiter.upgrade() {
                sink.wake();
            }
        });
        if lead {
            if !self.state.lock().unwrap().active(generation) {
                return control.check();
            }
            let _driving = Driving(self, generation);
            let weak = Arc::downgrade(self);
            let signal = Signal(Arc::new(move |kind| {
                weak.upgrade()
                    .ok_or(WatchError::Closed)?
                    .refresh(Some(generation), kind)
            }));
            let open = self
                .open
                .as_ref()
                .expect("refreshable source has an opener");
            let opened = self.in_source(|| open(signal));
            drop(_driving);
            match opened {
                Err(error) => self.fail(generation, error),
                Ok(reader) => {
                    let mut state = self.state.lock().unwrap();
                    if state.active(generation) {
                        state.reader = Some(reader);
                        drop(state);
                        self.drive(generation)?;
                    }
                }
            }
        }
        sink.drain();
        let mut q = sink.queue.lock().unwrap();
        while !q.ready {
            q = sink.ready.wait(q).unwrap();
        }
        drop(q);
        control.check()
    }

    fn remove(&self, id: u64) {
        let mut state = self.state.lock().unwrap();
        let sink = state.sinks.remove(&id);
        let retired = if state.sinks.is_empty() && !self.ordered {
            state.driving = None;
            state.dirty = false;
            Some((state.reader.take(), state.last.take()))
        } else {
            None
        };
        drop(state);
        drop((sink, retired));
    }

    fn fail(&self, generation: u64, error: WatchError) {
        let mut state = self.state.lock().unwrap();
        if !state.active(generation) {
            return;
        }
        let listeners = std::mem::take(&mut state.sinks);
        let retired = (state.reader.take(), state.last.take());
        state.dirty = false;
        state.driving = None;
        drop(state);
        for sink in listeners.into_values() {
            sink.control.fail(error.clone());
        }
        drop(retired);
    }

    pub fn refresh(&self, expected: Option<u64>, kind: Refresh) -> Result<(), WatchError> {
        if self.open.is_none() {
            return Err(WatchError::Source(
                "this source accepts commits, not refreshes".into(),
            ));
        }
        let mut state = self.state.lock().unwrap();
        if let Some(epoch) = expected
            && !state.active(epoch)
        {
            return Err(WatchError::Closed);
        }
        if state.sinks.is_empty() {
            return Ok(());
        }
        if state.driving.is_some() {
            if matches!(kind, Refresh::Invalidate) {
                state.dirty = true;
            }
            return Ok(());
        }
        state.driving = Some(std::thread::current().id());
        let generation = state.generation;
        drop(state);
        self.drive(generation)
    }

    fn drive(&self, generation: u64) -> Result<(), WatchError> {
        let _driving = Driving(self, generation);
        let mut delivered = Ok(());
        let result = loop {
            let mut state = self.state.lock().unwrap();
            if !state.active(generation) {
                break Ok(());
            }
            state.reads = state.reads.wrapping_add(1);
            let reader = state.reader.clone().expect("active source has a reader");
            drop(state);
            let rows = match self.in_source(move || reader()) {
                Ok(rows) => rows,
                Err(error) => {
                    self.fail(generation, error.clone());
                    break Err(error);
                }
            };
            let mut state = self.state.lock().unwrap();
            if !state.active(generation) {
                break Ok(());
            }
            let revision = state.last.as_ref().map_or(0, |s| s.revision + 1);
            let delivery = state.publish(Snapshot::new(revision, rows));
            drop(state);
            delivered = delivered.and(delivery.drain());
            let mut state = self.state.lock().unwrap();
            if !state.active(generation) {
                break Ok(());
            }
            if !std::mem::take(&mut state.dirty) {
                state.driving = None;
                break Ok(());
            }
        };
        // A listener panic is local. Finish any queued refresh before
        // returning the panic to the caller, leaving sibling listeners live.
        drop(_driving);
        if let Err(payload) = delivered {
            std::panic::resume_unwind(payload);
        }
        result
    }

    pub fn commit(&self, revision: u64, rows: Vec<T>) -> Result<(), WatchError> {
        if !self.ordered {
            return Err(WatchError::Source(
                "only an ordered source accepts commits".into(),
            ));
        }
        let mut state = self.state.lock().unwrap();
        let previous = state.last.as_ref().unwrap().revision;
        if previous.checked_add(1) != Some(revision) {
            let error = WatchError::Gap {
                expected: previous.saturating_add(1),
                observed: revision,
            };
            let retired = if revision > previous {
                state.last.replace(Arc::new(Snapshot::new(revision, rows)))
            } else {
                None
            };
            let lost = std::mem::take(&mut state.sinks);
            drop(state);
            for sink in lost.into_values() {
                sink.control.fail(error.clone());
            }
            drop(retired);
            return Err(error);
        }
        let delivery = state.publish(Snapshot::new(revision, rows));
        drop(state);
        delivery.run();
        Ok(())
    }
}

impl Hub<crate::Capability> {
    // Borrow only the last published facts. No subscription or health read.
    pub(super) fn last(&self) -> Option<Arc<Snapshot<crate::Capability>>> {
        self.state.lock().unwrap().last.clone()
    }

    pub(super) fn observed(
        &self,
        path: &[usize],
        ticket: &std::sync::atomic::AtomicUsize,
        read: impl FnOnce() -> Option<crate::Status>,
    ) {
        use std::sync::atomic::Ordering::SeqCst;
        let mut state = self.state.lock().unwrap();
        if state.sinks.is_empty() {
            return;
        }
        let own = ticket.fetch_add(1, SeqCst).wrapping_add(1);
        if state.driving.is_some() {
            state.dirty = true;
            return;
        }
        let generation = state.generation;
        let reads = state.reads;
        drop(state);
        let Some(status) = read() else { return };
        let mut state = self.state.lock().unwrap();
        if !state.active(generation) || state.reads != reads || ticket.load(SeqCst) != own {
            return;
        }
        if state.driving.is_some() {
            state.dirty = true;
            return;
        }
        let Some(last) = state.last.as_ref() else {
            return;
        };
        let Some(index) = last
            .rows
            .iter()
            .position(|row| row.path.as_deref() == Some(path))
        else {
            return;
        };
        let old = &last.rows[index];
        if old.phase == Some(status.phase)
            && old.leases == status.leases
            && old.readiness == status.readiness
        {
            return;
        }
        let revision = last.revision + 1;
        let mut rows = last.rows.clone();
        let row = &mut rows[index];
        row.phase = Some(status.phase);
        row.leases = status.leases;
        row.readiness = status.readiness;
        let delivery = state.publish(Snapshot::new(revision, rows));
        drop(state);
        delivery.run();
    }
}
