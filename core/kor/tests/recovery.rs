#![forbid(unsafe_code)]

use std::future::{poll_fn, ready};
use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::task::{Context, Poll, Wake, Waker};

use kor::{
    App, LeaseError, Lifecycle, Module, Phase, Readiness, Scope, ScopeError, Shared, managed,
};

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
fn a_waiter_deadline_leaves_one_retry_in_the_installation_scope() -> Test {
    struct Office(&'static str);
    let occupied = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let address = occupied.local_addr()?;
    let attempts = Arc::new(AtomicUsize::new(0));
    let retry = Arc::new(AtomicBool::new(false));
    let listener = Shared::new({
        let attempts = attempts.clone();
        move || {
            assert_eq!(Scope::get::<Office>().unwrap().0, "branch");
            attempts.fetch_add(1, SeqCst);
            async move { TcpListener::bind(address) }
        }
    })
    .retry_when({
        let retry = retry.clone();
        move |error, attempt| {
            assert_eq!(Scope::get::<Office>().unwrap().0, "branch");
            assert_eq!(error.kind(), io::ErrorKind::AddrInUse);
            assert_eq!(attempt, 1);
            let retry = retry.clone();
            Some(poll_fn(move |_| {
                assert_eq!(Scope::get::<Office>().unwrap().0, "branch");
                if retry.load(SeqCst) {
                    Poll::Ready(())
                } else {
                    Poll::Pending
                }
            }))
        }
    })
    .readiness(|| Readiness::Ready);
    let mut app = App::builder()
        .with(
            Module::new()
                .context(Office("branch"))
                .with(managed(listener)),
        )
        .build()?;
    let expired = Arc::new(AtomicBool::new(false));
    let time = expired.clone();
    let mut first = pin!(
        app.scope(app.run(Listener::lease)?)
            .with(Office("caller"))
            .until(poll_fn(move |_| if time.load(SeqCst) {
                Poll::Ready(())
            } else {
                Poll::Pending
            }))
    );
    let mut other = pin!(app.scope(app.run(Listener::lease)?).with(Office("other")));
    assert_eq!(attempts.load(SeqCst), 0);
    assert!(poll(first.as_mut()).is_pending());
    assert!(poll(other.as_mut()).is_pending());
    let status = app.run(Listener::status)?;
    assert_eq!(status.phase, Phase::Opening);
    assert_eq!(status.readiness, Readiness::Unavailable);
    expired.store(true, SeqCst);
    assert!(matches!(
        poll(first.as_mut()),
        Poll::Ready(Err(ScopeError::Deadline))
    ));
    assert_eq!(attempts.load(SeqCst), 1);
    drop(occupied);
    retry.store(true, SeqCst);
    let lease = finish(other)??;
    assert_eq!(lease.local_addr()?, address);
    assert_eq!(attempts.load(SeqCst), 2);
    assert_eq!(app.run(Listener::status)?.readiness, Readiness::Ready);
    drop(lease);
    finish(app.shutdown());
    Ok(())
}

#[test]
fn shutdown_or_last_cancellation_drops_the_signal_and_forbids_a_late_retry() -> Test {
    for shutdown in [false, true] {
        let occupied = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let address = occupied.local_addr()?;
        let attempts = Arc::new(AtomicUsize::new(0));
        let signal = Arc::new(AtomicBool::new(false));
        let listener = Shared::new({
            let attempts = attempts.clone();
            move || {
                attempts.fetch_add(1, SeqCst);
                async move { TcpListener::bind(address) }
            }
        })
        .retry_when({
            let signal = signal.clone();
            move |_, _| {
                let signal = signal.clone();
                Some(poll_fn(move |_| {
                    if signal.load(SeqCst) {
                        Poll::Ready(())
                    } else {
                        Poll::Pending
                    }
                }))
            }
        });
        let mut app = App::builder().with(managed(listener)).build()?;
        let mut pending = Box::pin(app.run(Listener::lease)?);
        assert!(poll(pending.as_mut()).is_pending());
        assert!(poll(pending.as_mut()).is_pending());
        assert_eq!(Arc::strong_count(&signal), 3);
        if shutdown {
            finish(app.shutdown());
            assert_eq!(Arc::strong_count(&signal), 2);
            drop(occupied);
            signal.store(true, SeqCst);
            assert!(matches!(
                poll(pending.as_mut()),
                Poll::Ready(Err(LeaseError::Closed))
            ));
        } else {
            drop(pending);
            assert_eq!(Arc::strong_count(&signal), 2);
            assert_eq!(app.run(Listener::status)?.phase, Phase::Idle);
            drop(occupied);
            signal.store(true, SeqCst);
            finish(app.shutdown());
        }
        assert_eq!(attempts.load(SeqCst), 1);
    }
    Ok(())
}

#[test]
fn immediate_signals_yield_and_the_last_failure_is_shared() -> Test {
    #[derive(Default)]
    struct Count(AtomicUsize);
    impl Wake for Count {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, SeqCst);
        }
    }
    let occupied = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let address = occupied.local_addr()?;
    let attempts = Arc::new(AtomicUsize::new(0));
    let count = attempts.clone();
    let listener = Shared::new(move || async move { TcpListener::bind(address) }).retry_when(
        move |error, attempt| {
            assert_eq!(error.kind(), io::ErrorKind::AddrInUse);
            assert_eq!(count.fetch_add(1, SeqCst) + 1, attempt);
            (attempt < 3).then(|| ready(()))
        },
    );
    let mut first = pin!(listener.lease());
    let mut second = pin!(listener.lease());
    let wakes = Arc::new(Count::default());
    let waker = Waker::from(wakes.clone());
    assert!(
        first
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );
    assert_eq!(wakes.0.load(SeqCst), 1);
    assert!(poll(second.as_mut()).is_pending());
    let (Err(LeaseError::Open(a)), Err(LeaseError::Open(b))) = (finish(first), finish(second))
    else {
        panic!("both waiters should see the last bind error")
    };
    assert_eq!(attempts.load(SeqCst), 3);
    assert!(Arc::ptr_eq(&a, &b));
    Ok(())
}

#[test]
fn incompatible_addresses_return_the_original_error_immediately() {
    let listener = Shared::new(|| async { TcpListener::bind("127.0.0.1:invalid") })
        .retry_when(|error, _| (error.kind() == io::ErrorKind::AddrInUse).then(|| ready(())));
    assert!(
        matches!(finish(listener.lease()), Err(LeaseError::Open(e)) if e.kind()==io::ErrorKind::InvalidInput)
    );
}

#[test]
fn shutdown_during_the_last_signal_poll_cannot_reopen_the_port() -> Test {
    use std::sync::Barrier;
    let occupied = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let address = occupied.local_addr()?;
    let attempts = Arc::new(AtomicUsize::new(0));
    let signal = Arc::new(Barrier::new(2));
    let listener = Shared::new({
        let attempts = attempts.clone();
        move || {
            attempts.fetch_add(1, SeqCst);
            async move { TcpListener::bind(address) }
        }
    })
    .retry_when({
        let signal = signal.clone();
        move |_, _| {
            let signal = signal.clone();
            Some(async move {
                signal.wait();
                signal.wait();
            })
        }
    });
    let mut app = App::builder().with(managed(listener)).build()?;
    let mut wait = Box::pin(app.run(Listener::lease)?);
    assert!(poll(wait.as_mut()).is_pending());
    drop(occupied);
    let driver = std::thread::spawn(move || poll(wait.as_mut()));
    signal.wait();
    let mut shutdown = pin!(app.shutdown());
    let stopping = poll(shutdown.as_mut());
    signal.wait();
    assert!(stopping.is_pending());
    assert!(matches!(
        driver.join().unwrap(),
        Poll::Ready(Err(LeaseError::Closed))
    ));
    finish(shutdown);
    assert_eq!(attempts.load(SeqCst), 1);
    Ok(())
}
