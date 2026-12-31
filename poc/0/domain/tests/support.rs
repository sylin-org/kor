#![forbid(unsafe_code)]

use kor::prelude::*;
use p1_domain::support::{Agent, Stage, Ticket};

#[value]
#[derive(Debug, Clone, Default)]
#[linqr(rename_all = "lowercase")]
enum Channel {
    #[default]
    Web,
    Mail,
}

#[test]
fn enum_defaults_coexist_with_an_authors_derives_and_symbol_names() {
    use kor::linqr::entity::QueryableEnum;
    assert_eq!(Channel::default(), Channel::Web);
    assert_eq!(Channel::VARIANTS, &["web", "mail"]);
}

#[test]
fn assign_a_ticket_before_either_record_is_saved() -> Result<(), kor::linqr::EvalError> {
    let sam = new!(Agent {
        name: "Sam".into(),
        on_shift: true,
        capacity: 1
    });
    let mut ticket = new!(Ticket {
        subject: "Login failure".into(),
        description: "Cannot sign in after rotation".into(),
        priority: 9,
        stage: Stage::Triage,
        assignee: None
    });
    let id = ticket.id;
    assert!(ticket.needs_attention());
    let attention = Ticket::rule(|t| t.needs_attention());
    assert!(attention.matches(&ticket)?);
    assert!(Ticket::is_protected(&["description"]));
    assert!(!Ticket::is_protected(&["subject"]));

    ticket.assign(&sam);
    assert_eq!(ticket.id, id);
    assert_eq!(ticket.assignee, Some(sam.id));
    assert_eq!(ticket.stage, Stage::Assigned);
    assert!(!ticket.needs_attention());
    assert!(!attention.matches(&ticket)?);
    let queue = vec![ticket];
    assert_eq!(queue.query(|t| t.assigned()).count()?, 1);
    assert_eq!(queue.query(|t| t.needs_attention()).count()?, 0);
    assert_eq!(queue.query(|t| t.stage == Stage::Resolved).count()?, 0);
    Ok(())
}
