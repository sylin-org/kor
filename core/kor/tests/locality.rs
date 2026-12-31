#![forbid(unsafe_code)]

use kor::{App, CompositionError, LinqSource, Module, Visibility, provide};

#[test]
fn lookup_stops_at_local_children_but_inspection_keeps_the_complete_tree()
-> Result<(), Box<dyn std::error::Error>> {
    struct Ledger;
    struct Audit;
    let accounting = Module::new().with(Ledger).local(Audit);
    let region = Module::new().local_named("books", accounting)?.with(42_u32);
    let app = App::new().with_named("region", region)?;

    assert_eq!(*app.get::<u32>()?, 42);
    assert!(matches!(
        app.get::<Ledger>(),
        Err(CompositionError::MissingType(_))
    ));
    assert_eq!(app.values::<Ledger>().count(), 0);
    assert_eq!(app.values::<Audit>().count(), 0);
    let region = app.named::<Module>("region")?;
    let books = region.named::<Module>("books")?;
    assert!(std::ptr::eq(
        region.get::<Ledger>()?,
        books.get::<Ledger>()?
    ));
    assert!(matches!(
        region.get::<Audit>(),
        Err(CompositionError::MissingType(_))
    ));
    let audit = books.get::<Audit>()?;
    let placement = app
        .installations()
        .find(|i| i.value::<Audit>().is_some())
        .unwrap();
    assert!(std::ptr::eq(placement.value::<Audit>().unwrap(), audit));
    assert_eq!(placement.visibility(), Visibility::Local);
    let rows = app.structure();
    assert_eq!(rows[2].path, [0, 0, 0]);
    assert_eq!(rows[2].visibility, Visibility::Exported);
    assert_eq!(
        rows.query(|r| r.visibility == Visibility::Local).count()?,
        2
    );
    let plan = app.build()?;
    let ledger = &plan.of::<Ledger>().providers()[0];
    assert_eq!(ledger.visibility, Visibility::Exported);
    assert_eq!(ledger.visible_within, [0]);
    assert_eq!(plan.of::<Audit>().providers()[0].visible_within, [0, 0]);
    assert!(plan.if_removed("region/books").is_err());
    Ok(())
}

#[test]
fn an_inner_offer_cannot_silently_displace_a_host_offer() -> Result<(), CompositionError> {
    struct Clock;
    struct Tick;
    let nested = || {
        Module::new()
            .local(Clock)
            .with(provide(|_: &Clock| Tick))
            .require::<Tick>()
    };
    let app = || App::new().with(nested()).with_named("host", Clock);
    assert!(
        matches!(app()?.build(), Err(CompositionError::Requirement { cause, .. })
        if matches!(*cause,CompositionError::AmbiguousDependency{..}))
    );
    let plan = app()?.select::<Clock>("host").build()?;
    let usage = plan.of::<Tick>().requirements();
    let offered = plan.of::<Clock>().providers();
    assert_eq!(usage[0].providers, [offered[1].id.unwrap()]);
    assert_eq!(usage[0].candidates.len(), 2);
    Ok(())
}

#[test]
fn grouped_calls_preserve_order_coordinates_and_origin() {
    let group = |n: u32| Module::new().with(n);
    let locals = line!() + 1;
    let hidden = Module::new().locals([group(10), group(20)]);
    let batch = line!() + 1;
    let public = Module::new().with_all(30_u32..32);
    let host = line!() + 1;
    let app = App::new().with_all([hidden, public]);

    assert_eq!(app.values::<u32>().copied().collect::<Vec<_>>(), [30, 31]);
    let rows: Vec<_> = app.installations().collect();
    assert_eq!(rows.len(), 8);
    for (index, line, visibility) in [
        (0, host, Visibility::Exported),
        (1, locals, Visibility::Local),
        (3, locals, Visibility::Local),
        (5, host, Visibility::Exported),
        (6, batch, Visibility::Exported),
        (7, batch, Visibility::Exported),
    ] {
        assert_eq!(rows[index].origin().line(), line);
        assert_eq!(rows[index].origin().file(), file!());
        assert_eq!(rows[index].visibility(), visibility);
    }
    assert_eq!(rows[2].path(), [0, 0, 0]);
    assert_eq!(rows[4].path(), [0, 1, 0]);
    assert_eq!(rows[7].path(), [1, 1]);
    assert_eq!(rows[2].value::<u32>(), Some(&10));
    assert_eq!(rows[4].value::<u32>(), Some(&20));
}

#[test]
fn visibility_never_breaks_a_tie_or_creates_a_second_namespace() -> Result<(), CompositionError> {
    assert!(Module::new().local_named("", ()).is_err());
    assert!(App::new().with_named("a/b", ()).is_err());
    let local = line!() + 1;
    let group = Module::new().local_named("port", 8080_u16)?.with(443_u16);
    assert!(matches!(
        group.get::<u16>(),
        Err(CompositionError::AmbiguousType(_))
    ));
    assert_eq!(*group.named::<u16>("port")?, 8080);
    let public = line!() + 1;
    let conflict = group.with_named("port", ());
    assert!(
        matches!(conflict, Err(CompositionError::DuplicateName { first, second, .. })
        if first.line() == local && second.line() == public)
    );
    assert!(matches!(
        Module::new().with_named("a", ())?.local_named("a", 7),
        Err(CompositionError::DuplicateName { .. })
    ));
    Ok(())
}

#[test]
fn an_exported_provider_sees_its_own_inputs_even_when_the_caller_cannot()
-> Result<(), Box<dyn std::error::Error>> {
    struct Rate(u32);
    struct Audit;
    struct Quote(u32, bool);

    fn quote(rates: Vec<&Rate>, audit: Option<&Audit>) -> Quote {
        Quote(rates.iter().map(|r| r.0).sum(), audit.is_some())
    }
    fn compare(quotes: Vec<&Quote>) -> Vec<(u32, bool)> {
        quotes.iter().map(|q| (q.0, q.1)).collect()
    }

    let rates = || Module::new().with_named("extra", Rate(2));
    let app = |south: Module| -> Result<kor::AppBuilder, CompositionError> {
        Ok(App::new()
            .with_named("south", south.with(provide(quote)))?
            .with_named("north", Module::new().with(provide(quote)))?
            .with(Rate(10)))
    };
    let local = || Module::new().local(Audit).local_named("rates", rates()?);
    let host = app(local()?)?;
    let expected = [(12, true), (10, false)];
    assert_eq!(host.bind(compare)?.run(), expected);
    let plan = host.require_all::<Quote>().build()?;
    assert_eq!(plan.run(compare)?, expected);
    assert!(plan.run(|audit: Option<&Audit>| audit.is_none())?);
    assert_eq!(plan.run(|rates: Vec<&Rate>| rates.len())?, 1);

    let path = "south/rates/extra";
    assert!(matches!(
        app(local()?)?.select::<Rate>(path).build(),
        Err(CompositionError::InvalidSelection { .. })
    ));
    let exported = Module::new().with(Audit).with_named("rates", rates()?)?;
    let visible = app(exported)?.select::<Rate>(path).build()?;
    assert_eq!(visible.run(|r: &Rate| r.0)?, 2);
    assert_eq!(visible.run(compare)?, [(12, true), (12, true)]);
    Ok(())
}
