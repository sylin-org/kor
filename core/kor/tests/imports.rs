#![forbid(unsafe_code)]

// The application can import its own vocabulary alongside KoR's authoring API.
mod editor {
    #[derive(Debug, PartialEq)]
    pub enum Change {
        Entered,
        Modified,
        Exited,
    }
    pub struct Selection(pub Vec<Change>);
    pub struct Banner(pub &'static str);
}

use editor::Change::*;
use editor::*;
use kor::*;

#[test]
fn domain_names_and_the_framework_can_share_an_import_scope()
-> Result<(), Box<dyn std::error::Error>> {
    let app = App::builder()
        .with(Selection(vec![Entered, Modified, Exited]))
        .with(Banner("Draft"))
        .build()?;
    app.run(|history: &Selection, title: &Banner| {
        assert_eq!(history.0.last(), Some(&Change::Exited));
        assert_eq!(title.0, "Draft");
    })?;

    let facts: explain::Explanation = app.explain();
    assert_eq!(facts.providers().len(), 2);
    #[cfg(feature = "watch")]
    let _observer = app
        .watch(|c| c.required)
        .on(watch::Change::Entered, |_| {})?;
    #[cfg(feature = "report")]
    {
        let report: report::BootReport = app.report();
        assert!(report.sections.is_empty());
    }
    Ok(())
}
