#![forbid(unsafe_code)]

use kor::explain::{Selection, SettingOrigin};
use kor::{
    App, AppBuilder, CompositionError, Lifecycle, LinqSource, Module, Scope, Setting, acquire,
    managed, provide,
};
use std::net::{Ipv4Addr, TcpListener};
use std::sync::mpsc::{self, Sender};

type Test = Result<(), Box<dyn std::error::Error>>;

struct Development;
struct AllowLocal;
struct DurableQueue;
struct Destination(String);
struct Dispatch(String);
const WORKER: Setting<u16> = Setting::new("queue.worker", 1);

// A contributor supplies alternatives. Only the host opts into either one.
fn routes(reverse: bool) -> Result<Module, CompositionError> {
    let preview = provide(|_: &Development| Destination("preview".into()));
    let local = provide(|_: &AllowLocal, id: &u16| Destination(format!("worker-{id}")));
    let mut choices = [("preview", preview), ("local", local)];
    if reverse {
        choices.reverse();
    }
    let mut module = Module::new().with_named("worker", WORKER.offer())?;
    for (name, route) in choices {
        module = module.with_named(name, route)?;
    }
    Ok(module
        .select::<Destination>("local")
        .with(provide(|to: &Destination| Dispatch(to.0.clone()))))
}

struct Listener(Sender<()>);
impl Lifecycle for Listener {
    fn installed(&self, _: Scope) {
        self.0.send(()).unwrap();
    }
}

fn host(installed: Sender<()>, reverse: bool) -> Result<AppBuilder, CompositionError> {
    Ok(App::builder()
        .with(managed(Listener(installed)))
        .with_named("queue", routes(reverse)?)?
        .require::<Dispatch>())
}

#[test]
fn opt_in_and_required_support_are_checked_before_installation() -> Test {
    let (send, installed) = mpsc::channel();
    for (builder, missing) in [
        (host(send.clone(), false)?, "AllowLocal"),
        (
            host(send.clone(), true)?
                .with(AllowLocal)
                .select::<Destination>("queue/preview"),
            "Development",
        ),
        (
            host(send.clone(), false)?
                .with(AllowLocal)
                .require::<DurableQueue>(),
            "DurableQueue",
        ),
    ] {
        let Err(CompositionError::Requirement { cause, .. }) = builder.build() else {
            panic!("expected a missing {missing} requirement");
        };
        assert!(
            matches!(*cause, CompositionError::MissingDependency { ref path }
            if path.last().unwrap().ends_with(missing))
        );
        assert_eq!(installed.try_recv(), Err(mpsc::TryRecvError::Empty));
    }
    Ok(())
}

#[test]
fn a_host_can_inspect_a_fixed_choice_and_replace_the_default() -> Test {
    for reverse in [false, true] {
        let (send, installed) = mpsc::channel();
        let builder = host(send.clone(), reverse)?.with(AllowLocal).pin(WORKER, 4);
        let choice = builder.bind(|_: &Dispatch| ())?;
        let route = choice.dependencies()[1].installation.as_ref().unwrap();
        assert_eq!(route.name(), Some("local"));
        assert_eq!(installed.try_recv(), Err(mpsc::TryRecvError::Empty));
        #[cfg(feature = "report")]
        let section = kor::report::BootSection {
            title: "Command delivery",
            text: route.name().unwrap().into(),
        };
        drop(choice);
        #[cfg(feature = "report")]
        let builder = builder.with(section);
        let app = builder.build()?;
        installed.try_recv()?;
        let facts = app.explain();
        assert_eq!(facts.modules().len(), 1);
        assert_eq!(
            facts.why("queue/preview")?.provider.selection,
            Selection::Unselected
        );
        assert_eq!(
            facts.why("queue/worker")?.provider.setting_source,
            Some(SettingOrigin::Application)
        );
        let id = facts.why("queue/local")?.provider.id.unwrap();
        assert_eq!(
            facts
                .edges()
                .query(|edge| edge.providers.contains(id))
                .count()?,
            1
        );
        #[cfg(feature = "report")]
        assert_eq!(app.report().sections[0].text, "local");
        assert_eq!(app.run(|d: &Dispatch| d.0.clone())?, "worker-4");

        let preview = host(send, reverse)?
            .with(Development)
            .select::<Destination>("queue/preview")
            .build()?;
        installed.try_recv()?;
        assert_eq!(
            preview.explain().why("queue/local")?.provider.selection,
            Selection::Unselected
        );
        assert_eq!(preview.run(|d: &Dispatch| d.0.clone())?, "preview");
    }
    Ok(())
}

#[test]
fn acquisition_hides_the_binding_until_after_installation() -> Test {
    let (send, events) = mpsc::channel();
    let opened = send.clone();
    let builder = App::builder()
        .with(managed(Listener(send)))
        .with_named(
            "inbox",
            acquire(move || {
                opened.send(()).unwrap();
                TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            }),
        )?
        .require::<TcpListener>();
    // A diagnostic label is available, but there is no passive binding to inspect.
    assert!(matches!(
        builder.bind(TcpListener::local_addr),
        Err(CompositionError::RequiresAcquisition { .. })
    ));
    assert_eq!(events.try_recv(), Err(mpsc::TryRecvError::Empty));
    let app = builder.build()?;
    events.try_recv()?;
    assert!(app.explain().why("inbox")?.provider.required);
    assert_eq!(events.try_recv(), Err(mpsc::TryRecvError::Empty));
    assert!(app.run(TcpListener::local_addr)??.ip().is_loopback());
    events.try_recv()?;
    Ok(())
}
