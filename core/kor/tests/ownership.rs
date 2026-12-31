#![forbid(unsafe_code)]

mod support;

use std::future::pending;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::sync::mpsc::{Sender, channel};
use std::task::{Context, Waker};

use kor::{App, Lifecycle, Module, Scope, ScopeError, managed};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn keep_socket() -> Test<SocketAddr> {
    let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let address = socket.local_addr()?;
    Scope::keep(socket)?;
    assert!(TcpListener::bind(address).is_err());
    Ok(address)
}

#[test]
fn nested_calls_own_independent_sockets_and_saved_facts_cannot_reopen_a_call() -> Test {
    assert_eq!(Scope::keep(()), Err(ScopeError::Outside));
    let app = App::builder().build()?;
    let (address, saved) = app.run(|| -> Test<_> {
        let parent = keep_socket()?;
        let child = app.run(keep_socket)??;
        let _rebound = support::rebind(child)?;
        assert!(TcpListener::bind(parent).is_err());
        Ok((parent, Scope::current()?))
    })??;

    let socket = support::rebind(address)?;
    assert_eq!(saved.enter(|| Scope::keep(socket)), Err(ScopeError::Closed));
    drop(support::rebind(address)?);
    Ok(())
}

struct Office(&'static str);

struct Guard(&'static str, Sender<(&'static str, &'static str)>);

impl Drop for Guard {
    fn drop(&mut self) {
        let office = Scope::get::<Office>().map_or("outside", |office| office.0);
        let _ = self.1.send((self.0, office));
    }
}

#[test]
fn host_shutdown_releases_a_guard_under_its_installation_facts() -> Test {
    struct Desk(Sender<(&'static str, &'static str)>);
    impl Lifecycle for Desk {
        fn installed(&self, _: Scope) {
            Scope::keep(Guard("key", self.0.clone())).unwrap();
        }
    }
    let (send, releases) = channel();
    let mut app = App::builder()
        .context(Office("main"))
        .with(
            Module::new()
                .context(Office("branch"))
                .with(managed(Desk(send))),
        )
        .build()?;
    assert!(releases.try_recv().is_err());
    assert!(
        std::pin::pin!(app.shutdown())
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_ready()
    );
    assert_eq!(releases.try_recv()?, ("key", "branch"));
    Ok(())
}

#[test]
fn cancellation_on_another_thread_closes_the_socket_and_unwinds_guards_in_scope() -> Test {
    let app = App::builder().build()?;
    let (opened, addresses) = channel();
    let (closed, releases) = channel();
    let mut request = Box::pin(
        app.scope(async move {
            Scope::keep(Guard("library", closed.clone())).unwrap();
            let address = keep_socket().unwrap();
            Scope::keep(Guard("artwork", closed)).unwrap();
            opened.send(address).unwrap();
            pending::<()>().await;
        })
        .with(Office("north")),
    );
    let mut cx = Context::from_waker(Waker::noop());
    assert!(request.as_mut().poll(&mut cx).is_pending());
    let address = addresses.try_recv()?;
    assert!(TcpListener::bind(address).is_err());
    assert!(releases.try_recv().is_err());

    std::thread::spawn(move || drop(request)).join().unwrap();
    assert_eq!(
        releases.try_iter().collect::<Vec<_>>(),
        [("artwork", "north"), ("library", "north")]
    );
    drop(support::rebind(address)?);
    Ok(())
}

#[test]
fn a_completed_operation_releases_its_socket_before_the_future_is_dropped() -> Test {
    let app = App::builder().build()?;
    let mut request = Box::pin(app.scope(async { keep_socket() }));
    let mut cx = Context::from_waker(Waker::noop());
    let std::task::Poll::Ready(address) = request.as_mut().poll(&mut cx) else {
        panic!("expected immediate completion")
    };
    drop(support::rebind(address??)?);
    drop(request);
    Ok(())
}
