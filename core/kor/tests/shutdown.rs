#![forbid(unsafe_code)]

mod support;

use std::future::{pending, ready};
use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::task::{Context, Poll, Wake, Waker};

use kor::{
    App, CompositionError, LeaseError, Lifecycle, RunError, ScopeError, Shared, ShutdownTimeout,
    managed,
};

type Test = Result<(), Box<dyn std::error::Error>>;

fn now<F: Future>(task: F) -> F::Output {
    match pin!(task).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("unexpected wait"),
    }
}

struct Finish(Arc<AtomicUsize>);

impl Lifecycle for Finish {
    async fn shutdown(&self) {
        self.0.fetch_add(1, SeqCst);
    }
}

struct Reserve(std::sync::mpsc::Sender<SocketAddr>);

impl Lifecycle for Reserve {
    fn installed(&self, _: kor::Scope) {
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        self.0.send(socket.local_addr().unwrap()).unwrap();
        kor::Scope::keep(socket).unwrap();
    }
}

#[test]
fn ordinary_host_drop_still_releases_installation_guards() -> Test {
    let (send, addresses) = std::sync::mpsc::channel();
    let app = App::builder().with(managed(Reserve(send))).build()?;
    let address = addresses.try_recv()?;
    assert!(TcpListener::bind(address).is_err());
    drop(app);
    drop(support::rebind(address)?);
    Ok(())
}

#[test]
fn launch_finishes_cleanup_before_returning_the_original_error() -> Test {
    let occupied = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let address = occupied.local_addr()?;
    let closed = Arc::new(AtomicUsize::new(0));
    let mut host = App::builder()
        .with(managed(Finish(closed.clone())))
        .with(kor::acquire(move || TcpListener::bind(address)))
        .on_start::<TcpListener>()
        .build()?;
    let failed: Test = now(host.launch(async |_| panic!("startup failed")));
    assert!(matches!(
        failed.unwrap_err().downcast_ref::<RunError>(),
        Some(RunError::Acquisition { .. })
    ));
    assert_eq!(closed.load(SeqCst), 1);
    assert!(host.explain().closed);

    let mut bound = None;
    let mut other = App::builder()
        .with(managed(Finish(closed.clone())))
        .with(kor::acquire(|| TcpListener::bind((Ipv4Addr::LOCALHOST, 0))))
        .on_start::<TcpListener>()
        .build()?;
    let interrupted: Test = now(other.launch(async |app| {
        assert!(kor::Scope::current()?.path().is_empty());
        bound = Some(app.run(TcpListener::local_addr)??);
        Err(io::Error::other("cancelled import").into())
    }));
    assert_eq!(interrupted.unwrap_err().to_string(), "cancelled import");
    assert!(kor::Scope::current().is_err());
    assert_eq!(closed.load(SeqCst), 2);
    drop(support::rebind(bound.unwrap())?);
    now(other.shutdown());
    assert_eq!(closed.load(SeqCst), 2);
    Ok(())
}

#[test]
fn cancelling_launch_leaves_cleanup_with_the_embedding_host() -> Test {
    let closed = Arc::new(AtomicUsize::new(0));
    let mut app = App::builder()
        .with(managed(Finish(closed.clone())))
        .build()?;
    let (send, bound) = std::sync::mpsc::channel();
    let mut running = Box::pin(app.launch(async |_| -> Test {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        send.send(listener.local_addr()?)?;
        kor::Scope::keep(listener)?;
        pending().await
    }));
    assert!(
        running
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );
    let address = bound.try_recv()?;
    assert!(TcpListener::bind(address).is_err());
    drop(running);
    drop(support::rebind(address)?);
    assert!(kor::Scope::current().is_err());
    assert_eq!(closed.load(SeqCst), 0);
    now(app.shutdown());
    assert_eq!(closed.load(SeqCst), 1);
    Ok(())
}

#[test]
fn a_lease_can_delay_shutdown_without_revoking_it_or_repeating_completed_cleanup() -> Test {
    type Inbox = Shared<TcpListener, io::Error>;
    let closed = Arc::new(AtomicUsize::new(0));
    let inbox = Inbox::new(|| async { TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) });
    let mut app = App::builder()
        .with(managed(inbox))
        .with(managed(Finish(closed.clone())))
        .build()?;
    let active = now(app.run(Inbox::lease)?)?;
    let address = active.local_addr()?;
    let late = app.run(Inbox::lease)?;

    // A caller can supply any completion signal, including one that yields.
    let mut ticks = 0;
    let deadline = std::future::poll_fn(|cx| {
        ticks += 1;
        if ticks == 1 {
            cx.waker().wake_by_ref();
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    });
    let mut stop = Box::pin(app.shutdown_until(deadline));
    assert!(
        stop.as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );
    assert_eq!(
        now(stop),
        Err(ShutdownTimeout {
            in_flight: 0,
            pending_cleanup: 1
        })
    );
    assert_eq!(closed.load(SeqCst), 1);
    assert_eq!(active.local_addr()?, address);
    assert!(TcpListener::bind(address).is_err());
    assert!(matches!(now(late), Err(LeaseError::Closed)));
    assert!(matches!(
        app.run(|| panic!("closed host admitted work")),
        Err(RunError::Composition(CompositionError::Closed))
    ));

    drop(active);
    now(app.shutdown());
    drop(support::rebind(address)?);
    assert_eq!(closed.load(SeqCst), 1);
    // Completed shutdown wins even if the caller's budget is already gone.
    now(app.shutdown_until(ready(())))?;
    Ok(())
}

#[test]
fn an_expired_wait_releases_its_executor_while_a_task_is_retiring() -> Test {
    struct Waiting(AtomicUsize);
    impl Wake for Waiting {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, SeqCst);
        }
    }
    let mut app = App::builder().build()?;
    let mut request = Box::pin(app.scope(pending::<()>()));
    assert!(
        request
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );
    let task = Arc::new(Waiting(AtomicUsize::new(0)));
    let wake = Waker::from(task.clone());
    let deadline = ready(());
    assert_eq!(
        pin!(app.shutdown_until(deadline)).poll(&mut Context::from_waker(&wake)),
        Poll::Ready(Err(ShutdownTimeout {
            in_flight: 1,
            pending_cleanup: 0
        }))
    );
    drop(wake);
    assert_eq!(Arc::strong_count(&task), 1);
    assert_eq!(now(request), Err(ScopeError::Closed));
    assert_eq!(task.0.load(SeqCst), 0);
    now(app.shutdown());
    Ok(())
}

#[cfg(feature = "watch")]
#[test]
fn shutdown_waits_for_an_admitted_callback_before_releasing_the_owner() -> Test {
    use std::sync::{Mutex, mpsc};
    use std::time::Duration;

    #[derive(linqr::Queryable)]
    struct Reading {
        value: i32,
    }
    let closed = Arc::new(AtomicUsize::new(0));
    let (send, addresses) = mpsc::channel();
    let mut app = App::builder()
        .with(managed(Reserve(send)))
        .with(managed(Finish(closed.clone())))
        .build()?;
    let address = addresses.try_recv()?;
    let readings = kor::Events::<Reading>::new();
    let (entered, began) = mpsc::channel();
    let (release, paused) = mpsc::channel();
    let paused = Mutex::new(paused);
    let wait = Duration::from_secs(10);
    app.react(|| {
        readings.watch(|r| r.value > 0).when(move |_| {
            entered.send(()).unwrap();
            paused.lock().unwrap().recv_timeout(wait).unwrap();
        });
    })?;

    let source = readings.clone();
    let publisher = std::thread::spawn(move || source.publish(Reading { value: 1 }));
    began.recv_timeout(wait)?;
    assert_eq!(
        now(app.shutdown_until(ready(()))),
        Err(ShutdownTimeout {
            in_flight: 1,
            pending_cleanup: 2
        })
    );
    assert_eq!(readings.publish(Reading { value: 2 })?, 0);
    let mut stop = Box::pin(app.shutdown());
    assert!(
        stop.as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );
    assert_eq!(closed.load(SeqCst), 0);
    assert!(
        TcpListener::bind(address).is_err(),
        "root guard released before callback returned"
    );
    release.send(())?;
    assert_eq!(publisher.join().unwrap()?, 1);
    now(stop);
    drop(support::rebind(address)?);
    assert_eq!(closed.load(SeqCst), 1);
    Ok(())
}
