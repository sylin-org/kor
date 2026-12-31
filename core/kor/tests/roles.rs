#![forbid(unsafe_code)]

use std::error::Error;
use std::pin::{Pin, pin};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Barrier};
use std::task::{Context, Poll, Waker};

use kor::{App, CompositionError, Lifecycle, ModuleDescriptor, Scope, Status};

trait Record: Send + Sync {
    fn record(&self) -> Pin<Box<dyn Future<Output = usize> + Send + '_>>;
}

trait Total: Send + Sync {
    fn total(&self) -> usize;
}

#[derive(Default)]
struct Counts {
    made: AtomicUsize,
    installed: AtomicUsize,
    observed: AtomicUsize,
    stopped: AtomicUsize,
}

#[derive(Clone, Default)]
struct Audit(Arc<Counts>);

mod counter {
    use super::*;

    pub const DESCRIPTION: ModuleDescriptor = ModuleDescriptor {
        name: Some("Counter"),
        ..ModuleDescriptor::EMPTY
    };

    struct Counter {
        calls: AtomicUsize,
        audit: Arc<Audit>,
    }

    impl Counter {
        fn new() -> Self {
            let audit = Scope::get::<Audit>().unwrap();
            audit.0.made.fetch_add(1, SeqCst);
            Self {
                calls: AtomicUsize::new(0),
                audit,
            }
        }
    }

    impl Lifecycle for Counter {
        fn installed(&self, scope: Scope) {
            assert_eq!(Scope::current().unwrap().path(), scope.path());
            self.audit.0.installed.fetch_add(1, SeqCst);
        }

        fn status(&self) -> Status {
            self.audit.0.observed.fetch_add(1, SeqCst);
            Status::default()
        }

        async fn shutdown(&self) {
            assert!(Scope::current().unwrap().is_closed());
            self.audit.0.stopped.fetch_add(1, SeqCst);
        }
    }

    impl std::fmt::Display for Counter {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "{}", self.total())
        }
    }

    kor::module! {
        descriptor = DESCRIPTION;
        managed Counter::new();

        impl Record for Counter {
            fn record(&self) -> Pin<Box<dyn Future<Output = usize> + Send + '_>> {
                let mut first = true;
                Box::pin(std::future::poll_fn(move |cx| {
                    if std::mem::take(&mut first) {
                        cx.waker().wake_by_ref();
                        return Poll::Pending;
                    }
                    Poll::Ready(self.calls.fetch_add(1, SeqCst) + 1)
                }))
            }
        }

        impl Total for Counter {
            fn total(&self) -> usize { self.calls.load(SeqCst) }
        }
    }
}

fn total(counter: &Arc<dyn Total>) -> usize {
    counter.total()
}

fn finish<F: Future>(task: F) -> F::Output {
    let mut task = pin!(task);
    let mut cx = Context::from_waker(Waker::noop());
    match task.as_mut().poll(&mut cx) {
        Poll::Ready(result) => result,
        Poll::Pending => panic!("expected immediate completion"),
    }
}

#[test]
fn inspection_and_binding_are_idle_until_an_operation_uses_a_role() -> Result<(), Box<dyn Error>> {
    let audit = Audit::default();
    let contribution = counter::module().context(audit.clone());
    assert_eq!(contribution.descriptor(), counter::DESCRIPTION);
    let builder = App::builder().with(contribution);
    assert!(matches!(
        builder.bind(total),
        Err(CompositionError::NeedsHost { .. })
    ));
    let mut app = builder.build()?;
    app.start()?;
    assert_eq!(app.modules().len(), 1);
    let bound = app.bind(total)?;
    assert!(
        app.of::<Arc<dyn std::fmt::Display + Send + Sync>>()
            .providers()
            .is_empty()
    );
    let _ = app.capabilities();
    assert_eq!(audit.0.made.load(SeqCst), 0);

    let caller = Audit::default();
    let operation = app
        .scope(async {
            let counter = app.role::<dyn Record>()?;
            Ok::<_, kor::RunError>(counter.record().await)
        })
        .with(caller.clone());
    {
        let mut task = pin!(operation);
        let mut cx = Context::from_waker(Waker::noop());
        assert!(task.as_mut().poll(&mut cx).is_pending());
        assert_eq!(bound.run(), 0);
        assert!(matches!(
            task.as_mut().poll(&mut cx),
            Poll::Ready(Ok(Ok(1)))
        ));
    }
    assert_eq!(bound.run(), 1);
    drop(bound);
    assert_eq!(caller.0.made.load(SeqCst), 0);
    assert_eq!(audit.0.made.load(SeqCst), 1);
    assert_eq!(audit.0.installed.load(SeqCst), 1);
    let _ = app.modules();
    assert_eq!(audit.0.observed.load(SeqCst), 0);
    let _ = app.capabilities();
    assert_eq!(audit.0.observed.load(SeqCst), 1);
    finish(app.shutdown());
    finish(app.shutdown());
    assert!(app.role::<dyn Record>().is_err());
    assert_eq!(audit.0.stopped.load(SeqCst), 1);
    Ok(())
}

#[test]
fn nested_copies_and_a_second_host_own_independent_state() -> Result<(), Box<dyn Error>> {
    let audit = Audit::default();
    let mut app = App::builder()
        .context(audit.clone())
        .with(counter::module().with(counter::module()))
        .build()?;
    let mut other = App::builder()
        .context(audit.clone())
        .with(counter::module())
        .build()?;
    let all =
        app.run(|items: Vec<&Arc<dyn Total>>| items.into_iter().cloned().collect::<Vec<_>>())?;
    assert_eq!(app.modules().len(), 2);
    assert_eq!(all.len(), 2);
    assert!(!Arc::ptr_eq(&all[0], &all[1]));
    assert!(app.run(total).is_err());
    assert_eq!(audit.0.made.load(SeqCst), 2);
    finish(other.shutdown());
    assert_eq!(audit.0.stopped.load(SeqCst), 0);
    finish(app.shutdown());
    assert_eq!(audit.0.stopped.load(SeqCst), 2);
    Ok(())
}

#[test]
fn concurrent_first_calls_share_exactly_one_owner() -> Result<(), Box<dyn Error>> {
    let audit = Audit::default();
    let mut app = App::builder()
        .context(audit.clone())
        .with(counter::module())
        .build()?;
    let start = Barrier::new(2);
    std::thread::scope(|s| {
        s.spawn(|| {
            start.wait();
            app.run(|_: &Arc<dyn Record>| ()).unwrap();
        });
        start.wait();
        assert_eq!(app.run(total).unwrap(), 0);
    });
    assert_eq!(audit.0.made.load(SeqCst), 1);
    assert_eq!(audit.0.installed.load(SeqCst), 1);
    finish(app.shutdown());
    assert_eq!(audit.0.stopped.load(SeqCst), 1);
    Ok(())
}

#[test]
fn an_explanation_links_roles_to_each_actual_instance_without_constructing_it()
-> Result<(), Box<dyn Error>> {
    let audit = Audit::default();
    let mut app = App::builder()
        .context(audit.clone())
        .with_named(
            "outside",
            counter::module().with_named("inside", counter::module())?,
        )?
        .select::<Arc<dyn Total>>("outside/inside")
        .require::<Arc<dyn Total>>()
        .build()?;
    let report = app.explain();
    let outer = report.why("outside")?.provider.id;
    let inner = report.why("outside/inside")?.provider.id;
    let mut owners = Vec::new();
    for module in [outer, inner] {
        let projections: Vec<_> = report
            .providers()
            .iter()
            .filter(|p| p.module == module && p.opaque)
            .collect();
        assert_eq!(projections.len(), 2);
        let owner = projections[0].owner.unwrap();
        assert_eq!(projections[1].owner, Some(owner));
        assert_eq!(report.providers()[owner].module, module);
        assert_eq!(projections[0].resource.unwrap().phase, kor::Phase::Idle);
        owners.push(owner);
    }
    assert_ne!(owners[0], owners[1]);
    assert!(report.dependents(owners[0]).unwrap().is_empty());
    assert!(report.dependents(owners[1]).unwrap()[0].blocked);
    assert_eq!(audit.0.made.load(SeqCst), 0);
    let held = app.role::<dyn Total>()?;
    let active = app.explain();
    assert_eq!(
        active.providers()[owners[1]].resource.unwrap().last_change,
        Some(kor::ResourceChange::Initialized)
    );
    assert_eq!(
        active.providers()[owners[0]].resource.unwrap().phase,
        kor::Phase::Idle
    );
    assert_eq!(audit.0.observed.load(SeqCst), 0);
    finish(app.shutdown());
    assert_eq!(
        app.explain().providers()[owners[1]].resource.unwrap().phase,
        kor::Phase::Closed
    );
    assert_eq!(held.total(), 0);
    Ok(())
}
