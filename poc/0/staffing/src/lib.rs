#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use kor_data::{CountLimit, LimitError, Record};
pub use p1_domain::{Agent, AgentId, Ticket};

/// Each assigned ticket uses one slot from its assignee's capacity.
pub fn staffing() -> Result<CountLimit<Agent, Ticket>, LimitError> {
    Agent::limit(Ticket::assigned(), |t| t.assignee, |a| a.capacity)
}
