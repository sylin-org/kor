//! Explicit elapsed time is another input, independent of source revisions.
use super::{Events, Subscription, WatchError};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(linqr::Queryable)]
struct Tick {}

/// A monotonic elapsed clock for timed answers in one or more scopes.
/// Start at zero. Let the host's timer, replay or test call [Self::advance_to].
/// Each reading stands until the next advance. Clones share a timeline.
#[derive(Clone, Default)]
pub struct WatchClock {
    now: Arc<Mutex<Duration>>,
    ticks: Events<Tick>,
}

impl WatchClock {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn elapsed(&self) -> Duration {
        *self.now.lock().unwrap()
    }

    /// Advance time even when every observed source is quiet. Concurrent
    /// notifications sample the latest time. Repeating a time is harmless.
    pub fn advance_to(&self, elapsed: Duration) -> Result<(), WatchError> {
        {
            let mut now = self.now.lock().unwrap();
            if elapsed < *now {
                return Err(WatchError::ClockRegression);
            }
            *now = elapsed;
        }
        self.ticks.publish(Tick {})?;
        Ok(())
    }

    pub(super) fn listen(
        &self,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<Subscription, WatchError> {
        self.ticks.watch(|_| true).subscribe(move |_| wake())
    }
}

// Only timed watches retain candidates that are still too young to deliver.
// Updates replace their values. Absence resets the start, even between ticks.
pub(super) struct Episodes<K, V> {
    duration: Duration,
    active: BTreeMap<K, (Duration, V)>,
}

impl<K: Ord + Clone, V: Clone> Episodes<K, V> {
    pub(super) fn new(duration: Duration) -> Self {
        Self {
            duration,
            active: BTreeMap::new(),
        }
    }

    pub(super) fn update(&mut self, now: Duration, rows: Vec<(K, V)>) -> Result<(), WatchError> {
        let mut next = BTreeMap::new();
        for (key, value) in rows {
            let start = self.active.get(&key).map_or(now, |entry| entry.0);
            if next.insert(key, (start, value)).is_some() {
                return Err(WatchError::Source(
                    "Duplicate key in a timed answer.".into(),
                ));
            }
        }
        self.active = next;
        Ok(())
    }

    pub(super) fn ready(&self, now: Duration) -> Vec<(K, V)> {
        self.active
            .iter()
            .filter(|(_, (start, _))| now.saturating_sub(*start) >= self.duration)
            .map(|(key, (_, value))| (key.clone(), value.clone()))
            .collect()
    }
}
