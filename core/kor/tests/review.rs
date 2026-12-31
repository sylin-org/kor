#![forbid(unsafe_code)]

use kor::explain::{Selection, SettingOrigin};
use kor::{
    App, CompositionError, Lifecycle, ResourceEvidence, Scope, ScopeError, Setting, Status,
    acquire, managed,
};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, mpsc};

type Test = Result<(), Box<dyn std::error::Error>>;

struct Observer(mpsc::Sender<&'static str>);

impl Lifecycle for Observer {
    fn installed(&self, _: Scope) {
        self.0.send("installed").unwrap();
    }
    fn status(&self) -> Status {
        self.0.send("status").unwrap();
        Status::default()
    }
    fn evidence(&self) -> Option<ResourceEvidence> {
        self.0.send("evidence").unwrap();
        Some(ResourceEvidence::default())
    }
}

enum Refusal {
    Invalid(CompositionError),
    LocalDelivery,
}

impl From<CompositionError> for Refusal {
    fn from(error: CompositionError) -> Self {
        Self::Invalid(error)
    }
}

#[test]
fn a_refused_acquisition_never_installs_or_inherits_the_callers_scope() -> Test {
    let outer = App::builder().context(7_u8).build()?;
    outer.run(|| -> Test {
        let (send, events) = mpsc::channel();
        let builder = App::builder()
            .with(managed(Observer(send.clone())))
            .with_named("local", acquire(move || send.send("acquired")))?
            .on_start::<()>();
        let result = builder.build_if(|facts| {
            assert!(matches!(Scope::current(), Err(ScopeError::Outside)));
            if facts.why("local")?.provider.startup {
                return Err(Refusal::LocalDelivery);
            }
            Ok(())
        });
        assert!(matches!(result, Err(Refusal::LocalDelivery)));
        assert_eq!(*Scope::get::<u8>()?, 7);
        assert_eq!(events.try_recv(), Err(mpsc::TryRecvError::Disconnected));
        Ok(())
    })??;

    let invalid = App::builder()
        .require::<u8>()
        .build_if::<Refusal>(|_| panic!("invalid compositions skip review"));
    assert!(matches!(
        invalid,
        Err(Refusal::Invalid(CompositionError::Requirement { .. }))
    ));
    Ok(())
}

trait Capacity: Send + Sync {
    fn workers(&self) -> u16;
}

struct Queue(u16);

kor::module! {
    from |workers: &u16| Queue(*workers);
    impl Capacity for Queue {
        fn workers(&self) -> u16 { self.0 }
    }
}

#[test]
fn the_reviewed_role_and_its_settings_are_the_ones_installed() -> Test {
    static PARSES: AtomicUsize = AtomicUsize::new(0);
    let workers = Setting::parse("workers", 1_u16, |text| {
        PARSES.fetch_add(1, Relaxed);
        text.parse().ok()
    });
    let (send, events) = mpsc::channel();
    let mut saved = None;
    let app = App::builder()
        .with(managed(Observer(send)))
        .with_named("queue", module())?
        .with_named("workers", workers.offer())?
        .with_named("other", 2_u16)?
        .deployment(BTreeMap::from([("workers".into(), "4".into())]).into())
        .select::<u16>("workers")
        .require::<Arc<dyn Capacity>>()
        .build_if::<CompositionError>(|facts| {
            assert_eq!(events.try_recv(), Err(mpsc::TryRecvError::Empty));
            assert!(facts.providers().iter().all(|row| row.resource.is_none()));
            let setting = &facts.why("workers")?.provider;
            assert_eq!(setting.setting_source, Some(SettingOrigin::Deployment));
            assert_eq!(setting.selection, Selection::Explicit);
            assert_eq!(
                facts.why("other")?.provider.selection,
                Selection::Unselected
            );
            let role = facts.providers().iter().find(|row| row.opaque).unwrap();
            assert_ne!(role.owner, role.provider.id);
            assert!(facts.edges().iter().any(|edge| {
                edge.output == role.owner && edge.providers == [setting.id.unwrap()]
            }));
            saved = Some(facts.clone());
            Ok(())
        })?;
    assert_eq!(events.try_recv()?, "installed");
    let before = saved.unwrap();
    assert_eq!(app.role::<dyn Capacity>()?.workers(), 4);
    assert_eq!(PARSES.load(Relaxed), 1);
    assert_eq!(app.explain().edges(), before.edges());
    assert_eq!(events.try_recv()?, "evidence");
    drop(app);
    assert_eq!(before.modules()[0].branch.as_deref(), Some("queue"));
    assert!(before.providers().iter().all(|row| row.resource.is_none()));
    Ok(())
}
