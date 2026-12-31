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

#[entity]
impl Ticket {
    pub fn assigned(&self) -> bool {
        self.stage == Stage::Assigned
    }

    pub fn needs_attention(&self) -> bool {
        self.stage == Stage::Triage && self.priority >= 8
    }

    /// An assigned ticket must name its owner.
    #[must]
    fn assigned_has_owner(&self) -> bool {
        !self.assigned() || self.assignee.is_some()
    }
}

impl Ticket {
    pub fn assign(&mut self, agent: &Agent) {
        self.assignee = Some(agent.id);
        self.stage = Stage::Assigned;
    }
}
