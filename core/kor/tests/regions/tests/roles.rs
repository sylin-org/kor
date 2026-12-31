#![forbid(unsafe_code)]

use std::error::Error;
use std::sync::Arc;

use accounting::Entries;
use kor::{App, ModuleDescriptor};
use regions::journal::{self, Balance, OpeningBalance, Post};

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

#[test]
fn each_branch_supplies_one_private_input_to_its_three_roles() -> Result<(), Box<dyn Error>> {
    let branch = |amount| journal::module().local_named("opening", OpeningBalance(amount));
    let app = App::builder()
        .with_named("east", branch(100)?)?
        .with_named("west", branch(250)?)?
        .defer::<Arc<dyn Post>>()
        .require_all::<Arc<dyn Balance>>()
        .require_all::<Arc<dyn Entries>>()
        .build()?;

    let facts = app.explain();
    let inputs = app.of::<OpeningBalance>().consumers();
    assert_eq!(inputs.len(), 2);
    for name in ["east/opening", "west/opening"] {
        let opening = facts.why(name)?.provider.id.unwrap();
        let input = inputs
            .iter()
            .find(|edge| edge.providers == [opening])
            .unwrap();
        assert!(input.optional && input.resolved);
        let owner = input.output.unwrap();
        let rows = facts.providers();
        assert_eq!(rows[owner].resource.unwrap().phase, kor::Phase::Idle);
        assert_eq!(
            rows.iter()
                .filter(|r| r.owner == Some(owner) && r.provider.id != Some(owner))
                .count(),
            3
        );
    }

    let totals =
        |balances: Vec<&Arc<dyn Balance>>| balances.iter().map(|b| b.balance()).collect::<Vec<_>>();
    let counts =
        |journals: Vec<&Arc<dyn Entries>>| journals.iter().map(|j| j.entries()).collect::<Vec<_>>();
    assert_eq!(app.run(totals)?, [100, 250]);
    assert_eq!(app.run(counts)?, [0, 0]);
    app.select::<Arc<dyn Post>>("west")?
        .run(|p: &Arc<dyn Post>| p.post(-12))?;
    assert_eq!(app.run(totals)?, [100, 238]);
    assert_eq!(app.run(counts)?, [0, 1]);
    Ok(())
}
