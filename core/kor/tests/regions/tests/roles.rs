#![forbid(unsafe_code)]

use std::error::Error;
use std::sync::Arc;

use accounting::Entries;
use kor::{App, ModuleDescriptor};
use regions::journal::{self, Balance, Post};

fn summary(balance: &Arc<dyn Balance>, journal: &Arc<dyn Entries>) -> (i64, usize) {
    (balance.balance(), journal.entries())
}

#[test]
fn the_host_selects_a_branch_without_knowing_the_implementation() -> Result<(), Box<dyn Error>> {
    let east = journal::module();
    assert_eq!(east.descriptor(), ModuleDescriptor::EMPTY);
    let app = App::builder()
        .with_named("east", east)?
        .with_named("west", journal::module())?
        .defer::<Arc<dyn Post>>()
        .select::<Arc<dyn Balance>>("east")
        .select::<Arc<dyn Entries>>("east")
        .build()?;
    let rows = app.modules();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|m| m.package.as_deref() == Some("regions")));

    app.select::<Arc<dyn Post>>("east")?
        .run(|p: &Arc<dyn Post>| {
            p.post(20);
            p.post(-5);
        })?;
    app.select::<Arc<dyn Post>>("west")?
        .run(|p: &Arc<dyn Post>| p.post(8))?;
    assert_eq!(app.run(summary)?, (15, 2));
    assert_eq!(app.role::<dyn Entries>()?.entries(), 2);

    let other = App::builder().with(journal::module()).build()?;
    assert_eq!(other.run(summary)?, (0, 0));
    Ok(())
}
