#![forbid(unsafe_code)]

use kor::{Contribution, Provider, ScopeError, assemble};
use std::collections::BTreeMap;
use std::panic::Location;

pub struct Region(pub &'static str);

#[derive(Clone, Copy, Debug)]
pub struct Command {
    pub verb: &'static str,
    pub run: fn(u64) -> Result<String, ScopeError>,
    pub origin: &'static Location<'static>,
}

impl Command {
    #[track_caller]
    pub fn new(verb: &'static str, run: fn(u64) -> Result<String, ScopeError>) -> Self {
        Self {
            verb,
            run,
            origin: Location::caller(),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Conflict {
    pub verb: &'static str,
    pub first: &'static Location<'static>,
    pub second: &'static Location<'static>,
}

impl std::fmt::Display for Conflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Command {:?} was declared at {} and {}.",
            self.verb, self.first, self.second
        )
    }
}
impl std::error::Error for Conflict {}

#[derive(Debug)]
pub struct Commands(BTreeMap<&'static str, Command>);

/// Build one table from the commands visible to this installation.
pub fn table() -> Provider {
    fn collect(parts: &[Contribution<'_, Command>]) -> Result<Commands, Conflict> {
        // Two placements of the same literal have different installation sites.
        Commands::merge(parts.iter().map(|part| Command {
            origin: part.origin,
            ..*part.value
        }))
    }

    assemble(collect)
}

impl Commands {
    pub fn collect<'a>(commands: impl IntoIterator<Item = &'a Command>) -> Result<Self, Conflict> {
        Self::merge(commands.into_iter().copied())
    }

    fn merge(commands: impl Iterator<Item = Command>) -> Result<Self, Conflict> {
        let mut table = BTreeMap::new();
        for command in commands {
            if let Some(previous) = table.insert(command.verb, command) {
                return Err(Conflict {
                    verb: command.verb,
                    first: previous.origin,
                    second: command.origin,
                });
            }
        }
        Ok(Self(table))
    }

    pub fn get(&self, verb: &str) -> Option<&Command> {
        self.0.get(verb)
    }

    pub fn verbs(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.0.keys().copied()
    }
}
