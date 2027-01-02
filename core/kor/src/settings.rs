use std::any::type_name;
use std::collections::BTreeMap;
use std::fmt;
use std::panic::Location;
use std::str::FromStr;
use std::sync::Arc;

mod offer;
#[cfg(feature = "toml")]
mod toml;

pub(crate) use offer::{Config, InstalledSetting};
pub use offer::{SettingOffer, SettingOverride};

/// A contributor's stable key and typed convention. A pin applies to one use.
#[derive(Clone, Copy)]
#[must_use]
pub struct Setting<T> {
    key: &'static str,
    value: T,
    parse: fn(&str) -> Option<T>,
    pinned_at: Option<&'static Location<'static>>,
}

impl<T> Setting<T> {
    /// The key is public diagnostic metadata. Keep sensitive data in the value.
    pub const fn new(key: &'static str, convention: T) -> Self
    where
        T: FromStr,
    {
        Self::parse(key, convention, |s| s.parse().ok())
    }

    /// Choose a parser for a domain type without implementing `FromStr`.
    /// Return `None` for invalid text. Only an absent key permits a default.
    pub const fn parse(key: &'static str, convention: T, parse: fn(&str) -> Option<T>) -> Self {
        Self {
            key,
            value: convention,
            parse,
            pinned_at: None,
        }
    }

    /// Choose an application value, even if it equals the convention.
    #[track_caller]
    pub fn pin(self, value: T) -> Self {
        Self {
            value,
            pinned_at: Some(Location::caller()),
            ..self
        }
    }

    /// Resolve this binding. Only a selected deployment value needs parsing.
    pub fn resolve(self, deployment: &Deployment) -> Result<Resolved<T>, SettingError> {
        let key = self.key;
        let (value, source) = if self.pinned_at.is_some() {
            (self.value, SettingSource::Application)
        } else {
            deployment
                .read(key, type_name::<T>(), self.parse)?
                .unwrap_or((self.value, SettingSource::Convention))
        };
        Ok(Resolved { key, value, source })
    }
}

/// A snapshot of supplied inputs. No process environment or implicit file reads.
#[derive(Default, Clone)]
pub struct Deployment {
    inputs: Arc<BTreeMap<String, Input>>,
    prefix: String,
}

struct Input {
    // A table or list at a scalar key is present but cannot be parsed as text.
    text: Option<String>,
    line: Option<usize>,
    table: bool,
}

impl fmt::Debug for Deployment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Deployment").finish_non_exhaustive()
    }
}

impl Deployment {
    /// Start without any deployment choices.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reuse a section of this snapshot, preserving the original line numbers.
    /// A module's name never changes a setting's deployment key.
    pub fn section(&self, name: &str) -> Self {
        Self {
            inputs: self.inputs.clone(),
            prefix: format!("{}{name}.", self.prefix),
        }
    }

    fn read<T>(
        &self,
        key: &'static str,
        expected: &'static str,
        parse: impl Fn(&str) -> Option<T>,
    ) -> Result<Option<(T, SettingSource)>, SettingError> {
        let invalid = |line| SettingError::Invalid {
            key,
            line,
            expected,
        };
        let path;
        let key = if self.prefix.is_empty() {
            key
        } else {
            path = format!("{}{key}", self.prefix);
            &path
        };
        if let Some(input) = self.inputs.get(key) {
            let value = input
                .text
                .as_deref()
                .and_then(parse)
                .ok_or_else(|| invalid(input.line))?;
            return Ok(Some((
                value,
                SettingSource::Deployment { line: input.line },
            )));
        }

        // A scalar or list where a section belongs is malformed, not omitted.
        for (end, _) in key.match_indices('.') {
            if let Some(parent) = self.inputs.get(&key[..end])
                && !parent.table
            {
                return Err(invalid(parent.line));
            }
        }
        Ok(None)
    }
}

impl From<BTreeMap<String, String>> for Deployment {
    /// Use an existing set of exact keys and unparsed values from any source.
    fn from(values: BTreeMap<String, String>) -> Self {
        Self {
            inputs: values
                .into_iter()
                .map(|(key, text)| {
                    (
                        key,
                        Input {
                            text: Some(text),
                            line: None,
                            table: false,
                        },
                    )
                })
                .collect::<BTreeMap<_, _>>()
                .into(),
            prefix: String::new(),
        }
    }
}

/// The reason a particular value was selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingSource {
    /// No deployment input or application pin was present.
    Convention,
    /// The deployment supplied a value. File lines are one-based.
    Deployment { line: Option<usize> },
    /// The application explicitly pinned this binding.
    Application,
    /// Installation that supplied the effective value for this scope.
    Contributor { id: usize },
}

/// A decision that can be installed directly in an [`App`](crate::App) or module.
pub struct Resolved<T> {
    pub key: &'static str,
    pub source: SettingSource,
    pub value: T,
}

// Values can be credentials, and even a parser error can echo its input.
impl<T> fmt::Debug for Resolved<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Resolved")
            .field("key", &self.key)
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}

/// Failure to read a deployment or interpret the selected value.
#[derive(Debug)]
#[non_exhaustive]
pub enum SettingError {
    /// No matching public offer was installed in this host.
    Missing { key: &'static str },
    /// Multiple sources would silently make declaration order significant.
    Conflict { key: &'static str },
    /// A supplied value failed its owner's parser.
    Invalid {
        key: &'static str,
        line: Option<usize>,
        expected: &'static str,
    },
    /// An explicitly requested file could not be read as UTF-8.
    #[cfg(feature = "toml")]
    Read(std::io::ErrorKind),
    /// The document has invalid syntax or ambiguous keys.
    #[cfg(feature = "toml")]
    Document { line: Option<usize> },
}

impl fmt::Display for SettingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing { key } => write!(f, "No setting {key:?} in the current application."),
            Self::Conflict { key } => {
                write!(f, "Multiple sources for setting {key:?}. Choose one.")
            }
            Self::Invalid {
                key,
                line,
                expected,
            } => {
                write!(f, "Invalid deployment setting {key:?}")?;
                if let Some(line) = line {
                    write!(f, " on line {line}")?;
                }
                write!(f, ". Supply a valid {expected} or omit the setting.")
            }
            #[cfg(feature = "toml")]
            Self::Read(kind) => write!(
                f,
                "Cannot read settings ({kind}). Check the file and its encoding."
            ),
            #[cfg(feature = "toml")]
            Self::Document { line } => {
                write!(f, "Invalid TOML settings")?;
                if let Some(line) = line {
                    write!(f, " on line {line}")?;
                }
                write!(f, ". Check syntax and use distinct dotted keys.")
            }
        }
    }
}

impl std::error::Error for SettingError {}
