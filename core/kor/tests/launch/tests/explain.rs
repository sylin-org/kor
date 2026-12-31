#![forbid(unsafe_code)]
use kor::explain::Participation;
use kor::report::Banner;
use kor::{LinqSource, provide};

#[test]
fn a_manifest_choice_can_supply_an_explicit_installation() -> Result<(), Box<dyn std::error::Error>>
{
    struct Report;
    let desk = dispatch::module()
        .with_named("report", provide(|_: Option<&Banner>| Report))?
        .require::<Report>();
    let app = kor::app!()?.with_named("desk", desk)?.build()?;
    let facts = app.explain();
    let report = facts.why("desk/report")?;
    let edge = facts
        .edges()
        .iter()
        .find(|e| e.output == report.provider.id)
        .unwrap();
    assert!(edge.resolved && edge.optional);
    assert_eq!(
        facts
            .modules()
            .query(|m| m.participation == Participation::Explicit)
            .count()?,
        1
    );
    assert!(report.opaque && report.dependency.is_none());
    if cfg!(feature = "custom") {
        assert_eq!(edge.providers.len(), 1);
        let banner = &facts.providers()[edge.providers[0]];
        assert_eq!(banner.dependency.as_deref(), Some("studio-kor-console"));
        let console = facts.why("studio-kor-console")?;
        assert_eq!(banner.module, console.provider.id);
        let module = facts
            .modules()
            .iter()
            .find(|m| Some(m.id) == banner.module)
            .unwrap();
        assert_eq!(module.package.as_deref(), Some("studio-kor-console"));
        assert_eq!(module.participation, Participation::Dependency);
        let impact = facts.without("studio-kor-console")?;
        assert_eq!(impact.len(), 2);
        assert_eq!(impact.query(|i| i.blocked).count()?, 0);
    } else {
        assert!(edge.providers.is_empty());
        assert!(facts.why("studio-kor-console").is_err());
    }
    Ok(())
}
