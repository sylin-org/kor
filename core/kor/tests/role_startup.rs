#![forbid(unsafe_code)]

use kor::{App, Lifecycle, RunError, acquire, managed_by};
use std::sync::{Arc, Mutex, mpsc};
use std::task::{Context, Waker};

type Test = Result<(), Box<dyn std::error::Error>>;
type Journal = Arc<Mutex<Vec<&'static str>>>;

#[derive(Default)]
struct Pool(Journal);

impl Lifecycle for Pool {
    async fn shutdown(&self) {
        self.0.lock().unwrap().push("pool closed");
    }
}

trait Queries: Send + Sync {
    fn journal(&self) -> Journal;
}

struct Client(Journal);

fn open(pool: &Pool) -> Client {
    pool.0.lock().unwrap().push("client opened");
    Client(pool.0.clone())
}

impl Lifecycle for Client {
    async fn shutdown(&self) {
        self.0.lock().unwrap().push("client closed");
    }
}

kor::module! {
    managed from open;
    impl Queries for Client {
        fn journal(&self) -> Journal { self.0.clone() }
    }
}

fn check_shutdown(app: &mut App, journal: &Journal) {
    assert!(
        std::pin::pin!(app.shutdown())
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_ready()
    );
    assert_eq!(
        *journal.lock().unwrap(),
        ["client opened", "client closed", "pool closed"]
    );
}

#[test]
fn a_failed_start_does_not_pin_the_discarded_pool_on_retry() -> Test {
    let (send, ready) = mpsc::channel();
    let ready = Mutex::new(ready);
    let mut app = App::builder()
        .with(module())
        .with(managed_by(Pool::default))
        .on_start::<Arc<dyn Queries>>()
        .with(acquire(move |_: &Arc<dyn Queries>| {
            ready.lock().unwrap().try_recv()
        }))
        .on_start::<()>()
        .build()?;

    assert!(matches!(app.start(), Err(RunError::Acquisition { .. })));
    send.send(())?;
    app.start()?;
    let current = app.run(|pool: &Pool| pool.0.clone())?;
    assert!(Arc::ptr_eq(&current, &app.role::<dyn Queries>()?.journal()));
    check_shutdown(&mut app, &current);
    Ok(())
}

#[test]
fn a_lazy_role_installed_first_closes_before_its_startup_pool() -> Test {
    let mut app = App::builder()
        .with(module())
        .with(managed_by(Pool::default))
        .build()?;
    app.start()?;
    let journal = app.run(|pool: &Pool| pool.0.clone())?;
    assert!(journal.lock().unwrap().is_empty());
    assert!(Arc::ptr_eq(&journal, &app.role::<dyn Queries>()?.journal()));
    check_shutdown(&mut app, &journal);
    Ok(())
}
