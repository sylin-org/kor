//! Descriptions belong to declarations. Only a validated host can say what loaded.
use crate::{App, AppBuilder, Module, Visibility};

/// Optional display data. Empty fields remain empty on the declaration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModuleDescriptor {
    pub name: Option<&'static str>,
    pub version: Option<&'static str>,
    pub description: Option<&'static str>,
    pub authors: Option<&'static str>,
    pub homepage: Option<&'static str>,
    pub documentation: Option<&'static str>,
    pub license: Option<&'static str>,
}

impl ModuleDescriptor {
    pub const EMPTY: Self = Self {
        name: None,
        version: None,
        description: None,
        authors: None,
        homepage: None,
        documentation: None,
        license: None,
    };
}

/// Capture Cargo metadata in the package that owns the module.
/// A consumer's version must never stand in for a dependency's version.
#[macro_export]
macro_rules! package {
    () => {{
        let field = |value: &'static str| (!value.is_empty()).then_some(value);
        $crate::ModuleDescriptor {
            name: field(env!("CARGO_PKG_NAME")),
            version: field(env!("CARGO_PKG_VERSION")),
            description: field(env!("CARGO_PKG_DESCRIPTION")),
            authors: field(env!("CARGO_PKG_AUTHORS")),
            homepage: field(env!("CARGO_PKG_HOMEPAGE")),
            documentation: None,
            license: field(env!("CARGO_PKG_LICENSE")),
        }
    }};
}

#[derive(Default)]
pub(crate) struct Metadata {
    descriptor: ModuleDescriptor,
    package: ModuleDescriptor,
    dependency: Option<&'static str>,
}

impl Module {
    fn metadata_mut(&mut self) -> &mut Metadata {
        self.metadata.get_or_insert_with(Default::default)
    }

    /// Override display fields without changing package identity or selection.
    pub fn describe(mut self, descriptor: ModuleDescriptor) -> Self {
        self.metadata_mut().descriptor = descriptor;
        self
    }

    /// Attach the defining crate's Cargo metadata with `.package(kor::package!())`.
    pub fn package(mut self, package: ModuleDescriptor) -> Self {
        self.metadata_mut().package = package;
        self
    }

    /// Read the original, unfilled description, even before composition.
    pub fn descriptor(&self) -> ModuleDescriptor {
        self.metadata
            .as_ref()
            .map(|m| m.descriptor)
            .unwrap_or_default()
    }

    /// Preserve the host's local Cargo key independently of any display name.
    #[doc(hidden)]
    pub fn from_dependency(key: &'static str, mut module: Self) -> Self {
        module.metadata_mut().dependency = Some(key);
        module
    }
}

impl AppBuilder {
    /// Describe this application separately from the modules that it loads.
    pub fn describe(mut self, descriptor: ModuleDescriptor) -> Self {
        self.root = self.root.describe(descriptor);
        self
    }
}

/// How this placement joined its host.
#[derive(Clone, Copy, Debug, PartialEq, Eq, linqr::Queryable)]
pub enum Participation {
    Explicit,
    Dependency,
    Nested,
}

/// Structural facts about one installation. The host is outside the path.
#[derive(linqr::Queryable)]
pub struct InstallationInfo {
    /// Explicit name in the parent group, if any.
    pub name: Option<String>,
    /// Declared visibility. A local ancestor can also limit discovery.
    pub visibility: Visibility,
    /// Rust's diagnostic type name. Never use this as a persistent identity.
    pub rust_type: String,
    /// Zero-based child positions, starting at the root.
    pub path: Vec<usize>,
    /// A direct child has depth one.
    pub depth: usize,
}

/// One participating module. Paths and installation numbers refer to one app.
/// Only public descriptive data is copied. No settings or live handles are retained.
#[derive(Clone, Debug, linqr::Queryable)]
pub struct ModuleInfo {
    pub id: usize,
    pub path: Vec<usize>,
    pub visibility: Visibility,
    pub participation: Participation,
    /// Parent's local name, if any.
    pub branch: Option<String>,
    /// Alias in the requesting manifest, if this was a direct Cargo choice.
    pub dependency: Option<String>,
    pub package: Option<String>,
    pub package_version: Option<String>,
    /// Fields supplied explicitly. Other present display fields came from Cargo.
    pub overrides: Vec<String>,
    pub name: Option<String>,
    pub version: Option<String>,
    pub description: Option<String>,
    pub authors: Option<String>,
    pub homepage: Option<String>,
    pub documentation: Option<String>,
    pub license: Option<String>,
}

impl App {
    /// List the modules in this composition, once per placement. Reading this
    /// snapshot never calls providers, constructors or lifecycle hooks.
    pub fn modules(&self) -> Vec<ModuleInfo> {
        self.installations()
            .enumerate()
            .filter_map(|(id, item)| {
                let module = item.value::<Module>()?;
                let metadata = module.metadata.as_deref();
                let dependency = metadata.and_then(|m| m.dependency);
                let package = metadata.map(|m| m.package).unwrap_or_default();
                let descriptor = module.descriptor();
                let mut overrides = Vec::new();
                let mut display = |field: &str, explicit: Option<&str>, fallback: Option<&str>| {
                    if explicit.is_some() {
                        overrides.push(field.to_owned());
                    }
                    explicit.or(fallback).map(str::to_owned)
                };
                Some(ModuleInfo {
                    id,
                    participation: if dependency.is_some() {
                        Participation::Dependency
                    } else if item.path().len() == 1 {
                        Participation::Explicit
                    } else {
                        Participation::Nested
                    },
                    visibility: item.visibility(),
                    branch: item.name().map(str::to_owned),
                    path: item.path,
                    dependency: dependency.map(str::to_owned),
                    package: package.name.map(str::to_owned),
                    package_version: package.version.map(str::to_owned),
                    name: display("name", descriptor.name, package.name),
                    version: display("version", descriptor.version, package.version),
                    description: display(
                        "description",
                        descriptor.description,
                        package.description,
                    ),
                    authors: display("authors", descriptor.authors, package.authors),
                    homepage: display("homepage", descriptor.homepage, package.homepage),
                    documentation: display(
                        "documentation",
                        descriptor.documentation,
                        package.documentation,
                    ),
                    license: display("license", descriptor.license, package.license),
                    overrides,
                })
            })
            .collect()
    }
}
