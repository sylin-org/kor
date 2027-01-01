//! Static startup information and rendering. The host chooses where to show it.
use std::fmt;

use crate::{App, CompositionError, ModuleDescriptor, ModuleInfo};

/// A contributor can offer a section as an ordinary installed value.
/// Supply only content intended for startup output.
#[derive(Clone, Debug)]
pub struct BootSection {
    pub title: &'static str,
    pub text: String,
}

/// An optional replacement for the launcher's plain text rendering.
/// Install the value directly with `.with(Banner(render))`.
pub struct Banner(pub fn(&BootReport) -> String);

/// An owned snapshot of the application's public startup information.
#[derive(Clone, Debug)]
pub struct BootReport {
    pub application: ModuleDescriptor,
    pub modules: Vec<ModuleInfo>,
    pub sections: Vec<BootSection>,
}

impl App {
    /// Capture visible literal and assembled sections in declaration order.
    /// This runs no providers or listeners and makes no readiness claim.
    pub fn report(&self) -> BootReport {
        BootReport {
            application: self.app().root.descriptor(),
            modules: self.modules(),
            sections: self
                .app()
                .root
                .walk(false, |item, _| {
                    item.value
                        .downcast_ref::<BootSection>()
                        .or_else(|| item.value.downcast_ref::<crate::Provider>()?.assembled())
                })
                .filter(|s| !s.text.trim().is_empty())
                .cloned()
                .collect(),
        }
    }

    /// Render the report with the selected banner. Resolve the choice without
    /// invoking a provider or polling a managed owner's status.
    pub fn banner(&self) -> Result<String, CompositionError> {
        let choice = self.bind(|_: Option<&Banner>| ())?;
        let report = self.report();
        match choice
            .dependencies()
            .iter()
            .find_map(|d| d.installation.as_ref())
        {
            None => Ok(report.to_string()),
            Some(item) => {
                let renderer =
                    item.value::<Banner>()
                        .ok_or_else(|| CompositionError::WrongType {
                            name: "startup banner".into(),
                            expected: "an installed Banner value",
                            actual: item.declaration.rust_type,
                            origin: item.origin(),
                        })?;
                Ok((renderer.0)(&report))
            }
        }
    }
}

impl fmt::Display for BootReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(name) = self.application.name {
            write!(f, "{name}")?;
            if let Some(version) = self.application.version {
                write!(f, " {version}")?;
            }
            writeln!(f)?;
        }
        let count = self.modules.len();
        writeln!(
            f,
            "{count} module{} loaded",
            if count == 1 { "" } else { "s" }
        )?;
        for module in &self.modules {
            match (module.name.as_deref(), module.branch.as_deref()) {
                (Some(name), Some(alias)) if alias != name => write!(f, "  {name} ({alias})")?,
                (Some(label), _) | (_, Some(label)) => write!(f, "  {label}")?,
                (None, None) => write!(f, "  Unnamed module")?,
            }
            if let Some(version) = &module.version {
                write!(f, " {version}")?;
            }
            if let Some(text) = &module.description {
                write!(f, "  {text}")?;
            }
            writeln!(f)?;
        }
        for section in &self.sections {
            writeln!(f, "{}\n{}", section.title, section.text)?;
        }
        Ok(())
    }
}
