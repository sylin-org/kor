#![forbid(unsafe_code)]

use commands::{Command, Commands, Conflict};
use kor::{Module, acquire};

/// A host can retain a non-empty set of commands at explicit startup.
pub fn at_startup() -> Module {
    fn collect(commands: Vec<&Command>) -> Result<Commands, Conflict> {
        Commands::collect(commands)
    }
    Module::new().with(acquire(collect)).on_start::<Commands>()
}
