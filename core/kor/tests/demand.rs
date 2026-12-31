#![forbid(unsafe_code)]

use std::fs::File;
use std::io::{self, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{self, Receiver, Sender};

use kor::{App, CompositionError, LinqSource, Module, Readiness, RunError, acquire, provide};

type Events = Sender<&'static str>;

struct Input(File, Events);
struct Text(String, Events);

impl Drop for Input {
    fn drop(&mut self) {
        let _ = self.1.send("release input");
    }
}
impl Drop for Text {
    fn drop(&mut self) {
        let _ = self.1.send("release text");
    }
}

fn open(events: &Events) -> io::Result<Input> {
    let file = File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))?;
    events.send("open").unwrap();
    Ok(Input(file, events.clone()))
}

fn read(input: &Input) -> io::Result<Text> {
    let mut contents = String::new();
    (&input.0).read_to_string(&mut contents)?;
    input.1.send("read").unwrap();
    Ok(Text(contents, input.1.clone()))
}

fn manifest() -> (kor::AppBuilder, Receiver<&'static str>) {
    let (tx, rx) = mpsc::channel();
    (
        App::new().with(tx).with(acquire(open)).with(acquire(read)),
        rx,
    )
}

#[test]
fn completion_consumer_error_and_unwind_release_in_reverse_order() -> Result<(), RunError> {
    let (app, events) = manifest();
    let plan = app.build()?;
    assert!(events.try_recv().is_err());
    let result = plan.run(|text: &Text| {
        text.1.send("consume").unwrap();
        text.0.starts_with("[package]")
    })?;
    assert!(result);
    assert_eq!(
        events.try_iter().collect::<Vec<_>>(),
        ["open", "read", "consume", "release text", "release input"]
    );
    let parse = plan.run(|text: &Text| text.0.parse::<u32>())?;
    assert!(parse.is_err());
    assert_eq!(
        events.try_iter().collect::<Vec<_>>(),
        ["open", "read", "release text", "release input"]
    );
    let panic = catch_unwind(AssertUnwindSafe(|| {
        plan.run(|_: &Text| -> () { panic!("consumer stopped") })
    }));
    assert!(panic.is_err());
    assert_eq!(
        events.try_iter().collect::<Vec<_>>(),
        ["open", "read", "release text", "release input"]
    );
    Ok(())
}

#[test]
fn startup_roots_share_their_prerequisites_and_leave_other_work_idle()
-> Result<(), Box<dyn std::error::Error>> {
    struct Length(usize);
    let (app, events) = manifest();
    let index = Module::new()
        .with(provide(|text: &Text| Length(text.0.len())))
        .on_start::<Length>();
    let mut plan = app
        .with(index)
        .with(Module::new().on_start::<Text>())
        .with(provide(|_: &Text| -> u64 { panic!("unrequested work") }))
        .require::<u64>()
        .build()?;
    let before = plan.capabilities();
    assert_eq!(before.query(|c| c.startup).count()?, 2);
    assert_eq!(before.query(|c| c.retained).count()?, 0);
    plan.start()?;
    let during = plan.capabilities();
    assert_eq!(
        during
            .query(|c| c.retained && c.readiness == Readiness::Unknown)
            .count()?,
        3
    );
    assert_eq!(during.query(|c| c.retained && !c.startup).count()?, 1);
    assert!(plan.run(|s: &Text, n: &Length| s.0.len() == n.0)?);
    assert_eq!(
        plan.app().bind(|s: &Text| s.0.len())?.run(),
        include_str!("../Cargo.toml").len()
    );
    assert_eq!(events.try_iter().collect::<Vec<_>>(), ["open", "read"]);
    drop(plan);
    assert_eq!(
        events.try_iter().collect::<Vec<_>>(),
        ["release text", "release input"]
    );
    assert_eq!(before.query(|c| c.retained).count()?, 0);
    Ok(())
}

#[test]
fn deferred_acquisition_checks_the_call_before_any_effect() -> Result<(), Box<dyn std::error::Error>>
{
    let (events, trace) = mpsc::channel::<&'static str>();
    let app = || {
        App::new()
            .with(events.clone())
            .with_named("source", acquire(open))
    };
    assert!(app()?.defer::<Input>().on_start::<Input>().build().is_err());
    let plan = app()?.with(acquire(read)).defer::<Input>().build()?;
    assert!(matches!(
        plan.run(|_: &Text| ()),
        Err(RunError::Composition(CompositionError::Unresolved { .. }))
    ));
    assert!(
        plan.select::<Input>("source")?
            .run(|_: &Text, _: &u8| ())
            .is_err()
    );
    assert!(trace.try_recv().is_err());
    assert!(
        plan.select::<Input>("source")?
            .run(|t: &Text| !t.0.is_empty())?
    );
    assert_eq!(
        trace.try_iter().collect::<Vec<_>>(),
        ["open", "read", "release text", "release input"]
    );
    Ok(())
}

#[test]
fn a_failed_start_releases_earlier_roots_before_returning() -> Result<(), RunError> {
    let (app, events) = manifest();
    let mut plan = app
        .on_start::<Text>()
        .with(acquire(|| {
            File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml/invalid"))
        }))
        .on_start::<File>()
        .build()?;
    for _ in 0..2 {
        assert!(matches!(plan.start(), Err(RunError::Acquisition { .. })));
        assert_eq!(
            events.try_iter().collect::<Vec<_>>(),
            ["open", "read", "release text", "release input"]
        );
        assert!(plan.capabilities().iter().all(|c| !c.retained));
    }
    Ok(())
}
