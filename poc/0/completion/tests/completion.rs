#![forbid(unsafe_code)]

use linqr::Uuid;
use linqr::policy::{Rejected, RuleSeverity};
use linqr::prelude::LinqSource;
use p1_completion::rules;
use p1_domain::{Todo, TodoId};

fn todo(id: u128, title: &str, done: bool) -> Todo {
    Todo {
        id: TodoId(Uuid::from_u128(id)),
        title: title.into(),
        done,
    }
}

#[test]
fn one_rule_checks_proposals_and_finds_existing_violations() {
    let policy = rules().unwrap();
    assert_eq!(policy.len(), 1);
    let rows = vec![
        todo(1, "", false),
        todo(2, "Review", false),
        todo(3, "", true),
        todo(4, "Ship", true),
        todo(5, " ", true),
    ];
    let rule = policy.rule("completed_title").unwrap();
    for (row, expected) in rows.iter().zip([true, true, false, true, true]) {
        assert_eq!(rule.matches(row).unwrap(), expected);
        assert_eq!(policy.validate(row).is_ok(), expected);
    }
    let failures = rows.audit(&policy).unwrap();
    assert_eq!(failures.len(), 1);
    let (failed, violations) = &failures[0];
    assert_eq!(failed.id, rows[2].id);
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].code, "completed_title");
    assert_eq!(violations[0].severity, RuleSeverity::Must);
}

#[test]
fn a_rejected_todo_can_be_corrected_and_resubmitted() {
    let policy = rules().unwrap();
    let proposal = todo(42, "", true);
    let id = proposal.id;
    let Err(Rejected::Violations {
        mut value,
        violations,
    }) = policy.validate(proposal)
    else {
        panic!("expected a missing title")
    };
    assert_eq!(violations[0].code, "completed_title");
    assert!(value.done && value.title.is_empty());
    value.title = "Sent the report".into();
    let accepted = policy.validate(value).unwrap();
    assert_eq!(accepted.id, id);
    assert_eq!(accepted.title, "Sent the report");
}
