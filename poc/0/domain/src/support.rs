//! The support guide's domain, usable before a host or store exists.
use kor::prelude::*;

#[value]
pub enum Stage {
    Triage,
    Assigned,
    Resolved,
}

#[entity]
pub struct Agent {
    pub name: String,
    pub on_shift: bool,
    pub capacity: u64,
}

#[entity]
pub struct Ticket {
    pub subject: String,
    #[protected]
    pub description: String,
    pub priority: u8,
    pub stage: Stage,
    pub assignee: Option<Id<Agent>>,
}

impl Ticket {
    pub fn needs_attention(&self) -> bool {
        self.stage == Stage::Triage && self.priority >= 8
    }

    pub fn assign(&mut self, agent: &Agent) {
        self.assignee = Some(agent.id);
        self.stage = Stage::Assigned;
    }
}
