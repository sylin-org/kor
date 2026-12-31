//! A private contributor owns its own end-of-period handoff.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use accounting::{Clock, inbox};
use kor::{CompositionError, Lifecycle, Module, Phase, Readiness, Scope, Status, managed};

struct Period {
    finished: Sender<u64>,
    closed: AtomicBool,
}

impl Lifecycle for Period {
    fn status(&self) -> Status {
        let closed = self.closed.load(Ordering::Acquire);
        Status {
            phase: if closed { Phase::Closed } else { Phase::Open },
            readiness: if closed {
                Readiness::Unavailable
            } else {
                Readiness::Ready
            },
            leases: 0,
        }
    }

    async fn shutdown(&self) {
        self.finished
            .send(Scope::get::<Clock>().unwrap().0)
            .unwrap();
        self.closed.store(true, Ordering::Release);
    }
}

pub fn erp(finished: Sender<u64>) -> Result<Module, CompositionError> {
    let period = Period {
        finished,
        closed: AtomicBool::new(false),
    };
    Module::new()
        .with_named("accounting", inbox::feeds()?)?
        .local_named("period", managed(period))
}
