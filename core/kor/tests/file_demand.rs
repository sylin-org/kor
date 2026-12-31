#![forbid(unsafe_code)]

use std::error::Error;
use std::fs::{self, File, TryLockError};
use std::io::{self, Read, Seek};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use kor::{
    App, CompositionError, Demand, LinqSource, Module, Readiness, RunError, acquire, provide,
};

struct Input {
    dir: PathBuf,
    attempts: AtomicUsize,
    releases: AtomicUsize,
}

impl Input {
    fn new(case: &str) -> io::Result<Arc<Self>> {
        let target = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
        fs::create_dir_all(&target)?;
        let dir = target.join(format!("file-demand-{case}-{}", std::process::id()));
        fs::create_dir(&dir)?;
        Ok(Arc::new(Self {
            dir,
            attempts: AtomicUsize::new(0),
            releases: AtomicUsize::new(0),
        }))
    }

    fn app(self: &Arc<Self>) -> kor::AppBuilder {
        App::new().with(self.clone()).with(acquire(open))
    }

    fn open(&self) -> io::Result<File> {
        File::options()
            .read(true)
            .write(true)
            .open(self.dir.join("data"))
    }

    // A separate open tests the operating system lock independently of Drop counts.
    fn assert_held(&self) -> io::Result<()> {
        assert!(matches!(
            self.open()?.try_lock(),
            Err(TryLockError::WouldBlock)
        ));
        Ok(())
    }

    fn assert_released(&self, count: usize) -> io::Result<()> {
        assert_eq!(self.attempts.load(Relaxed), count);
        assert_eq!(self.releases.load(Relaxed), count);
        self.open()?.try_lock()?;
        Ok(())
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.dir.join("data"));
        let _ = fs::remove_dir(&self.dir);
    }
}

struct Locked(File, Arc<Input>);

impl Drop for Locked {
    fn drop(&mut self) {
        self.1.releases.fetch_add(1, Relaxed);
    }
}

fn open(input: &Arc<Input>) -> io::Result<Locked> {
    input.attempts.fetch_add(1, Relaxed);
    let file = input.open()?;
    file.try_lock()?;
    Ok(Locked(file, input.clone()))
}

fn read(locked: &Locked) -> io::Result<String> {
    locked.1.assert_held()?;
    let mut file = &locked.0;
    file.rewind()?;
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    Ok(text)
}

#[test]
fn validation_and_inspection_never_open_a_missing_file() -> Result<(), Box<dyn Error>> {
    let input = Input::new("dormant")?;
    let mut plan = input.app().require::<Locked>().build()?;
    assert!(plan.capabilities().iter().any(|c| c.required));
    plan.start()?;
    drop(plan);
    let unstarted = input.app().on_start::<Locked>().build()?;
    drop(unstarted);
    assert_eq!(input.attempts.load(Relaxed), 0);
    assert!(!input.dir.join("data").exists());
    Ok(())
}

#[test]
fn each_call_reopens_the_file_and_releases_it_before_returning() -> Result<(), Box<dyn Error>> {
    let input = Input::new("call")?;
    let plan = input.app().on_start::<Locked>().build()?;
    assert!(matches!(
        plan.bind(read),
        Err(CompositionError::RequiresAcquisition { .. })
    ));
    assert!(matches!(
        plan.run(|_: &Locked, _: &u64| ()),
        Err(RunError::Composition(_))
    ));
    assert_eq!(input.attempts.load(Relaxed), 0);
    for (i, text) in ["first", "second"].into_iter().enumerate() {
        fs::write(input.dir.join("data"), text)?;
        assert_eq!(plan.run(read)??, text);
        input.assert_released(i + 1)?;
    }
    Ok(())
}

#[test]
fn startup_owns_one_lock_across_calls_until_drop() -> Result<(), Box<dyn Error>> {
    let input = Input::new("startup")?;
    fs::write(input.dir.join("data"), "start")?;
    let mut plan = input.app().on_start::<Locked>().build()?;
    let facts = plan.capabilities();
    assert_eq!(facts.query(|c| c.startup && !c.retained).count()?, 1);
    assert_eq!(input.attempts.load(Relaxed), 0);
    for _ in 0..2 {
        plan.start()?;
        input.assert_held()?;
        assert_eq!(plan.run(read)??, "start");
        assert_eq!(plan.bind(read)?.run()?, "start");
        assert_eq!(
            plan.capabilities()
                .query(|c| c.retained && c.readiness == Readiness::Unknown)
                .count()?,
            1
        );
        input.assert_held()?;
        assert_eq!(input.attempts.load(Relaxed), 1);
        assert_eq!(input.releases.load(Relaxed), 0);
    }
    drop(plan);
    input.assert_released(1)?;
    drop(facts);
    Ok(())
}

fn missing(first: &Locked) -> io::Result<File> {
    first.1.assert_held()?;
    File::open(first.1.dir.join("absent"))
}

fn forbidden(_: &File) {
    panic!("a failed acquisition must skip its consumer");
}

#[test]
fn a_failed_second_open_unwinds_the_first_for_calls_and_startup() -> Result<(), Box<dyn Error>> {
    let input = Input::new("failure")?;
    fs::write(input.dir.join("data"), "first")?;
    let app = || input.app().with(acquire(missing));
    let call = app().build()?;
    let mut startup = app().with(provide(forbidden)).on_start::<()>().build()?;
    let check = |error: RunError, expected| {
        let RunError::Acquisition { source, demand, .. } = error else {
            panic!("expected an acquisition error");
        };
        assert_eq!(demand, expected);
        assert_eq!(
            source.downcast_ref::<io::Error>().unwrap().kind(),
            io::ErrorKind::NotFound
        );
    };
    check(call.run(forbidden).unwrap_err(), Demand::Call);
    input.assert_released(1)?;
    check(startup.start().unwrap_err(), Demand::Startup);
    assert!(startup.capabilities().iter().all(|c| !c.retained));
    input.assert_released(2)?;
    drop((call, startup));
    input.assert_released(2)?;
    Ok(())
}

#[test]
fn a_failed_start_can_retry_the_same_choice_without_rerouting() -> Result<(), Box<dyn Error>> {
    let selected = Input::new("selected")?;
    let other = Input::new("other")?;
    fs::write(other.dir.join("data"), "standby")?;
    let storage =
        |input: Arc<Input>| Module::new().with_named("file", acquire(move || open(&input)));
    let mut plan = App::new()
        .with(Module::new().on_start::<Locked>())
        .with_named("primary", storage(selected.clone())?)?
        .with_named("backup", storage(other.clone())?)?
        .select::<Locked>("primary")
        .build()?;
    let error = plan.start().unwrap_err();
    assert!(error.to_string().contains("primary"));
    assert_eq!(
        error
            .source()
            .unwrap()
            .downcast_ref::<io::Error>()
            .unwrap()
            .kind(),
        io::ErrorKind::NotFound
    );
    let RunError::Acquisition {
        demand,
        input,
        name,
        branch,
        origin,
        path,
        ..
    } = error
    else {
        panic!("expected an acquisition error")
    };
    assert_eq!(demand, Demand::Startup);
    assert_eq!(input, std::any::type_name::<Locked>());
    assert_eq!(name.as_deref(), Some("file"));
    assert_eq!(branch.as_deref(), Some("primary"));
    let facts = plan.capabilities();
    let root = facts.iter().find(|c| c.startup).unwrap();
    assert_eq!(root.path.as_ref(), Some(&path));
    assert_eq!(root.origin, origin.to_string());
    assert!(!root.retained);
    assert_eq!(selected.attempts.load(Relaxed), 1);
    fs::write(selected.dir.join("data"), "restored")?;
    plan.start()?;
    assert_eq!(plan.run(read)??, "restored");
    drop(plan);
    assert_eq!(selected.attempts.load(Relaxed), 2);
    assert_eq!(selected.releases.load(Relaxed), 1);
    assert_eq!(other.attempts.load(Relaxed), 0);
    Ok(())
}

#[test]
fn a_held_input_survives_failure_of_a_call_and_another_host() -> Result<(), Box<dyn Error>> {
    let input = Input::new("isolation")?;
    fs::write(input.dir.join("data"), "usable")?;
    let app = || {
        input
            .app()
            .on_start::<Locked>()
            .with(acquire(missing))
            .build()
    };
    let mut first = app()?;
    let mut second = app()?;
    first.start()?;
    assert!(first.run(forbidden).is_err());
    assert!(second.start().is_err());
    assert_eq!(first.run(read)??, "usable");
    drop(first);
    second.start()?;
    assert_eq!(second.run(read)??, "usable");
    drop(second);
    assert_eq!(input.attempts.load(Relaxed), 3);
    assert_eq!(input.releases.load(Relaxed), 2);
    input.open()?.try_lock()?;
    Ok(())
}
