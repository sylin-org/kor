#![forbid(unsafe_code)]

use std::ptr;

use kor::explain::Selection;
use kor::{App, CompositionError, provide};

struct Reading(i32);

#[test]
fn selected_and_all_share_only_the_chosen_installation() -> Result<(), CompositionError> {
    fn compare(all: Vec<&Reading>, chosen: &Reading, optional: Option<&Reading>) -> Vec<i32> {
        assert!(ptr::eq(chosen, all[1]));
        assert!(ptr::eq(chosen, optional.unwrap()));
        all.into_iter().map(|r| r.0).collect()
    }

    let app = App::new()
        .with_named("west", provide(|| Reading(12)))?
        .with_named("east", provide(|| Reading(24)))?
        .select::<Reading>("east")
        .require_all::<Reading>();
    assert_eq!(app.bind(compare)?.run(), [12, 24]);
    let plan = app.build()?;
    let facts = plan.capabilities();
    assert!(facts.iter().all(|c| c.all && c.required));
    assert_eq!(facts[0].selection, Selection::All);
    assert_eq!(facts[1].selection, Selection::Explicit);
    assert_eq!(plan.bind(compare)?.run(), [12, 24]);
    Ok(())
}

#[test]
fn another_provider_of_the_same_type_can_use_the_selected_one() -> Result<(), CompositionError> {
    let plan = App::new()
        .with_named("west", provide(|| Reading(12)))?
        .with_named("east", provide(|west: &Reading| Reading(west.0 + 5)))?
        .select::<Reading>("west")
        .require_all::<Reading>()
        .build()?;
    let pair = plan.bind(|all: Vec<&Reading>| (all[0].0, all[1].0))?;
    assert_eq!(pair.run(), (12, 17));
    Ok(())
}

#[test]
fn a_provider_can_combine_all_inputs_for_another_consumer_in_each_app()
-> Result<(), CompositionError> {
    struct Mean(i32);
    struct Deviation(i32);
    fn mean(readings: Vec<&Reading>) -> Mean {
        Mean(readings.iter().map(|r| r.0).sum::<i32>() / readings.len() as i32)
    }
    fn deviation(local: &Reading, average: &Mean) -> Deviation {
        Deviation(local.0 - average.0)
    }
    fn station(name: &str) -> Result<kor::AppBuilder, CompositionError> {
        Ok(App::new()
            .with(provide(deviation))
            .with(provide(mean))
            .with_named("west", Reading(12))?
            .with_named("east", Reading(24))?
            .select::<Reading>(name)
            .require_all::<Deviation>())
    }

    let west = station("west")?.build()?;
    let east = station("east")?.build()?;
    let read = |d: &Deviation| d.0;
    assert_eq!(west.bind(read)?.run(), -6);
    assert_eq!(east.bind(read)?.run(), 6);
    Ok(())
}

#[test]
fn direct_binding_cannot_ignore_an_invalid_selection() {
    let app = App::new().with(Reading(12)).select::<Reading>("missing");
    assert!(app.bind(|r: &Reading| r.0).is_err());
    assert!(app.build().is_err());
}

#[test]
fn a_good_selection_cannot_hide_a_broken_second_provider() -> Result<(), CompositionError> {
    struct Missing;
    let app = App::new()
        .with_named("west", provide(|| Reading(12)))?
        .with_named("east", provide(|_: &Missing| Reading(24)))?
        .select::<Reading>("west")
        .require_all::<Reading>();
    assert!(app.bind(|r: &Reading| r.0).is_err());
    let Err(error) = app.build() else {
        panic!("east has an unsatisfied dependency");
    };
    assert!(error.to_string().contains("east"));
    assert!(error.to_string().contains("Missing"));
    Ok(())
}

#[test]
fn all_requires_at_least_one_match() {
    assert!(App::new().require_all::<Reading>().build().is_err());
    assert!(App::new().bind(|_: Vec<&Reading>| ()).is_err());
    assert!(matches!(
        App::new().build().unwrap().bind(|_: Vec<&Reading>| ()),
        Err(CompositionError::MissingDependency { .. })
    ));
}

#[test]
fn a_provider_cannot_consume_the_collection_containing_itself() {
    let app = App::new()
        .with(Reading(12))
        .with(provide(|all: Vec<&Reading>| Reading(all[0].0)))
        .require_all::<Reading>();
    assert!(matches!(
        app.build(),
        Err(CompositionError::Requirement { cause, .. })
            if matches!(*cause, CompositionError::DependencyCycle { .. })
    ));
}
