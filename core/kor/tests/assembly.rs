#![forbid(unsafe_code)]

use kor::{
    App, CompositionError, Contribution, Lifecycle, Module, Scope, ScopeError, Setting, acquire,
    assemble, managed, provide,
};
use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

type Test = Result<(), Box<dyn std::error::Error>>;

#[derive(Debug)]
struct Weight(u32);
impl Lifecycle for Weight {}

struct Budget(u32);

#[test]
fn only_literal_declarations_participate_and_the_built_result_is_shared() -> Test {
    let calls = Arc::new(AtomicUsize::new(0));
    let outer = App::builder().context(Weight(100)).build()?;
    let mut app = outer.run(|| {
        let used = calls.clone();
        let budget = assemble(move |weights: &[Contribution<'_, Weight>]| {
            assert!(matches!(Scope::current(), Err(ScopeError::Outside)));
            used.fetch_add(1, SeqCst);
            assert_eq!(weights.len(), 1);
            assert_eq!(weights[0].name, Some("radio"));
            assert_eq!(weights[0].path, [1]);
            assert_eq!(weights[0].id, 1);
            Ok::<_, Infallible>(Budget(weights[0].value.0))
        });
        let host = App::builder()
            .with_named("budget", budget)?
            .with_named("radio", Weight(5))?
            .with(managed(Weight(20)))
            .with(Setting::parse("default", Weight(8), |_| None).offer())
            .with(acquire(|| -> std::io::Result<Weight> {
                panic!("acquired")
            }))
            .require::<Budget>();
        assert!(matches!(
            host.bind(|_: &Budget| ()),
            Err(CompositionError::NeedsHost { .. })
        ));
        assert_eq!(calls.load(SeqCst), 0);
        host.build_if::<CompositionError>(|facts| {
            assert_eq!(calls.load(SeqCst), 1);
            assert!(facts.why("budget")?.provider.required);
            assert_eq!(facts.why("radio")?.active_inputs, 0);
            Ok(())
        })
    })??;
    let total = |budget: &Budget| budget.0;
    assert_eq!(app.run(total)?, 5);
    assert!(matches!(
        app.run(Scope::get::<Budget>)?,
        Err(ScopeError::Missing { .. })
    ));
    app.start()?;
    assert_eq!(app.bind(total)?.run(), 5);
    let inputs = app.of::<Budget>().requirements();
    assert_eq!(inputs.len(), 1);
    assert_eq!(inputs[0].providers, [1]);
    assert_eq!(inputs[0].candidates, [1]);
    let report = app.explain();
    let impact = report.without("radio")?;
    assert!(impact.iter().all(|edge| !edge.blocked));
    assert!(impact.iter().any(|edge| edge.input.output == Some(0)));
    let preview = app.if_removed("radio")?;
    assert!(preview.viable());
    assert!(
        preview
            .affected()
            .iter()
            .any(|row| row.name.as_deref() == Some("budget"))
    );
    assert_eq!(calls.load(SeqCst), 1);
    Ok(())
}

fn budget(amount: u32) -> kor::Provider {
    assemble(move |_: &[Contribution<'_, Weight>]| Ok::<_, Infallible>(Budget(amount)))
}

#[test]
fn installation_and_independent_calls_share_the_selected_assembly() -> Test {
    struct Observe(std::sync::mpsc::Sender<Arc<Budget>>);
    impl Lifecycle for Observe {
        fn installed(&self, _: Scope) {
            self.0.send(Scope::get::<Budget>().unwrap()).unwrap();
        }
    }

    for reverse in [false, true] {
        let (send, receive) = std::sync::mpsc::channel();
        let mut host = App::builder()
            .with(managed(Observe(send)))
            .context_from::<Budget>()
            .with(provide(|| -> Budget { panic!("dormant") }));
        let mut offers = [("east", budget(10)), ("west", budget(20))];
        if reverse {
            offers.reverse();
        }
        for (name, offer) in offers {
            host = host.with_named(name, offer)?;
        }
        let app = host
            .select::<Budget>("west")
            .context_from::<Budget>()
            .build()?;
        let installed = receive.try_recv()?;
        assert_eq!(installed.0, 20);
        use kor::LinqSource;
        let offers = app.of::<Budget>().providers();
        assert_eq!(offers.query(|c| c.context).count()?, 1);
        assert_eq!(
            offers
                .query(|c| c.context)
                .first()?
                .unwrap()
                .name
                .as_deref(),
            Some("west")
        );
        let bound = app.bind(|value: &Budget| std::ptr::eq(value, installed.as_ref()))?;
        assert!(bound.run());
        assert!(Arc::ptr_eq(&installed, &app.run(Scope::get::<Budget>)??));
        assert!(!app.if_removed("west")?.viable());
        assert!(app.if_removed("east")?.viable());
    }
    Ok(())
}

#[test]
fn a_root_fact_requires_a_fixed_visible_assembly_without_a_competing_fact() -> Test {
    use CompositionError::*;
    let reject = |host: kor::AppBuilder| {
        let Err(Requirement { cause, origin, .. }) = host.context_from::<Budget>().build() else {
            panic!("expected a failed root requirement");
        };
        assert_eq!(origin.file(), file!());
        *cause
    };
    assert!(matches!(reject(App::builder()), MissingDependency { .. }));
    let hidden = App::builder().with(Module::new().local(budget(1)));
    assert!(matches!(reject(hidden), MissingDependency { .. }));
    let many = App::builder().with(budget(1)).with(budget(2));
    assert!(matches!(reject(many), AmbiguousDependency { .. }));
    let late = App::builder()
        .with_named("late", provide(|| -> Budget { panic!("deferred") }))?
        .defer::<Budget>();
    assert!(matches!(reject(late), Unresolved { .. }));
    assert!(matches!(
        reject(App::builder().with(Budget(1))),
        NotAssembly { .. }
    ));
    let runtime = App::builder().with(provide(|| -> Budget { panic!("never called") }));
    assert!(matches!(reject(runtime), NotAssembly { .. }));
    let conflict = App::builder().with(budget(1)).context(Budget(2));
    assert!(matches!(reject(conflict), ConflictingContext { .. }));
    Ok(())
}

#[test]
fn a_rebuild_can_reject_an_empty_set_but_a_structural_preview_never_runs_the_rule() -> Test {
    let total = || {
        assemble(|weights: &[Contribution<'_, Weight>]| {
            if weights.is_empty() {
                return Err(std::io::Error::other("at least one cost is required"));
            }
            Ok(Budget(weights.iter().map(|part| part.value.0).sum()))
        })
    };
    let host = || App::builder().with_named("budget", total());
    let app = host()?.with_named("radio", Weight(5))?.build()?;
    assert!(app.if_removed("radio")?.viable());
    let Err(CompositionError::Assembly {
        output,
        address,
        origin,
        source,
    }) = host()?
        .build_if::<CompositionError>(|_| panic!("invalid declarations cannot reach review"))
    else {
        panic!("the author's rule must run even without a consumer")
    };
    assert_eq!(address, "budget");
    assert_eq!(output, std::any::type_name::<Budget>());
    assert_eq!(origin.file(), file!());
    assert!(source.is::<std::io::Error>());
    Ok(())
}

#[test]
fn building_every_target_does_not_choose_the_result_for_a_consumer() -> Test {
    use kor::explain::Selection;
    let budget = || assemble(|_: &[Contribution<'_, Weight>]| Ok::<_, Infallible>(Budget(0)));
    let host = || -> Result<_, CompositionError> {
        App::builder()
            .with_named("east", budget())?
            .with_named("west", budget())
    };
    let chosen = host()?
        .select::<Budget>("east")
        .require::<Budget>()
        .build()?
        .explain();
    assert_eq!(chosen.why("east")?.provider.selection, Selection::Explicit);
    let other = &chosen.why("west")?.provider;
    assert_eq!(other.selection, Selection::Unselected);
    assert!(!other.required);

    let all = host()?.require_all::<Budget>().build()?.explain();
    let later = host()?.defer::<Budget>().build()?.explain();
    for branch in ["east", "west"] {
        assert_eq!(all.why(branch)?.provider.selection, Selection::All);
        assert_eq!(later.why(branch)?.provider.selection, Selection::Unselected);
    }
    Ok(())
}

#[test]
fn an_outer_caller_cannot_supply_an_inner_hosts_deployment_defaults() -> Test {
    use std::collections::BTreeMap;
    let count = Setting::parse("count", 0_u8, |s| {
        assert!(matches!(Scope::current(), Err(ScopeError::Outside)));
        s.parse().ok()
    });
    App::builder().context(9_u8).build()?.run(|| -> Test {
        let host = App::builder()
            .with(count.offer())
            .deployment(BTreeMap::from([("count".into(), "2".into())]).into());
        assert_eq!(host.bind(|n: &u8| *n)?.run(), 2);
        assert_eq!(host.build()?.run(|n: &u8| *n)?, 2);
        assert_eq!(*Scope::get::<u8>()?, 9);
        Ok(())
    })??;
    Ok(())
}
