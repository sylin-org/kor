#![forbid(unsafe_code)]

use linqr::LinqSource;
use p1_domain::TicketId;
use p1_staffing::{Agent, AgentId, Ticket, staffing};

#[test]
fn the_assignee_supplies_the_slot_even_when_someone_else_reported_the_ticket() {
    let limit = staffing().unwrap();
    assert_eq!(limit.owner(), Ticket::F_ASSIGNEE);
    assert_eq!(limit.capacity(), Agent::F_CAPACITY);
    assert!(limit.rows().mentions(Ticket::F_ASSIGNED));
    assert!(!limit.rows().mentions(Ticket::F_REPORTER));

    let owner = AgentId::fresh();
    let reporter = AgentId::fresh();
    let ticket = |subject: &str, assigned| Ticket {
        id: TicketId::fresh(),
        subject: subject.into(),
        assigned,
        assignee: Some(owner),
        reporter: Some(reporter),
    };
    let tickets = vec![ticket("Resolved", false), ticket("Open", true)];
    let counted = tickets.query(limit.rows().test()).all().unwrap();
    assert_eq!(counted.len(), 1);
    assert_eq!(counted[0].subject, "Open");
}
