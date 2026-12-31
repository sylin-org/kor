//! The host may choose a feed. Only Accounting knows its socket and error types.
use std::future::poll_fn;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::Poll;

use kor::{CompositionError, Lease, Module, Plan, Readiness, Scope, Shared, managed};

use super::{Clock, TLS, TlsVerify};

pub struct Tenant(pub &'static str);
struct Office(&'static str);

#[derive(Clone, Debug)]
pub struct Entry {
    pub step: &'static str,
    pub clock: u64,
    pub office: &'static str,
    pub path: Vec<usize>,
    pub tenant: Option<&'static str>,
}

#[derive(Clone, Default)]
pub struct Journal(Arc<Mutex<Vec<Entry>>>);

impl Journal {
    pub fn entries(&self) -> Vec<Entry> {
        self.0.lock().unwrap().clone()
    }
}

fn record(step: &'static str) {
    let entry = Entry {
        step,
        clock: Scope::get::<Clock>().unwrap().0,
        office: Scope::get::<Office>().unwrap().0,
        path: Scope::current().unwrap().path().to_vec(),
        tenant: Scope::get::<Tenant>().ok().map(|t| t.0),
    };
    Scope::get::<Journal>()
        .unwrap()
        .0
        .lock()
        .unwrap()
        .push(entry);
}

// Leave the bound socket in the future while the executor switches callers.
async fn suspend() {
    let mut first = true;
    poll_fn(|cx| {
        if std::mem::take(&mut first) {
            cx.waker().wake_by_ref();
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    })
    .await
}

struct Socket {
    listener: TcpListener,
    accepting: Arc<AtomicBool>,
}

#[derive(Debug)]
struct BindError(io::ErrorKind);
type Feed = Shared<Socket, BindError>;

fn feed() -> Feed {
    let available = Arc::new(AtomicBool::new(false));
    let accepting = available.clone();
    Shared::with_shutdown(
        move || {
            record("opening");
            let accepting = accepting.clone();
            async move {
                let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                    .map_err(|err| BindError(err.kind()))?;
                record("bound");
                suspend().await;
                record("resumed");
                suspend().await;
                record("accepting");
                accepting.store(true, Ordering::Release);
                Ok(Socket {
                    listener: socket,
                    accepting,
                })
            }
        },
        |socket| {
            socket.accepting.store(false, Ordering::Release);
            record("retiring");
            async move {
                record("closing");
                suspend().await;
                drop(socket);
                record("closed");
            }
        },
    )
    .readiness(move || {
        if available.load(Ordering::Acquire) {
            Readiness::Ready
        } else {
            Readiness::Unavailable
        }
    })
}

pub fn feeds() -> Result<Module, CompositionError> {
    Ok(Module::new()
        .context(Office("accounting"))
        .with_named("receivables", managed(feed()))?
        .with_named("payables", managed(feed()))?
        .with(TLS.offer()))
}

pub fn select(app: kor::AppBuilder, path: &str) -> kor::AppBuilder {
    app.select::<Feed>(path)
}

/// A desk relies on the feed selected by its enclosing host.
pub fn desk() -> Module {
    Module::new().require::<Feed>()
}

#[cfg(feature = "watch")]
pub fn outages(app: &kor::App) -> kor::watch::ConsumerWatch<'_> {
    app.of::<Feed>().all_unavailable()
}

pub struct Inbox {
    lease: Lease<Socket, BindError>,
    pub verified: bool,
}

impl Inbox {
    pub fn address(&self) -> io::Result<SocketAddr> {
        self.lease.listener.local_addr()
    }

    pub fn pause_intake(&self) {
        self.lease.accepting.store(false, Ordering::Release);
    }
}

pub async fn listen(plan: &Plan) -> io::Result<Inbox> {
    let (request, verified) = plan
        .run(|feed: &Feed, tls: &TlsVerify| (feed.lease(), tls.0))
        .map_err(io::Error::other)?;
    let lease = request.await.map_err(|error| match error {
        kor::LeaseError::Open(error) => io::Error::from(error.0),
        kor::LeaseError::Closed => io::Error::from(io::ErrorKind::NotConnected),
    })?;
    Ok(Inbox { lease, verified })
}
