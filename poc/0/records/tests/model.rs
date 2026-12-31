#![forbid(unsafe_code)]

use kor::{App, CompositionError, prelude::*};
use kor_data::{Manage, rules};
use linqr::policy::{Policy, RuleError};
use p1_domain::support::{Stage, Ticket};

fn host<T: Entity>(extra: Policy<T>) -> Result<App, CompositionError> {
    App::builder().manage::<T>().with(extra).build()
}

#[test]
fn generic_hosts_combine_the_same_model_with_independent_contributions() {
    let first = host(
        Policy::<Ticket>::new()
            .must("priority", "Rank the ticket", |t| t.priority > 0)
            .unwrap(),
    )
    .unwrap();
    let second = host(Policy::<Ticket>::new()).unwrap();
    let mut ticket = new!(Ticket {
        subject: "Access".into(),
        description: String::new(),
        priority: 0,
        stage: Stage::Assigned,
        assignee: None
    });
    for app in [&first, &second] {
        app.run(|| {
            let bound = rules::<Ticket>().unwrap();
            assert!(
                bound.rule("assigned_has_owner").is_some(),
                "lost the model invariant"
            );
            assert!(bound.validate(&ticket).is_err());
        })
        .unwrap();
    }
    ticket.stage = Stage::Triage;
    let accepts = || rules::<Ticket>().unwrap().validate(&ticket).is_ok();
    assert!(!first.run(accepts).unwrap());
    assert!(second.run(accepts).unwrap());
}

#[test]
fn a_duplicate_never_replaces_a_model_rule_or_panics_at_startup() {
    let code = Policy::<Ticket>::new()
        .warn("assigned_has_owner", "Set priority", |t| t.priority > 0)
        .unwrap();
    let predicate = Policy::<Ticket>::new()
        .must("owner", "Must name the agent", |t| {
            !t.assigned() || t.assignee.is_some()
        })
        .unwrap();
    for (extra, expected) in [
        (code, RuleError::DuplicateCode),
        (predicate, RuleError::DuplicatePredicate),
    ] {
        let Err(CompositionError::Assembly { source, .. }) = host(extra) else {
            panic!("lost a duplicate or its cause")
        };
        assert_eq!(source.downcast_ref::<RuleError>(), Some(&expected));
    }
}
