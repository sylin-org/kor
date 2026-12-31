#![forbid(unsafe_code)]

use kor::{App, CompositionError, RunError, Scope, Setting, acquire, provide};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Barrier, Mutex, mpsc};
use std::task::{Context, Poll, Waker};

type Test = Result<(), Box<dyn std::error::Error>>;
struct Region(u32);
struct Rate(u32);
struct Fee(u32);
const RATE: Setting<Rate> = Setting::parse("tax.rate", Rate(1), |s| s.parse().ok().map(Rate));

trait Estimate: Send + Sync {
    fn total(&self) -> u32;
}

struct Quote(u32);

impl Quote {
    fn new(rate: &Rate, fees: Vec<&Fee>) -> Self {
        Self(rate.0 + fees.iter().map(|fee| fee.0).sum::<u32>())
    }
}

kor::module! {
    from Quote::new;
    impl Estimate for Quote {
        fn total(&self) -> u32 { self.0 }
    }
}

fn total(quote: &Arc<dyn Estimate>) -> u32 {
    quote.total()
}

#[test]
fn even_a_dormant_owner_needs_fixed_inputs() -> Test {
    let app = || App::builder().with(module()).with(Fee(1));
    assert!(matches!(
        app().build(),
        Err(CompositionError::MissingDependency { .. })
    ));
    assert!(matches!(
        app()
            .with_named("base", RATE.offer())?
            .defer::<Rate>()
            .build(),
        Err(CompositionError::Unresolved { .. })
    ));
    assert!(matches!(
        app().with(provide(|_: &Arc<dyn Estimate>| Rate(1))).build(),
        Err(CompositionError::DependencyCycle { .. })
    ));
    Ok(())
}

#[test]
fn a_setting_is_one_input_of_the_owner_and_its_loss_reaches_the_role() -> Test {
    let app = App::builder()
        .with_named("base", RATE.offer())?
        .pin(RATE, Rate(10))
        .with(module())
        .with(Fee(2))
        .with(Fee(3))
        .require::<Arc<dyn Estimate>>()
        .build()?;
    let report = app.explain();
    let base = report.why("base")?;
    assert_eq!(base.provider.setting_key.as_deref(), Some("tax.rate"));
    let inputs = app.of::<Rate>().consumers();
    assert_eq!(inputs.len(), 1);
    let owner = inputs[0].output.unwrap();
    assert_eq!(inputs[0].providers, [base.provider.id.unwrap()]);
    let role = app.of::<Arc<dyn Estimate>>().providers()[0].id.unwrap();
    assert_eq!(report.providers()[role].owner, Some(owner));
    assert_eq!(app.edges().len(), 3);
    assert!(
        report
            .without("base")?
            .iter()
            .any(|impact| impact.blocked && impact.affected == [role])
    );
    let removed = app.if_removed("base")?;
    assert!(!removed.missing().is_empty());
    assert!(removed.affected().iter().any(|row| row.id == Some(role)));
    assert_eq!(app.run(total)?, 15);
    Ok(())
}

#[test]
fn a_caller_and_a_constructor_can_use_the_same_factory_in_either_order() -> Test {
    for caller_first in [true, false] {
        let app = App::builder()
            .with(module().context(Region(1)))
            .with(Fee(2))
            .with(provide(|| Rate(Scope::get::<Region>().unwrap().0)))
            .build()?;
        let operation = app
            .scope(async {
                if caller_first {
                    app.run(|r: &Rate, q: &Arc<dyn Estimate>| (r.0, q.total()))
                } else {
                    app.run(|q: &Arc<dyn Estimate>, r: &Rate| (r.0, q.total()))
                }
            })
            .with(Region(9));
        let Poll::Ready(result) =
            std::pin::pin!(operation).poll(&mut Context::from_waker(Waker::noop()))
        else {
            panic!("unexpected wait")
        };
        assert_eq!(result??, (9, 3));
    }
    Ok(())
}

#[test]
fn a_shared_startup_input_belongs_to_the_host_in_either_order() -> Test {
    for role_first in [true, false] {
        let host = App::builder()
            .context(Region(5))
            .with(module().context(Region(1)))
            .with(Fee(2))
            .with(provide(|| Rate(Scope::get::<Region>().unwrap().0)));
        let mut app = if role_first {
            host.on_start::<Arc<dyn Estimate>>().on_start::<Rate>()
        } else {
            host.on_start::<Rate>().on_start::<Arc<dyn Estimate>>()
        }
        .build()?;
        app.start()?;
        assert_eq!(app.run(|r: &Rate| r.0)?, 5);
        assert_eq!(app.run(total)?, 7);
    }
    Ok(())
}

#[test]
fn racing_bound_and_direct_calls_prepare_the_inputs_once() -> Test {
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let app = App::builder()
        .with(module())
        .with(Fee(2))
        .with_named(
            "base",
            provide(move || Rate(count.fetch_add(1, SeqCst) as u32)),
        )?
        .build()?;
    let bound = app.bind(|q: &Arc<dyn Estimate>| {
        assert_eq!(app.explain().why("base").unwrap().active_inputs, 0);
        q.total()
    })?;
    assert_eq!(calls.load(SeqCst), 0);
    let start = Barrier::new(2);
    std::thread::scope(|s| {
        let direct = s.spawn(|| {
            start.wait();
            app.role::<dyn Estimate>().unwrap().total()
        });
        start.wait();
        assert_eq!(bound.run(), 2);
        assert_eq!(direct.join().unwrap(), 2);
    });
    assert_eq!(bound.run(), 2);
    assert_eq!(calls.load(SeqCst), 1);
    Ok(())
}

#[test]
fn a_failed_acquisition_can_retry_and_a_cached_role_needs_no_second_message() -> Test {
    let (send, receive) = mpsc::channel();
    let receive = Mutex::new(receive);
    let app = App::builder()
        .with(module())
        .with(Fee(1))
        .with(acquire(move || receive.lock().unwrap().try_recv()))
        .build()?;
    assert!(matches!(
        app.bind(total),
        Err(CompositionError::RequiresAcquisition { .. })
    ));
    assert!(matches!(app.run(total), Err(RunError::Acquisition { .. })));
    send.send(Rate(10))?;
    assert_eq!(app.run(total)?, 11);
    assert_eq!(app.role::<dyn Estimate>()?.total(), 11);
    Ok(())
}

mod expression {
    use super::*;
    struct Constant(u32);
    kor::module! {
        { Constant(7) };
        impl Estimate for Constant {
            fn total(&self) -> u32 { self.0 }
        }
    }
}

#[test]
fn expressions_remain_valid_without_a_descriptor() -> Test {
    let app = App::builder().with(expression::module()).build()?;
    assert_eq!(app.run(total)?, 7);
    Ok(())
}
