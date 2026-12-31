#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use kor::{linqr::Rule, prelude::*};

pub mod support;

#[entity]
pub struct Todo {
    pub title: String,
    pub done: bool,
}

impl Todo {
    pub fn pending() -> Rule<Self> {
        Self::rule(|todo| !todo.done)
    }
}

#[entity]
pub struct Country {
    #[key]
    pub code: String,
    pub name: String,
}

#[entity]
pub struct Agent {
    pub name: String,
    pub capacity: u64,
}

#[entity]
pub struct Ticket {
    pub subject: String,
    pub assigned: bool,
    pub assignee: Option<Id<Agent>>,
    pub reporter: Option<Id<Agent>>,
}

impl Ticket {
    pub fn assigned() -> Rule<Self> {
        Self::rule(|ticket| ticket.assigned)
    }
}
