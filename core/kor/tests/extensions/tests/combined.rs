#![forbid(unsafe_code)]

mod support;

use commands::{Commands, Region};
use kor::explain::{Explanation, Selection};
use kor::{App, Capability, LinqSource, Module};
use std::error::Error;
use std::sync::Barrier;
use support::{AllowLocal, Destination, Development, Dispatch, WORKER, routes};

type Test = Result<(), Box<dyn Error>>;

// This host owns the two route names. An installed option earns a notice
// only if the composition actually chose it.
fn notices(facts: &Explanation) -> Result<Vec<Capability>, Box<dyn Error>> {
    let mut rows = Vec::new();
    for name in ["local", "preview"] {
        let route = &facts.why(&format!("queue/{name}"))?.provider;
        if route.selection == Selection::Explicit {
            rows.push(route.clone());
        }
    }
    Ok(rows)
}

fn host(
    region: &'static str,
    nested: bool,
    preview: bool,
    path: bool,
) -> Result<App, Box<dyn Error>> {
    let mut tools = Module::new()
        .with_named("table", commands::table())?
        .with_named("indexer", indexer::module())?;
    if path {
        tools = tools.with_named("archive", archive::module())?;
    }
    let tools = if nested {
        Module::new().with_named("batch", Module::new().with_named("tools", tools)?)?
    } else {
        tools
    };
    let builder = App::builder()
        .context(Region(region))
        .with_named("queue", routes(nested)?)?
        .with_named("tasks", tools)?
        .require::<Commands>()
        .require::<Dispatch>();
    let builder = if preview {
        builder
            .with(Development)
            .select::<Destination>("queue/preview")
    } else {
        builder.with(AllowLocal).pin(WORKER, 7)
    };

    let mut decisions = Vec::new();
    let app = builder.build_if(|facts| -> Test {
        decisions = notices(facts)?;
        Ok(())
    })?;
    assert_eq!(decisions.query(|c| c.required).count()?, 1);
    let choice = if preview { "preview" } else { "local" };
    assert_eq!(decisions[0].name.as_deref(), Some(choice));
    assert_eq!(decisions[0].id, notices(&app.explain())?[0].id);
    #[cfg(feature = "report")]
    {
        let mut report = app.report();
        report.sections.push(kor::report::BootSection {
            title: "Destination",
            text: decisions[0].address.clone().unwrap(),
        });
        assert!(report.to_string().contains(&format!("queue/{choice}")));
    }
    Ok(app)
}

fn address(app: &App, verb: &str) -> Option<(String, String)> {
    app.run(|commands: &Commands, route: &Dispatch| {
        let command = commands.get(verb)?;
        Some((route.0.clone(), (command.run)(42).unwrap()))
    })
    .unwrap()
}

#[test]
fn one_command_set_respects_two_concurrent_hosts_and_a_rebuild() -> Test {
    let standalone = host("east", false, false, true)?;
    let suite = host("west", true, true, true)?;
    let start = Barrier::new(2);
    std::thread::scope(|threads| {
        let first = threads.spawn(|| {
            start.wait();
            address(&standalone, "key")
        });
        start.wait();
        assert_eq!(
            address(&suite, "key"),
            Some(("preview".into(), "west:record:42".into()))
        );
        assert_eq!(
            address(&suite, "path"),
            Some(("preview".into(), "west/records/42.json".into()))
        );
        assert_eq!(
            first.join().unwrap(),
            Some(("worker-7".into(), "east:record:42".into()))
        );
    });

    let branch = "tasks/batch/tools/archive";
    let impact = suite.explain().without(branch)?;
    assert!(impact.iter().any(|row| row.input.all && row.input.optional));
    assert!(impact.iter().all(|row| !row.blocked));
    let change = suite.if_removed(branch)?;
    assert!(change.viable());
    assert!(
        change
            .affected()
            .iter()
            .any(|row| row.name.as_deref() == Some("table"))
    );
    let smaller = host("west", true, true, false)?;
    assert_eq!(address(&smaller, "path"), None);
    assert_eq!(address(&smaller, "key"), address(&suite, "key"));
    assert_eq!(
        address(&standalone, "path"),
        Some(("worker-7".into(), "east/records/42.json".into()))
    );
    Ok(())
}

#[test]
fn a_deferred_route_checks_its_own_inputs_before_any_command_runs() -> Test {
    use kor::{CompositionError, RunError};
    use std::cell::Cell;
    let app = App::builder()
        .with_named("queue", routes(false)?)?
        .with(AllowLocal)
        .with(commands::table())
        .with(indexer::module())
        .context(Region("south"))
        .defer::<Destination>()
        .build()?;
    assert!(notices(&app.explain())?.is_empty());
    let ran = Cell::new(false);
    let command = |commands: &Commands, dispatch: &Dispatch| {
        ran.set(true);
        (
            dispatch.0.clone(),
            (commands.get("key").unwrap().run)(11).unwrap(),
        )
    };
    let rejected = app.select::<Destination>("queue/preview")?.run(command);
    assert!(matches!(
        rejected,
        Err(RunError::Composition(
            CompositionError::MissingDependency { .. }
        ))
    ));
    assert!(!ran.get());
    assert_eq!(
        app.select::<Destination>("queue/local")?.run(command)?,
        ("worker-1".into(), "south:record:11".into())
    );
    assert!(ran.get());
    assert!(notices(&app.explain())?.is_empty());
    Ok(())
}
