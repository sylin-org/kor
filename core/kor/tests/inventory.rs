#![forbid(unsafe_code)]

use kor::explain::Participation;
use kor::{
    App, Lifecycle, LinqSource, Module, ModuleDescriptor, Status, Visibility, managed, provide,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

struct Reporter(Arc<AtomicUsize>);
impl Lifecycle for Reporter {
    fn status(&self) -> Status {
        self.0.fetch_add(1, SeqCst);
        Status::default()
    }
}
struct Receipt;

#[cfg(feature = "report")]
#[test]
fn report_uses_the_visible_assembly_without_activating_anything()
-> Result<(), Box<dyn std::error::Error>> {
    use kor::{Contribution, assemble, report::BootSection};
    struct Interest(&'static str);
    fn section(
        items: &[Contribution<'_, Interest>],
    ) -> Result<BootSection, std::convert::Infallible> {
        Ok(BootSection {
            title: "Configured",
            text: items
                .iter()
                .map(|i| format!("{} #{}", i.value.0, i.id))
                .collect::<Vec<_>>()
                .join(", "),
        })
    }
    let app = App::builder()
        .with(Interest("Recovery"))
        .with(
            Module::new()
                .local(Interest("private"))
                .local(assemble(section)),
        )
        .with(assemble(section))
        .with(provide(|| -> BootSection { panic!("idle") }))
        .with(BootSection {
            title: "Other",
            text: "static".into(),
        })
        .build()?;
    let report = app.report();
    assert_eq!(report.sections.len(), 2);
    assert_eq!(report.sections[0].text, "Recovery #0");
    assert_eq!(report.sections[1].text, "static");
    assert!(!app.banner()?.contains("private"));
    Ok(())
}

const PAYMENTS: ModuleDescriptor = ModuleDescriptor {
    name: Some("Payments"),
    ..ModuleDescriptor::EMPTY
};

fn payments(calls: Arc<AtomicUsize>) -> Module {
    Module::new()
        .package(ModuleDescriptor {
            name: Some("acme-payments"),
            version: Some("2.3.1"),
            ..ModuleDescriptor::EMPTY
        })
        .describe(PAYMENTS)
        .local("private-account-value")
        .with(managed(Reporter(calls.clone())))
        .with(provide(move || {
            calls.fetch_add(1, SeqCst);
            Receipt
        }))
}

#[test]
fn count_placements_separately_from_providers_and_readiness()
-> Result<(), Box<dyn std::error::Error>> {
    let calls = Arc::new(AtomicUsize::new(0));
    let first = payments(calls.clone());
    assert_eq!(first.descriptor(), PAYMENTS);
    let app: App = App::builder()
        .with_named("east", first)?
        .with_named("west", payments(calls.clone()))?
        .with(Module::new().local(Module::new().with(5u32)))
        .with(6u32)
        .build()?;
    let rows = app.modules();
    assert_eq!(calls.load(SeqCst), 0);
    assert_eq!(rows.len(), 4);
    assert_eq!(app.structure().len(), 12);
    assert_eq!(app.installations().count(), 12);
    assert_eq!(rows[0].path, [0]);
    assert_eq!(rows[1].path, [1]);
    assert_eq!(rows[1].id, 4);
    assert_eq!(rows[1].name.as_deref(), Some("Payments"));
    assert_eq!(rows[1].branch.as_deref(), Some("west"));
    assert_eq!(rows[1].package.as_deref(), Some("acme-payments"));
    assert_eq!(rows[1].overrides, ["name"]);
    assert_eq!(rows[1].participation, Participation::Explicit);
    assert_eq!(rows[2].name, None);
    assert_eq!(rows[2].version, None);
    assert_eq!(rows[3].visibility, Visibility::Local);
    assert_eq!(rows[3].participation, Participation::Nested);
    assert_eq!(rows[3].path, [2, 0]);
    #[cfg(feature = "report")]
    assert_eq!(
        app.banner()?,
        "4 modules loaded\n  Payments (east) 2.3.1\n  Payments (west) 2.3.1\n  Unnamed module\n  Unnamed module\n"
    );
    assert!(!format!("{rows:?}").contains("private-account-value"));
    assert_eq!(calls.load(SeqCst), 0);
    drop(app);
    assert_eq!(Arc::strong_count(&calls), 1);
    assert_eq!(
        rows.query(|m| m.version.is_some_and(|v| v == "2.3.1"))
            .count()?,
        2
    );
    Ok(())
}

#[test]
fn descriptions_change_neither_identity_nor_lookup() -> Result<(), kor::CompositionError> {
    let package = kor::package!();
    let module = Module::new().package(package).describe(ModuleDescriptor {
        version: Some("internal"),
        documentation: Some("guide"),
        ..PAYMENTS
    });
    assert_eq!(module.descriptor().authors, None);
    let builder = App::builder().with_named("billing", module.with(12u32))?;
    assert_eq!(builder.get::<u32>()?, &12);
    let app = builder.select::<u32>("billing").build()?;
    let row = &app.modules()[0];
    assert_eq!(row.version.as_deref(), Some("internal"));
    assert_eq!(row.package_version.as_deref(), package.version);
    assert_eq!(row.documentation.as_deref(), Some("guide"));
    assert_eq!(row.description.as_deref(), package.description);
    assert_eq!(row.overrides, ["name", "version", "documentation"]);
    let facts = app.capabilities();
    assert_eq!(facts[row.id].id, Some(row.id));
    assert_eq!(facts[row.id].path.as_ref(), Some(&row.path));
    assert_eq!(app.bind(|x: &u32| *x)?.run(), 12);
    assert!(App::builder().build()?.modules().is_empty());
    Ok(())
}

#[cfg(feature = "report")]
#[test]
fn selected_renderer_reads_the_same_rows_without_acquiring_an_offer()
-> Result<(), Box<dyn std::error::Error>> {
    use kor::report::{Banner, BootSection};
    let calls = Arc::new(AtomicUsize::new(0));
    let app = App::builder()
        .with(payments(calls.clone()))
        .with_named("first", Banner(|_| panic!("ignored selection")))?
        .with_named("second", Banner(|r| format!("{:?}", r.modules)))?
        .with(BootSection {
            title: "empty",
            text: String::new(),
        })
        .select::<Banner>("second")
        .build()?;
    assert_eq!(app.banner()?, format!("{:?}", app.modules()));
    assert!(app.report().sections.is_empty());
    assert_eq!(calls.load(SeqCst), 0);

    let impossible = App::builder()
        .with(provide(|| -> Banner { panic!("constructed a banner") }))
        .build()?;
    assert!(impossible.banner().is_err());
    Ok(())
}
