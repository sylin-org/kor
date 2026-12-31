#![forbid(unsafe_code)]

mod support;

use std::future::Future;
use std::io;
use std::net::{Ipv4Addr, TcpListener};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, mpsc};
use std::task::{Context, Poll, Wake, Waker};
use std::thread;
use std::time::Duration;

use kor::{App, LeaseError, Module, Scope, Shared, managed, provide};

type Listener = Shared<TcpListener, io::Error>;
const TIMEOUT: Duration = Duration::from_secs(10);

fn now<F: Future>(future: F) -> F::Output {
    match std::pin::pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("expected immediate progress"),
    }
}

fn listener() -> Listener {
    Shared::new(|| async { TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) })
}

#[test]
fn managed_requests_cannot_open_after_host_drop_even_if_created_before_installation() {
    let inbox = listener();
    let early = inbox.lease();
    let plan = App::new().with(managed(inbox)).build().unwrap();
    let later = plan.run(Listener::lease).unwrap();
    drop(plan);
    assert!(matches!(now(early), Err(LeaseError::Closed)));
    assert!(matches!(now(later), Err(LeaseError::Closed)));
}

#[test]
fn cancellation_and_abandoned_cleanup_drop_their_socket_in_the_installation() {
    struct Channel(&'static str);
    struct Socket(TcpListener);
    impl Drop for Socket {
        fn drop(&mut self) {
            assert_eq!(Scope::get::<Channel>().unwrap().0, "inbox");
            assert_eq!(Scope::current().unwrap().path(), [0, 0]);
        }
    }

    for partial in [true, false] {
        let address = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap()
            .local_addr()
            .unwrap();
        let inbox = Shared::with_shutdown(
            move || async move {
                let socket = Socket(TcpListener::bind(address)?);
                if partial {
                    std::future::pending::<()>().await;
                }
                Ok::<_, io::Error>(socket)
            },
            |socket| async move {
                std::future::pending::<()>().await;
                drop(socket);
            },
        );
        let plan = App::new()
            .context(Channel("host"))
            .with(Module::new().context(Channel("inbox")).with(managed(inbox)))
            .build()
            .unwrap();
        let mut lease = Box::pin(plan.run(Shared::<Socket, io::Error>::lease).unwrap());
        let polled = lease.as_mut().poll(&mut Context::from_waker(Waker::noop()));
        match polled {
            Poll::Ready(Ok(socket)) if !partial => {
                assert_eq!(socket.0.local_addr().unwrap(), address)
            }
            Poll::Pending if partial => {}
            _ => panic!("unexpected socket state"),
        }
        drop(lease);
        drop(plan);
        assert!(Scope::current().is_err());
        let _rebound = support::rebind(address).unwrap();
    }
}

#[test]
fn ownership_follows_the_selected_installation_not_the_rust_type()
-> Result<(), Box<dyn std::error::Error>> {
    let app = || {
        App::new()
            .with_named("one", Module::new().with(listener()))?
            .with_named("two", Module::new().with(listener()))
    };
    let first = app()?.defer::<Listener>().build()?;
    let other = app()?.select::<Listener>("one").build()?;
    let a = now(first.select::<Listener>("one")?.run(Listener::lease)?)?;
    let b = now(first.select::<Listener>("one")?.run(Listener::lease)?)?;
    let c = now(first.select::<Listener>("two")?.run(Listener::lease)?)?;
    let d = now(other.run(Listener::lease)?)?;
    let addr = a.local_addr()?;
    assert!(std::ptr::eq(&*a, &*b));
    assert_ne!(c.local_addr()?, addr);
    assert_ne!(d.local_addr()?, addr);
    drop((first, a));
    assert!(TcpListener::bind(addr).is_err());
    drop(b);
    let _rebound = support::rebind(addr)?;
    assert!(TcpListener::bind(c.local_addr()?).is_err());
    assert!(TcpListener::bind(d.local_addr()?).is_err());
    Ok(())
}

#[test]
fn startup_can_retain_a_shared_owner_without_opening_its_resource()
-> Result<(), Box<dyn std::error::Error>> {
    let attempts = Arc::new(AtomicUsize::new(0));
    let opens = attempts.clone();
    let mut plan = App::new()
        .with(provide(move || {
            let opens = opens.clone();
            Shared::new(move || {
                opens.fetch_add(1, SeqCst);
                async { TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) }
            })
        }))
        .on_start::<Listener>()
        .build()?;
    plan.start()?;
    let call = plan.bind(Listener::lease)?;
    let dormant = call.run();
    assert!(plan.capabilities()[0].retained);
    assert_eq!(attempts.load(SeqCst), 0);
    drop(dormant);
    let a = now(call.run())?;
    let b = now(call.run())?;
    assert_eq!(attempts.load(SeqCst), 1);
    assert_eq!(a.local_addr()?, b.local_addr()?);
    let address = a.local_addr()?;
    drop((a, b));
    let _rebound = support::rebind(address)?;
    assert!(plan.capabilities()[0].retained);
    Ok(())
}

struct Signal(mpsc::Sender<()>);
impl Wake for Signal {
    fn wake(self: Arc<Self>) {
        let _ = self.0.send(());
    }
}

type Pause = (mpsc::Sender<()>, Arc<Mutex<mpsc::Receiver<()>>>);

struct PausedDrop {
    listener: TcpListener,
    pause: Option<Pause>,
}

impl Drop for PausedDrop {
    fn drop(&mut self) {
        if let Some((entered, resume)) = self.pause.take() {
            entered.send(()).unwrap();
            resume.lock().unwrap().recv_timeout(TIMEOUT).unwrap();
        }
    }
}

#[test]
fn an_arrival_during_a_synchronous_destructor_waits_for_the_actual_close() -> io::Result<()> {
    let address = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?.local_addr()?;
    let (entered, closing) = mpsc::channel();
    let (resume, gate) = mpsc::channel();
    let gate = Arc::new(Mutex::new(gate));
    let opens = Arc::new(AtomicUsize::new(0));
    let count = opens.clone();
    let owner = Shared::new(move || {
        let pause = (count.fetch_add(1, SeqCst) == 0).then(|| (entered.clone(), gate.clone()));
        async move { TcpListener::bind(address).map(|listener| PausedDrop { listener, pause }) }
    });
    let first = now(owner.lease()).unwrap();
    let closing_thread = thread::spawn(move || drop(first));
    closing.recv_timeout(TIMEOUT).unwrap();
    let (tx, rx) = mpsc::channel();
    let waker = Waker::from(Arc::new(Signal(tx)));
    let mut next = Box::pin(owner.lease());
    let waiting = next.as_mut().poll(&mut Context::from_waker(&waker));
    let attempts = opens.load(SeqCst);
    let occupied = TcpListener::bind(address).is_err();
    resume.send(()).unwrap();
    closing_thread.join().unwrap();
    assert!(waiting.is_pending() && occupied);
    assert_eq!(attempts, 1);
    rx.recv_timeout(TIMEOUT).unwrap();
    let second = now(next).unwrap();
    assert_eq!(second.listener.local_addr()?, address);
    assert_eq!(opens.load(SeqCst), 2);
    drop(second);
    let _rebound = support::rebind(address)?;
    Ok(())
}

#[test]
fn unwind_after_a_real_bind_does_not_strand_the_next_attempt() -> io::Result<()> {
    let address = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?.local_addr()?;
    let attempts = AtomicUsize::new(0);
    let owner = Shared::new(move || {
        let first = attempts.fetch_add(1, SeqCst) == 0;
        async move {
            let listener = TcpListener::bind(address)?;
            assert!(!first, "interrupt startup after binding");
            Ok::<_, io::Error>(listener)
        }
    });
    let result = catch_unwind(AssertUnwindSafe(|| now(owner.lease())));
    assert!(result.is_err());
    let next = now(owner.lease()).unwrap();
    assert_eq!(next.local_addr()?, address);
    Ok(())
}
