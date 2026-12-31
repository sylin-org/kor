#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use kor::prelude::*;

#[entity]
pub struct Todo {
    pub title: String,
    pub done: bool,
}

impl Todo {
    pub fn pending() -> linqr::Rule<Self> {
        Self::rule(|todo| !todo.done)
    }
}

#[entity]
pub struct Country {
    #[key]
    pub code: String,
    pub name: String,
}
