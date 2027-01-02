#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use kor::Module;
use kor_data::suffix;

/// Give each training exercise a separate workspace. Reopening the same
/// exercise continues from the previous run.
pub struct Rehearsal(String);

pub fn rehearsals() -> Module {
    Module::new().with(suffix(|run: &Rehearsal| Some(&run.0)))
}

pub fn exercise(id: u64) -> Rehearsal {
    Rehearsal(format!("exercise{id}"))
}
