#![forbid(unsafe_code)]

mod support;

use kor::{
    App, LeaseError, Lifecycle, Phase, ResourceChange as Change, ResourceEvidence, Shared, managed,
};
use std::future::{pending, ready};
use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::pin::{Pin, pin};
use std::task::{Context, Poll, Waker};

type Listener = Shared<TcpListener, io::Error>;
type Test = Result<(), Box<dyn std::error::Error>>;

fn poll<F: Future>(task: Pin<&mut F>) -> Poll<F::Output> {
    task.poll(&mut Context::from_waker(Waker::noop()))
}

fn finish<F: Future>(task: F) -> F::Output {
    let Poll::Ready(result) = poll(pin!(task)) else {
        panic!("unexpected wait")
    };
    result
}

#[test]
fn snapshots_neither_invoke_health_nor_hold_a_lease() -> Test {
    let listener = Shared::new(|| async { TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) })
        .readiness(|| panic!("inspection called health"));
    let mut app = App::builder().with(managed(listener)).build()?;
    let observe = || app.run(Listener::evidence).unwrap().unwrap();
    let first = app.run(Listener::lease)?;
    assert_eq!(observe(), ResourceEvidence::default());
    let first = finish(first)?;
    let address = first.local_addr()?;
    let snapshot = observe();
    assert_eq!(snapshot.phase, Phase::Open);
    assert_eq!(snapshot.last_change, Some(Change::Opened));
    let second = finish(app.run(Listener::lease)?)?;
    assert_eq!(observe().leases, 2);
    assert_eq!(observe().last_change, Some(Change::Leased));
    #[cfg(feature = "watch")]
    {
        app.run(Listener::health_changed)?;
        assert_eq!(observe().last_change, Some(Change::HealthChanged));
    }
    drop(first);
    assert_eq!(observe().leases, 1);
    assert_eq!(observe().last_change, Some(Change::Released));
    drop(second);
    assert_eq!(observe().phase, Phase::Idle);
    assert_eq!(observe().last_change, Some(Change::Released));
    drop(support::rebind(address)?);
    finish(app.shutdown());
    assert_eq!(snapshot.leases, 1);
    Ok(())
}

#[test]
fn refusal_retry_and_last_waiter_cancellation_are_distinct() -> Test {
    let occupied = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let address = occupied.local_addr()?;
    let owner = Shared::new(move || async move { TcpListener::bind(address) });
    assert!(matches!(finish(owner.lease()), Err(LeaseError::Open(_))));
    let failed = owner.evidence().unwrap();
    assert_eq!(failed.phase, Phase::Idle);
    assert_eq!(failed.last_change, Some(Change::Failed));
    assert!(!failed.retrying);
    let owner = owner.retry_when(|_, _| Some(pending()));
    let mut first = Box::pin(owner.lease());
    let mut second = Box::pin(owner.lease());
    assert!(poll(first.as_mut()).is_pending());
    let retry = owner.evidence().unwrap();
    assert_eq!(retry.last_change, Some(Change::Retrying));
    assert!(retry.retrying);
    assert!(poll(second.as_mut()).is_pending());
    assert_eq!(owner.evidence().unwrap().waiting, 2);
    drop(first);
    let remaining = owner.evidence().unwrap();
    assert_eq!(remaining.waiting, 1);
    assert!(remaining.retrying);
    drop(second);
    let canceled = owner.evidence().unwrap();
    assert_eq!(canceled.phase, Phase::Idle);
    assert_eq!(canceled.last_change, Some(Change::Canceled));
    assert!(!canceled.retrying);
    finish(owner.shutdown());
    assert!(matches!(finish(owner.lease()), Err(LeaseError::Closed)));
    let stopped = owner.evidence().unwrap();
    assert_eq!(stopped.phase, Phase::Closed);
    assert_eq!(stopped.last_change, Some(Change::Stopped));
    assert_eq!(stopped.waiting, 0);
    Ok(())
}

#[test]
fn asynchronous_close_is_distinct_from_its_completion() -> Test {
    let owner = Shared::with_shutdown(
        || async { TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) },
        |socket| async move {
            ready(()).await;
            drop(socket);
        },
    );
    let lease = finish(owner.lease())?;
    let address = lease.local_addr()?;
    drop(lease);
    let closing = owner.evidence().unwrap();
    assert_eq!(closing.phase, Phase::Closing);
    assert_eq!(closing.last_change, Some(Change::Closing));
    assert!(TcpListener::bind(address).is_err());
    finish(owner.drain());
    assert_eq!(owner.evidence().unwrap().last_change, Some(Change::Closed));
    drop(support::rebind(address)?);
    Ok(())
}
