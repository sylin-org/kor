//! Sample complete committed answers. The clock never owns a connection or
//! a listener. Each sample goes back through the same managed question.

use crate::{Database, Error};
use kor::watch::{Signal, WatchError};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

impl Database {
    /// Set the pause between observations. Defaults to one second. A query
    /// starts no timer until its first listener and shares it across branches.
    pub fn observe_every(mut self, interval: Duration) -> Result<Self, Error> {
        if interval.is_zero() {
            return Err(Error::InvalidValue);
        }
        self.interval = interval;
        Ok(self)
    }

    pub(crate) fn observe(&self, signal: Signal) -> Result<Box<dyn Send + Sync>, WatchError> {
        let interval = self.interval;
        let (owner, stop) = channel::<()>();
        std::thread::Builder::new()
            .name("kor-relational-watch".into())
            .spawn(move || {
                while let Err(RecvTimeoutError::Timeout) = stop.recv_timeout(interval) {
                    // Core stops a panicking listener before unwinding. Other
                    // listeners must still receive subsequent observations.
                    let result =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| signal.sample()));
                    if let Ok(Err(_)) = result {
                        break;
                    }
                }
            })
            .map_err(|error| WatchError::Source(error.to_string()))?;
        // Drop wakes the timer even on a quiet source. Detachment can run in
        // the listener itself so it must never join the sampling thread.
        Ok(Box::new(owner))
    }
}
