#![forbid(unsafe_code)]

//! This is the one contributor that knows which models belong to a branch.
use p1_branches::branches;
use p1_domain::{Agent, Ticket};

pub fn module() -> kor::Module {
    kor::Module::new()
        .with(branches::<Agent>())
        .with(branches::<Ticket>())
}
