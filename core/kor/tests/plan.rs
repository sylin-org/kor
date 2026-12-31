#![forbid(unsafe_code)]

use std::any::type_name;
use std::fs::File;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, TryRecvError};

use kor::explain::{Selection, Support};
use kor::{App, CompositionError, LinqSource, Module, Readiness, provide};

struct Format(&'static str);
struct Document(String);

fn render(style: &Format) -> Document {
    Document(style.0.to_uppercase())
}

fn content(doc: &Document) -> String {
    doc.0.clone()
}

#[test]
fn an_ambiguous_input_names_the_operation_that_needs_it() {
    let app = || {
        App::builder()
            .with(Format("a"))
            .with(Format("b"))
            .require::<Format>()
    };
    let export = Module::new().local(provide(render)).require::<Document>();
    for (host, consumer) in [
        (app(), type_name::<Format>()),
        (app().with(export), type_name::<Document>()),
    ] {
        let Err(CompositionError::Requirement { input, cause, .. }) = host.build() else {
            panic!("two formats must remain ambiguous")
        };
        assert_eq!(input, consumer);
        assert!(matches!(
            *cause,
            CompositionError::AmbiguousDependency { .. }
        ));
    }
}

#[test]
fn the_last_requirement_can_reject_the_whole_app_without_running_the_first() {
    let (sender, receiver) = mpsc::channel();
    let line = line!() + 1;
    let export = Module::new().with(provide(render)).require::<Document>();
    let app = App::new()
        .with(provide(move || sender.send(42)))
        .require::<Result<(), mpsc::SendError<i32>>>()
        .with(Module::new().with(export));
    let Err(error @ CompositionError::Requirement { .. }) = app.build() else {
        panic!("the nested exporter has no format");
    };
    let message = error.to_string();
    let CompositionError::Requirement {
        origin,
        input,
        cause,
        ..
    } = error
    else {
        unreachable!()
    };
    assert_eq!((origin.file(), origin.line()), (file!(), line));
    assert_eq!(input, type_name::<Document>());
    assert!(
        matches!(*cause, CompositionError::MissingDependency {path} if path.ends_with(&[type_name::<Document>(), type_name::<Format>()]))
    );
    assert!(message.contains(&origin.to_string()));
    assert_eq!(receiver.try_recv(), Err(TryRecvError::Disconnected));
}

#[test]
fn a_named_root_selects_the_exact_nested_offer_regardless_of_order()
-> Result<(), Box<dyn std::error::Error>> {
    let group = |format| Module::new().with_named("style", Format(format));
    let app = App::new()
        .with(Module::new().require::<Document>().with(provide(render)))
        .with_named("west", group("print")?)?
        .with_named("east", group("screen")?)?;
    let decision = line!() + 1;
    let plan = app.select::<Format>("east").build()?;
    let snapshot = plan.capabilities();
    let call = plan.bind(content)?;
    let chosen = snapshot
        .iter()
        .find(|c| c.selection == Selection::Explicit)
        .unwrap();
    assert_eq!(chosen.rust_type, type_name::<Format>());
    assert_eq!(chosen.branch.as_deref(), Some("east"));
    assert_eq!(chosen.name.as_deref(), Some("style"));
    assert!(
        chosen
            .selected_at
            .as_ref()
            .unwrap()
            .contains(&format!("{}:{decision}:", file!()))
    );
    let source = call.dependencies()[1].installation.as_ref().unwrap();
    assert_eq!(chosen.path.as_deref(), Some(source.path()));
    assert_eq!(chosen.origin, source.origin().to_string());
    assert_eq!(call.run(), "SCREEN");
    drop(call);
    drop(plan);
    assert_eq!(
        snapshot
            .query(|c| c.selection == Selection::Unique && c.required)
            .count()?,
        1
    );
    assert_eq!(
        snapshot
            .query(|c| c.selection == Selection::Explicit && c.support == Support::Validated)
            .count()?,
        1
    );
    Ok(())
}

#[test]
fn a_wrong_ambiguous_or_broken_choice_never_redirects_to_the_valid_branch()
-> Result<(), CompositionError> {
    struct Absent;
    let choose = |group: Module| -> Result<kor::AppBuilder, CompositionError> {
        Ok(App::new()
            .with_named("good", Format("ok"))?
            .with_named("bad", group)?
            .select::<Format>("bad"))
    };
    let wrong = choose(Module::new().with(false))?;
    assert!(
        matches!(wrong.build(), Err(CompositionError::InvalidSelection {name, candidates, ..})
        if name == "bad" && candidates.is_empty())
    );
    let many = choose(Module::new().with(Format("one")).with(Format("two")))?;
    assert!(
        matches!(many.build(), Err(CompositionError::InvalidSelection {candidates, ..})
        if candidates.len() == 2)
    );
    let broken = choose(Module::new().with(provide(|_: &Absent| Format("bad"))))?;
    assert!(
        matches!(broken.build(), Err(CompositionError::Requirement {cause, ..})
        if matches!(&*cause, CompositionError::MissingDependency {path} if path.last() == Some(&type_name::<Absent>())))
    );
    let local = App::new().with(Module::new().with_named("bad", Format("local"))?);
    assert!(local.select::<Format>("bad").build().is_err());
    Ok(())
}

#[test]
fn two_choices_cannot_overwrite_each_other() -> Result<(), CompositionError> {
    let app = || -> Result<kor::AppBuilder, CompositionError> {
        App::new()
            .with_named("west", Format("print"))?
            .with_named("east", Format("screen"))
    };
    let a = line!() + 1;
    let selected = app()?.select::<Format>("west");
    let b = line!() + 1;
    let conflict = selected.select::<Format>("east");
    assert!(
        matches!(conflict.build(), Err(CompositionError::ConflictingSelection {first,second,..})
        if (first.line(),second.line()) == (a,b))
    );
    assert!(
        app()?
            .defer::<Format>()
            .select::<Format>("east")
            .build()
            .is_err()
    );
    let fixed = app()?
        .select::<Format>("east")
        .select::<Format>("east")
        .build()?;
    assert!(matches!(
        fixed.select::<Format>("west"),
        Err(CompositionError::NotDeferred(_))
    ));
    Ok(())
}

#[test]
fn deferred_inputs_stay_open_until_the_call_and_validate_their_own_dependencies()
-> Result<(), Box<dyn std::error::Error>> {
    struct Ink;
    let plan = App::new()
        .with_named("laser", provide(|_: &Ink| Format("ink")))?
        .with_named("web", Format("screen"))?
        .with_named("plain", Format("text"))?
        .with(provide(render))
        .defer::<Format>()
        .build()?;
    assert!(matches!(
        plan.bind(content),
        Err(CompositionError::Unresolved { .. })
    ));
    assert!(plan.select::<Format>("laser")?.bind(content).is_err());
    assert!(
        plan.select::<Format>("web")?
            .select::<Format>("plain")
            .is_err()
    );
    let first = plan.select::<Format>("web")?.bind(content)?;
    let second = plan.select::<Format>("plain")?.bind(content)?;
    assert_eq!(second.run(), "TEXT");
    assert_eq!(first.run(), "SCREEN");
    assert_eq!(
        plan.capabilities()
            .query(|c| c.selection == Selection::Deferred && c.support == Support::Offered)
            .count()?,
        1
    );
    assert!(plan.bind(content).is_err());
    Ok(())
}

#[test]
fn deferral_needs_a_viable_route_but_never_selects_it() -> Result<(), Box<dyn std::error::Error>> {
    assert!(matches!(App::new().defer::<Format>().build(),
        Err(CompositionError::Requirement{cause,..}) if matches!(*cause,CompositionError::NoViableChoice{..})));
    let single = || App::new().with_named("only", Format("text"));
    let plan = single()?.defer::<Format>().build()?;
    assert!(matches!(
        plan.bind(render),
        Err(CompositionError::Unresolved { .. })
    ));
    assert_eq!(plan.select::<Format>("only")?.bind(render)?.run().0, "TEXT");
    assert!(
        single()?
            .with(provide(render))
            .defer::<Format>()
            .require::<Document>()
            .build()
            .is_err()
    );
    Ok(())
}

#[test]
fn optional_and_required_are_independent_of_validation_and_caller_access()
-> Result<(), Box<dyn std::error::Error>> {
    let plan = App::new()
        .with(Format("print"))
        .with(provide(|style: Option<&Format>| {
            Document(style.map_or("default", |f| f.0).into())
        }))
        .require::<Document>()
        .build()?;
    let rows = plan.capabilities();
    assert_eq!(
        rows.query(|c| c.support == Support::Validated && !c.required)
            .count()?,
        1
    );
    let access = |allowed: bool| move |d: &Document| allowed.then(|| content(d));
    assert_eq!(plan.bind(access(false))?.run(), None);
    assert_eq!(plan.bind(access(true))?.run().as_deref(), Some("print"));
    Ok(())
}

#[test]
fn a_single_requirement_leaves_a_broken_alternative_dormant() -> Result<(), CompositionError> {
    struct Missing;
    let plan = App::new()
        .with_named("web", Format("screen"))?
        .with_named("printer", provide(|_: &Missing| Format("print")))?
        .select::<Format>("web")
        .build()?;
    assert_eq!(plan.bind(render)?.run().0, "SCREEN");
    assert!(plan.bind(|_: Vec<&Format>| ()).is_err());
    assert_eq!(plan.capabilities()[1].support, Support::Offered);
    Ok(())
}

#[test]
fn an_observed_failure_changes_neither_selection_nor_the_original_snapshot()
-> Result<(), Box<dyn std::error::Error>> {
    type Source = io::Result<File>;
    let opens = Arc::new(AtomicUsize::new(0));
    let source = |path: &'static str| {
        let attempts = opens.clone();
        provide(move || {
            attempts.fetch_add(1, Ordering::Relaxed);
            File::open(path)
        })
    };
    let plan = App::new()
        .with_named(
            "missing",
            source(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml/missing")),
        )?
        .with_named(
            "available",
            source(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")),
        )?
        .select::<Source>("missing")
        .build()?;
    let before = plan.capabilities();
    assert_eq!(
        before
            .query(|c| c.required && c.readiness == Readiness::Unknown)
            .count()?,
        1
    );
    assert_eq!(
        before
            .query(|c| c.required && c.readiness == Readiness::Unavailable)
            .count()?,
        0
    );
    let open = plan.bind(|source: &Source| source.is_ok())?;
    assert_eq!(opens.load(Ordering::Relaxed), 0);
    let chosen = open.dependencies()[0].installation.as_ref().unwrap();
    let success = open.run();
    assert!(!success);
    let after = plan.capabilities_with(|item| {
        if item.path() != chosen.path() {
            Readiness::Unknown
        } else if success {
            Readiness::Ready
        } else {
            Readiness::Unavailable
        }
    });
    assert_eq!(
        after
            .query(|c| c.required && c.readiness == Readiness::Unavailable)
            .count()?,
        1
    );
    assert_eq!(after[0].selection, Selection::Explicit);
    assert_eq!(after[1].selection, Selection::Unselected);
    assert_eq!(after[1].support, Support::Offered);
    assert_eq!(after[1].readiness, Readiness::Unknown);
    assert_eq!(before[0].readiness, Readiness::Unknown);
    assert_eq!(plan.capabilities()[0].readiness, Readiness::Unknown);
    assert_eq!(opens.load(Ordering::Relaxed), 1);
    Ok(())
}
