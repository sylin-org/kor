#![forbid(unsafe_code)]

use commands::{Command, Region};
use kor::{Module, Scope, ScopeError};

pub fn path(id: u64) -> Result<String, ScopeError> {
    let region = Scope::get::<Region>()?;
    Ok(format!("{}/records/{id}.json", region.0))
}

pub fn module() -> Module {
    Module::new().with(Command::new("path", path))
}
