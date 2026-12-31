#![forbid(unsafe_code)]

mod support;

use std::future::{Future, poll_fn};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::pin::Pin;
use std::sync::{Arc, Barrier, Mutex, mpsc};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

use kor::{Lease, LeaseError, Lifecycle, Phase, Readiness, Shared};

const TIMEOUT: Duration = Duration::from_secs(10);
type Owner = Arc<Shared<TcpListener, io::Error>>;
type Outcome = Result<Lease<TcpListener, io::Error>, LeaseError<io::Error>>;

// Pause after the actual bind, while the starting future still owns the socket.
#[derive(Default)]
struct Gate {
    attempts: Mutex<Vec<(ThreadId, SocketAddr)>>,
    state: Mutex<(bool, Option<Waker>)>,
}

impl Gate {
    fn only_attempt(&self) -> (ThreadId, SocketAddr) {
        let attempts = self.attempts.lock().unwrap();
        assert_eq!(attempts.len(), 1);
        attempts[0]
    }

    fn release(&self) {
        let waker = {
            let mut state = self.state.lock().unwrap();
            state.0 = true;
            state.1.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    async fn bind(&self, address: SocketAddr) -> io::Result<TcpListener> {
        let result = TcpListener::bind(address);
        let bound = match &result {
            Ok(socket) => socket.local_addr()?,
            Err(_) => address,
        };
        self.attempts
            .lock()
            .unwrap()
            .push((thread::current().id(), bound));
        self.hold().await;
        result
    }

    async fn hold(&self) {
        poll_fn(|cx| {
            let mut state = self.state.lock().unwrap();
            if state.0 {
                Poll::Ready(())
            } else {
                state.1 = Some(cx.waker().clone());
                Poll::Pending
            }
        })
        .await;
    }
}

fn listener(address: SocketAddr) -> (Owner, Arc<Gate>) {
    let gate = Arc::new(Gate::default());
    let start = gate.clone();
    let owner = Shared::new(move || {
        let start = start.clone();
        async move { start.bind(address).await }
    });
    (Arc::new(owner), gate)
}

struct Signal(mpsc::Sender<()>);

impl Wake for Signal {
    fn wake(self: Arc<Self>) {
        let _ = self.0.send(());
    }
}

struct Waiter {
    future: Pin<Box<dyn Future<Output = Outcome> + Send>>,
    waker: Waker,
    signals: mpsc::Receiver<()>,
}

impl Waiter {
    fn new(owner: &Owner) -> Self {
        let owner = owner.clone();
        let (tx, signals) = mpsc::channel();
        Self {
            future: Box::pin(async move { owner.lease().await }),
            waker: Waker::from(Arc::new(Signal(tx))),
            signals,
        }
    }

    fn poll(&mut self) -> Poll<Outcome> {
        self.future
            .as_mut()
            .poll(&mut Context::from_waker(&self.waker))
    }

    // A manual repoll could hide a lost wake after cancellation.
    fn woken(mut self) -> Outcome {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .expect("wake storm");
            self.signals.recv_timeout(remaining).expect("lost wake");
            if let Poll::Ready(outcome) = self.poll() {
                return outcome;
            }
        }
    }

    fn finish(mut self) -> Outcome {
        match self.poll() {
            Poll::Pending => self.woken(),
            Poll::Ready(outcome) => outcome,
        }
    }
}

#[test]
fn cancelling_the_first_driver_keeps_the_surviving_waiter_live() -> io::Result<()> {
    let (owner, gate) = listener((Ipv4Addr::LOCALHOST, 0).into());
    let barrier = Arc::new(Barrier::new(2));
    let (tx, rx) = mpsc::channel();
    for _ in 0..2 {
        let (barrier, tx) = (barrier.clone(), tx.clone());
        let mut waiter = Waiter::new(&owner);
        thread::spawn(move || {
            barrier.wait();
            assert!(waiter.poll().is_pending());
            let _ = tx.send((thread::current().id(), waiter));
        });
    }
    drop(tx);
    let (id, a) = rx.recv_timeout(TIMEOUT).unwrap();
    let (_, b) = rx.recv_timeout(TIMEOUT).unwrap();
    let (starter, address) = gate.only_attempt();
    let (mut driver, survivor) = if id == starter { (a, b) } else { (b, a) };
    assert!(driver.poll().is_pending());
    survivor.signals.try_iter().for_each(drop);
    drop(driver);
    gate.release();
    let lease = survivor.woken().unwrap();
    assert_eq!(lease.local_addr()?, address);
    gate.only_attempt();

    // The client initiates close so the server port can be reused immediately.
    let mut client = TcpStream::connect_timeout(&address, TIMEOUT)?;
    client.set_write_timeout(Some(TIMEOUT))?;
    client.write_all(b"received")?;
    client.shutdown(Shutdown::Write)?;
    lease.set_nonblocking(true)?;
    let deadline = Instant::now() + TIMEOUT;
    let mut peer = loop {
        match lease.accept() {
            Ok((peer, _)) => break peer,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                thread::yield_now()
            }
            Err(e) => return Err(e),
        }
    };
    peer.set_nonblocking(false)?;
    peer.set_read_timeout(Some(TIMEOUT))?;
    let mut bytes = Vec::new();
    peer.read_to_end(&mut bytes)?;
    assert_eq!(bytes, b"received");
    drop((peer, client));
    assert!(TcpListener::bind(address).is_err());
    drop(lease);
    let _rebound = support::rebind(address)?;
    Ok(())
}

#[test]
fn an_unpolled_recipient_keeps_the_listener_alive() -> io::Result<()> {
    let (owner, gate) = listener((Ipv4Addr::LOCALHOST, 0).into());
    let mut first = Waiter::new(&owner);
    let mut slow = Waiter::new(&owner);
    assert!(first.poll().is_pending());
    assert!(slow.poll().is_pending());
    let (_, address) = gate.only_attempt();
    gate.release();
    drop(first.finish().unwrap());
    assert!(TcpListener::bind(address).is_err());
    let lease = slow.woken().unwrap();
    assert_eq!(lease.local_addr()?, address);
    gate.only_attempt();
    drop(lease);
    let _rebound = support::rebind(address)?;
    Ok(())
}

#[test]
fn a_failed_bind_reaches_both_waiters_and_allows_retry() -> io::Result<()> {
    let blocker = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let address = blocker.local_addr()?;
    let (owner, gate) = listener(address);
    let mut a = Waiter::new(&owner);
    let mut b = Waiter::new(&owner);
    assert!(a.poll().is_pending());
    assert!(b.poll().is_pending());
    gate.release();
    let first = a.finish().err().expect("the port is occupied");
    assert_eq!(owner.status().readiness, Readiness::Unavailable);
    gate.only_attempt();
    drop(blocker);
    let retry = Waiter::new(&owner).finish().unwrap();
    assert_eq!(owner.status().readiness, Readiness::Unknown);
    // A fresh successful attempt cannot overwrite the slow waiter's error.
    let second = b.woken().err().expect("the same bind must fail");
    let (LeaseError::Open(first), LeaseError::Open(second)) = (first, second) else {
        panic!("both waiters must receive the same opener error");
    };
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(retry.local_addr()?, address);
    assert_eq!(gate.attempts.lock().unwrap().len(), 2);
    drop(retry);
    let _rebound = support::rebind(address)?;
    Ok(())
}

#[test]
fn cancelling_the_only_waiter_closes_the_partial_listener() -> io::Result<()> {
    let (owner, gate) = listener((Ipv4Addr::LOCALHOST, 0).into());
    let mut waiter = Waiter::new(&owner);
    assert!(waiter.poll().is_pending());
    let (_, address) = gate.only_attempt();
    assert!(TcpListener::bind(address).is_err());
    drop(waiter);
    let _rebound = support::rebind(address)?;
    gate.release();
    gate.only_attempt();
    let fresh = Waiter::new(&owner).finish().unwrap();
    assert_ne!(fresh.local_addr()?, address);
    assert_eq!(gate.attempts.lock().unwrap().len(), 2);
    Ok(())
}

fn poll_once<F: Future>(task: Pin<&mut F>) -> Poll<F::Output> {
    task.poll(&mut Context::from_waker(Waker::noop()))
}

#[test]
fn shutdown_reclaims_a_partial_open_even_if_a_waiter_never_returns() -> io::Result<()> {
    let (owner, gate) = listener((Ipv4Addr::LOCALHOST, 0).into());
    let mut first = Waiter::new(&owner);
    let mut other = Waiter::new(&owner);
    assert!(first.poll().is_pending());
    assert!(other.poll().is_pending());
    assert_eq!(owner.status().phase, Phase::Opening);
    let (_, address) = gate.only_attempt();
    assert!(TcpListener::bind(address).is_err());
    assert!(poll_once(std::pin::pin!(owner.shutdown())).is_ready());
    let _rebound = support::rebind(address)?;
    assert_eq!(owner.status().phase, Phase::Closed);
    assert!(matches!(other.woken(), Err(LeaseError::Closed)));
    assert!(matches!(first.woken(), Err(LeaseError::Closed)));
    gate.only_attempt();
    Ok(())
}

#[test]
fn shutdown_waits_for_the_poll_in_progress_then_cancels_its_socket() -> io::Result<()> {
    let (entered, bound) = mpsc::channel();
    let (resume, wait) = mpsc::channel();
    let wait = Arc::new(Mutex::new(wait));
    let owner = Arc::new(Shared::new(move || {
        let (entered, wait) = (entered.clone(), wait.clone());
        async move {
            let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
            entered.send(socket.local_addr()?).unwrap();
            wait.lock().unwrap().recv_timeout(TIMEOUT).unwrap();
            std::future::pending().await
        }
    }));
    let mut first = Waiter::new(&owner);
    let opening = thread::spawn(move || {
        assert!(first.poll().is_pending());
        first
    });
    let address = bound.recv_timeout(TIMEOUT).unwrap();
    let (tx, rx) = mpsc::channel();
    let waker = Waker::from(Arc::new(Signal(tx)));
    let mut shutdown = Box::pin(owner.shutdown());
    assert!(
        shutdown
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );
    resume.send(()).unwrap();
    let first = opening.join().unwrap();
    rx.recv_timeout(TIMEOUT)
        .expect("driver did not wake shutdown");
    assert!(poll_once(shutdown.as_mut()).is_ready());
    let _rebound = support::rebind(address)?;
    assert!(matches!(first.woken(), Err(LeaseError::Closed)));
    Ok(())
}

fn closing_listener() -> (Owner, Arc<Gate>, Arc<Gate>) {
    let opens = Arc::new(Gate::default());
    opens.release();
    let closes = Arc::new(Gate::default());
    let open = opens.clone();
    let close = closes.clone();
    let owner = Shared::with_shutdown(
        move || {
            let open = open.clone();
            async move {
                let address = open
                    .attempts
                    .lock()
                    .unwrap()
                    .first()
                    .map(|(_, addr)| *addr)
                    .unwrap_or_else(|| (Ipv4Addr::LOCALHOST, 0).into());
                open.bind(address).await
            }
        },
        move |socket| {
            let close = close.clone();
            async move {
                close
                    .attempts
                    .lock()
                    .unwrap()
                    .push((thread::current().id(), socket.local_addr().unwrap()));
                close.hold().await;
                drop(socket);
            }
        },
    );
    (Arc::new(owner), opens, closes)
}

#[test]
fn shutdown_rejects_admission_and_finishes_the_last_release_after_cancellation() -> io::Result<()> {
    let (owner, opens, closes) = closing_listener();
    let stale = owner.lease();
    let first = Waiter::new(&owner).finish().unwrap();
    let second = Waiter::new(&owner).finish().unwrap();
    let address = first.local_addr()?;
    let status = owner.status();
    assert_eq!(status.phase, Phase::Open);
    assert_eq!(status.leases, 2);
    assert_eq!(status.readiness, Readiness::Unknown);
    let (tx, rx) = mpsc::channel();
    let waker = Waker::from(Arc::new(Signal(tx)));
    let mut shutdown = Box::pin(owner.shutdown());
    assert!(
        shutdown
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );
    assert!(matches!(
        poll_once(std::pin::pin!(stale)),
        Poll::Ready(Err(LeaseError::Closed))
    ));
    drop(first);
    assert_eq!(owner.status().leases, 1);
    assert_eq!(second.local_addr()?, address);
    assert!(closes.attempts.lock().unwrap().is_empty());
    drop(second);
    rx.recv_timeout(TIMEOUT)
        .expect("final release did not wake shutdown");
    assert!(poll_once(shutdown.as_mut()).is_pending());
    assert_eq!(owner.status().phase, Phase::Closing);
    drop(shutdown);
    assert!(matches!(
        Waiter::new(&owner).finish(),
        Err(LeaseError::Closed)
    ));
    assert!(TcpListener::bind(address).is_err());
    closes.release();
    assert!(poll_once(std::pin::pin!(owner.shutdown())).is_ready());
    assert!(poll_once(std::pin::pin!(owner.shutdown())).is_ready());
    let status = owner.status();
    assert_eq!(status.phase, Phase::Closed);
    assert_eq!(status.leases, 0);
    assert_eq!(status.readiness, Readiness::Unavailable);
    opens.only_attempt();
    closes.only_attempt();
    let _rebound = support::rebind(address)?;
    Ok(())
}

#[test]
fn cancelling_the_release_wait_cannot_bypass_shutdown() -> io::Result<()> {
    let (owner, opens, closes) = closing_listener();
    let first = Waiter::new(&owner).finish().unwrap();
    let address = first.local_addr()?;
    let other = Waiter::new(&owner).finish().unwrap();
    assert!(poll_once(std::pin::pin!(other.release())).is_ready());
    assert!(closes.attempts.lock().unwrap().is_empty());

    let mut release = Box::pin(first.release());
    assert!(poll_once(release.as_mut()).is_pending());
    let mut next = Waiter::new(&owner);
    assert!(next.poll().is_pending());
    assert!(poll_once(release.as_mut()).is_pending());
    assert_eq!(closes.only_attempt().1, address);
    assert!(TcpListener::bind(address).is_err());
    opens.only_attempt();
    next.signals.try_iter().for_each(drop);
    drop(release);
    closes.release();
    let replacement = next.woken().unwrap();
    assert_eq!(replacement.local_addr()?, address);
    assert_eq!(opens.attempts.lock().unwrap().len(), 2);
    assert!(poll_once(std::pin::pin!(replacement.release())).is_ready());
    assert_eq!(closes.attempts.lock().unwrap().len(), 2);
    let _rebound = support::rebind(address)?;
    Ok(())
}

#[test]
fn explicit_drain_finishes_a_dropped_lease_without_starting_another() -> io::Result<()> {
    let (owner, opens, closes) = closing_listener();
    let lease = Waiter::new(&owner).finish().unwrap();
    let address = lease.local_addr()?;
    drop(lease);
    let mut drain = Box::pin(owner.drain());
    assert!(poll_once(drain.as_mut()).is_pending());
    assert!(TcpListener::bind(address).is_err());
    closes.release();
    assert!(poll_once(drain.as_mut()).is_ready());
    opens.only_attempt();
    closes.only_attempt();
    let _rebound = support::rebind(address)?;
    Ok(())
}

#[test]
fn racing_last_releases_schedule_one_shutdown() -> io::Result<()> {
    let (owner, opens, closes) = closing_listener();
    let a = Waiter::new(&owner).finish().unwrap();
    let b = Waiter::new(&owner).finish().unwrap();
    let address = a.local_addr()?;
    let barrier = Barrier::new(2);
    thread::scope(|scope| {
        scope.spawn(|| {
            barrier.wait();
            drop(a);
        });
        barrier.wait();
        drop(b);
    });
    closes.release();
    assert!(poll_once(std::pin::pin!(owner.drain())).is_ready());
    opens.only_attempt();
    closes.only_attempt();
    let _rebound = support::rebind(address)?;
    Ok(())
}

#[test]
fn a_delayed_release_only_waits_for_its_own_shutdown() -> io::Result<()> {
    let (owner, opens, closes) = closing_listener();
    let first = Waiter::new(&owner).finish().unwrap();
    let address = first.local_addr()?;
    let mut old_release = Box::pin(first.release());
    assert!(poll_once(old_release.as_mut()).is_pending());
    closes.release();
    let second = Waiter::new(&owner).finish().unwrap();
    closes.state.lock().unwrap().0 = false;
    let mut new_release = Box::pin(second.release());
    assert!(poll_once(new_release.as_mut()).is_pending());
    assert!(poll_once(old_release.as_mut()).is_ready());
    assert!(TcpListener::bind(address).is_err());
    closes.release();
    assert!(poll_once(new_release.as_mut()).is_ready());
    assert_eq!(opens.attempts.lock().unwrap().len(), 2);
    assert_eq!(closes.attempts.lock().unwrap().len(), 2);
    let _rebound = support::rebind(address)?;
    Ok(())
}
