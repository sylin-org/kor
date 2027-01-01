use std::fmt;
use std::panic::Location;

impl crate::AppBuilder {
    pub(crate) fn segments<'a>(
        &'a self,
        path: &'a [usize],
    ) -> impl Iterator<Item = Option<&'a str>> {
        (1..=path.len()).map(move |i| self.root.at(&path[..i]).name.as_deref())
    }

    // Unlike a lookup address, a failure can point through unnamed ancestors.
    // Resolve the label only when reporting an error, even during catalog assembly.
    pub(crate) fn diagnostic_label(&self, path: &[usize]) -> String {
        if path.is_empty() {
            return "the application root".into();
        }
        self.segments(path)
            .zip(path)
            .map(|(name, index)| name.map_or_else(|| format!("<unnamed {index}>"), str::to_owned))
            .collect::<Vec<_>>()
            .join("/")
    }
}

/// A conflict while composing a module, looking up a value or binding a consumer.
#[derive(Debug)]
#[non_exhaustive]
pub enum CompositionError {
    /// A root context request selected a source other than an assembly.
    NotAssembly { input: &'static str },
    /// The application already supplies an explicit root fact of this type.
    ConflictingContext { input: &'static str },
    /// A contributor rejected its visible declarations during build.
    Assembly {
        output: &'static str,
        address: String,
        origin: &'static Location<'static>,
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    /// This host is no longer admitting work.
    Closed,
    /// A host must own this resource before its first use.
    NeedsHost { input: &'static str },
    /// A resource built from other inputs is installed during startup.
    NeedsStartup { input: &'static str },
    /// A declared setting could not be resolved in its installation.
    Setting {
        path: Vec<usize>,
        /// Display label, including unnamed positions when necessary.
        address: String,
        origin: &'static Location<'static>,
        source: crate::SettingError,
    },
    /// No visible, addressable candidate could satisfy a deferred request.
    NoViableChoice {
        input: &'static str,
        reasons: Vec<String>,
    },
    /// A plain binding cannot report a failed resource acquisition.
    RequiresAcquisition {
        input: &'static str,
        provider: String,
    },
    /// A fixed requirement failed. The cause retains the dependency chain.
    Requirement {
        input: &'static str,
        origin: &'static Location<'static>,
        via: Vec<String>,
        cause: Box<CompositionError>,
    },
    /// A named branch does not contain exactly one source of the requested type.
    InvalidSelection {
        input: &'static str,
        name: String,
        origin: &'static Location<'static>,
        candidates: Vec<String>,
    },
    /// Two application choices disagree about the same single input.
    ConflictingSelection {
        input: &'static str,
        first: &'static Location<'static>,
        second: &'static Location<'static>,
    },
    /// This input still requires a call-specific choice.
    Unresolved { path: Vec<&'static str> },
    /// Only a deferred single input can be selected at call time.
    NotDeferred(&'static str),
    /// This call already has a choice for the given input.
    AlreadySelected(&'static str),
    /// A required input was absent. The path starts at the requesting function.
    MissingDependency { path: Vec<&'static str> },
    /// More than one installation supplies this input.
    AmbiguousDependency {
        path: Vec<&'static str>,
        candidates: Vec<String>,
    },
    /// A closed loop of dependencies, including the repeated type.
    DependencyCycle { path: Vec<&'static str> },
    /// Two declarations claimed the same name in one group.
    DuplicateName {
        name: String,
        first: &'static Location<'static>,
        second: &'static Location<'static>,
    },
    /// Each local name must identify exactly one path segment.
    InvalidName {
        name: String,
        origin: &'static Location<'static>,
    },
    /// No declaration of the requested type exists in this subtree.
    MissingType(&'static str),
    /// More than one declaration matches the requested type.
    AmbiguousType(&'static str),
    /// The selected group does not declare this name.
    MissingName(String),
    /// The name exists but the declaration has another type.
    WrongType {
        name: String,
        expected: &'static str,
        actual: &'static str,
        origin: &'static Location<'static>,
    },
}

impl fmt::Display for CompositionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAssembly { input } => {
                write!(f, "Choose an assembly of {input} for context_from.")
            }
            Self::ConflictingContext { input } => {
                write!(
                    f,
                    "Choose either context or context_from for root fact {input}."
                )
            }
            Self::Assembly {
                output,
                address,
                origin,
                ..
            } => {
                write!(
                    f,
                    "Could not assemble {output} in {address} ({origin}). Check the contributor's declarations."
                )
            }
            Self::Closed => {
                f.write_str("Host shutdown has begun. Use a running host for new work.")
            }
            Self::NeedsHost { input } => {
                write!(f, "Call app.build() before using {input}.")
            }
            Self::NeedsStartup { input } => {
                write!(f, "Call app.start() before using managed {input}.")
            }
            Self::Setting {
                address,
                origin,
                source,
                ..
            } => {
                write!(f, "Setting in {address} ({origin}). {source}")
            }
            Self::NoViableChoice { input, reasons } => {
                write!(
                    f,
                    "No viable choice for {input}. Install a visible named provider with all its inputs."
                )?;
                for reason in reasons {
                    write!(f, " {reason}")?;
                }
                Ok(())
            }
            Self::RequiresAcquisition { input, provider } => write!(
                f,
                "Acquiring {input} from {provider} can fail. Use app.run(...) or run the selected call."
            ),
            Self::Requirement {
                input,
                origin,
                via,
                cause,
            } => {
                write!(f, "Required {input} at {origin}")?;
                for provider in via {
                    write!(f, " via {provider}")?;
                }
                write!(f, ". {cause}")
            }
            Self::InvalidSelection {
                input,
                name,
                origin,
                candidates,
            } => {
                write!(f, "Selected {name:?} for {input} at {origin}. ")?;
                if candidates.is_empty() {
                    write!(f, "Choose a visible named path that supplies {input}.")
                } else {
                    write!(
                        f,
                        "Multiple matches ({}). Supply one {input} in that branch.",
                        candidates.join(", ")
                    )
                }
            }
            Self::ConflictingSelection {
                input,
                first,
                second,
            } => write!(
                f,
                "Conflicting choices for {input} at {first} and {second}. Choose one source or defer the choice."
            ),
            Self::Unresolved { path } => write!(
                f,
                "Deferred input along {}. Select it for this call or fix the choice before building.",
                path.join(" -> ")
            ),
            Self::NotDeferred(t) => write!(
                f,
                "No open choice for {t}. Defer it when composing the app to allow a call-specific selection."
            ),
            Self::AlreadySelected(t) => write!(
                f,
                "This call already selected {t}. Start a new call to make another choice."
            ),
            Self::MissingDependency { path } => write!(
                f,
                "Missing input along {}. Install the missing value or a provider for it.",
                path.join(" -> ")
            ),
            Self::AmbiguousDependency { path, candidates } => write!(
                f,
                "Multiple inputs along {} ({}). Supply one matching value or provider.",
                path.join(" -> "),
                candidates.join(", ")
            ),
            Self::DependencyCycle { path } => write!(
                f,
                "Dependency cycle {}. Replace one provider in the loop with a direct value.",
                path.join(" -> ")
            ),
            Self::InvalidName { name, origin } => write!(
                f,
                "Invalid name {name:?} at {origin}. Use a nonempty name without '/'."
            ),
            Self::DuplicateName {
                name,
                first,
                second,
            } => write!(
                f,
                "{name:?} was declared at {first} and {second}. Give these siblings distinct names."
            ),
            Self::MissingType(t) => write!(f, "No {t} found. Add one to this composition."),
            Self::AmbiguousType(t) => write!(
                f,
                "Multiple {t} values found. Select a named child or a narrower module."
            ),
            Self::MissingName(name) => write!(
                f,
                "No child named {name:?} in this group. Check the name and its parent."
            ),
            Self::WrongType {
                name,
                expected,
                actual,
                origin,
            } => write!(
                f,
                "{name:?} at {origin} provides {actual}. Request that type or select a child providing {expected}."
            ),
        }
    }
}

impl std::error::Error for CompositionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Assembly { source, .. } => Some(source.as_ref()),
            Self::Setting { source, .. } => Some(source),
            Self::Requirement { cause, .. } => Some(cause.as_ref()),
            _ => None,
        }
    }
}
