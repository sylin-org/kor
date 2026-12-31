#![forbid(unsafe_code)]

use std::any::{type_name, type_name_of_val};
use std::io;
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener};
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use kor::{App, CompositionError, Function, Module, provide};

struct Port(u16);
struct Scheme(&'static str);

fn address(host: &Ipv4Addr, port: &Port) -> SocketAddrV4 {
    SocketAddrV4::new(*host, port.0)
}

fn url(endpoint: &SocketAddrV4, scheme: Option<&Scheme>) -> String {
    format!("{}://{endpoint}", scheme.map_or("http", |s| s.0))
}

// A contributor can add a convention without knowing the functions' types.
fn service<Args, F>(f: F) -> Module
where
    F: Function<Args> + Send + Sync + 'static,
    F::Output: Send + Sync + 'static,
{
    Module::new().with(provide(f))
}

#[test]
fn a_composed_result_can_feed_an_unrelated_consumer() -> Result<(), CompositionError> {
    let integration = || Module::new().with(service(url)).with(service(address));
    let caption = String::from("listen");
    let announce = |target: &String| format!("{caption} at {target}");
    let base = || App::new().with(integration()).with(Ipv4Addr::LOCALHOST);
    let available = base().with(Port(8080));
    let unavailable = base();

    assert_eq!(
        available.bind(announce)?.run(),
        "listen at http://127.0.0.1:8080"
    );
    let Err(CompositionError::MissingDependency { path }) = unavailable.bind(announce) else {
        panic!("removing the port must break the full dependency chain");
    };
    assert_eq!(
        path,
        [
            type_name_of_val(&announce),
            type_name::<String>(),
            type_name::<SocketAddrV4>(),
            type_name::<Port>(),
        ]
    );
    Ok(())
}

#[test]
fn an_unrequested_cycle_cannot_start_or_block_other_work() -> Result<(), CompositionError> {
    let app = App::new()
        .with(Port(80))
        .with(provide(|_: &String| 1_u32))
        .with(provide(|_: &u32| String::new()));
    let read = app.bind(|p: &Port| p.0)?;
    assert_eq!(read.dependencies().len(), 1);
    assert_eq!(read.run(), 80);
    Ok(())
}

#[test]
fn only_running_a_checked_call_opens_the_socket() -> Result<(), Box<dyn std::error::Error>> {
    let opens = Arc::new(AtomicUsize::new(0));
    let attempts = opens.clone();
    let app = App::new()
        .with(provide(move || {
            attempts.fetch_add(1, Ordering::Relaxed);
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        }))
        .with(provide(|socket: &io::Result<TcpListener>| {
            socket.as_ref().unwrap().local_addr().unwrap()
        }));
    let read = |addr: &std::net::SocketAddr| *addr;
    let rejected = app.bind(|_: &std::net::SocketAddr, _: &Port| ());
    assert!(matches!(
        rejected,
        Err(CompositionError::MissingDependency { .. })
    ));
    assert_eq!(app.structure().len(), 2);
    let unused = app.bind(read)?;
    assert_eq!(unused.dependencies().len(), 2);
    drop(unused);
    assert_eq!(opens.load(Ordering::Relaxed), 0);
    let addr = app.bind(read)?.run();
    assert!(addr.ip().is_loopback());
    assert_ne!(addr.port(), 0);
    assert_eq!(opens.load(Ordering::Relaxed), 1);
    let _rebound = TcpListener::bind(addr)?;
    Ok(())
}

#[test]
fn a_third_party_can_connect_independent_inputs_in_either_order() -> Result<(), CompositionError> {
    let network = || Module::new().with(Ipv4Addr::LOCALHOST);
    let server = || Module::new().with(Port(8080));
    let integration = || Module::new().with(provide(address));

    for app in [
        App::new()
            .with(integration())
            .with(network())
            .with(server()),
        App::new()
            .with(server())
            .with(network())
            .with(integration()),
        App::new()
            .with(network())
            .with(Module::new().with(server()).with(integration())),
    ] {
        let call = app.bind(url)?;
        let inputs = call.dependencies();
        assert_eq!(inputs.len(), 4);
        let endpoint = &inputs[0];
        assert_eq!(endpoint.consumer, type_name_of_val(&url));
        assert_eq!(endpoint.input, type_name::<SocketAddrV4>());
        let owner = endpoint.installation.as_ref().unwrap();
        assert!(ptr::eq(owner.scope(), &app));
        assert_eq!(owner.origin().file(), file!());
        assert_eq!(inputs[2].consumer, type_name::<SocketAddrV4>());
        assert_eq!(inputs[2].input, type_name::<Port>());
        assert!(!inputs[2].optional);
        assert_eq!(
            inputs[2]
                .installation
                .as_ref()
                .unwrap()
                .value::<Port>()
                .unwrap()
                .0,
            8080
        );
        assert!(inputs[3].optional && inputs[3].installation.is_none());
        assert_eq!(call.run(), "http://127.0.0.1:8080");
        assert!(app.get::<SocketAddrV4>().is_err());
    }
    Ok(())
}

#[test]
fn the_missing_input_is_explained_without_disabling_other_consumers() -> Result<(), CompositionError>
{
    let app = App::new().with(provide(address)).with(Ipv4Addr::LOCALHOST);
    let Err(CompositionError::MissingDependency { path }) = app.bind(url) else {
        panic!("the URL still needs a port");
    };
    assert_eq!(
        path,
        [
            type_name_of_val(&url),
            type_name::<SocketAddrV4>(),
            type_name::<Port>()
        ]
    );
    assert_eq!(
        app.bind(|host: &Ipv4Addr| host.to_string())?.run(),
        "127.0.0.1"
    );

    let app = app.with(Port(8443)).with(Scheme("https"));
    assert_eq!(app.bind(url)?.run(), "https://127.0.0.1:8443");
    Ok(())
}

#[test]
fn optional_means_absent_only() -> Result<(), CompositionError> {
    let endpoint = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 443);
    let broken = App::new()
        .with(endpoint)
        .with(provide(|_: &Port| Scheme("https")));
    assert!(matches!(
        broken.bind(url),
        Err(CompositionError::MissingDependency { .. })
    ));

    let ambiguous = App::new()
        .with(endpoint)
        .with_named("public", Scheme("https"))?
        .with_named("local", provide(|| Scheme("http")))?;
    let Err(err @ CompositionError::AmbiguousDependency { .. }) = ambiguous.bind(url) else {
        panic!("neither candidate may win implicitly");
    };
    let reason = err.to_string();
    assert!(reason.contains("public") && reason.contains("local") && reason.contains(file!()));
    Ok(())
}

#[test]
fn a_cycle_reports_the_closed_loop_excluding_the_request_prefix() {
    struct A;
    struct B;
    struct C;
    struct Report;
    let app = App::new()
        .with(provide(|_: &A| Report))
        .with(provide(|_: &B| A))
        .with(provide(|_: Option<&C>| B))
        .with(provide(|_: &A| C));
    let Err(CompositionError::DependencyCycle { path }) = app.bind(|_: &Report| ()) else {
        panic!("a present optional also participates in cycle detection");
    };
    assert_eq!(
        path,
        [
            type_name::<A>(),
            type_name::<B>(),
            type_name::<C>(),
            type_name::<A>()
        ]
    );
    let direct = App::new().with(provide(|_: &A| A));
    assert!(
        matches!(direct.bind(|_: &A| ()), Err(CompositionError::DependencyCycle { path })
        if path == [type_name::<A>(), type_name::<A>()])
    );
}

#[test]
fn a_shared_provider_runs_once_per_invocation_even_with_repeated_arguments()
-> Result<(), CompositionError> {
    struct Batch(usize);
    struct First(usize);
    struct Last(usize);
    let calls = Arc::new(AtomicUsize::new(0));
    let sequence = calls.clone();
    let app = App::new()
        .with(provide(move || {
            Batch(sequence.fetch_add(1, Ordering::Relaxed))
        }))
        .with(provide(|b: &Batch| First(b.0 * 10)))
        .with(provide(|b: &Batch| Last(b.0 * 10 + 9)));
    let summarize = app.bind(|a: &First, b: &Last, x: &Batch, y: &Batch| {
        assert!(ptr::eq(x, y));
        a.0..=b.0
    })?;
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    assert_eq!(summarize.run(), 0..=9);
    assert_eq!(summarize.run(), 10..=19);
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    Ok(())
}
