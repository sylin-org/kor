use std::any::{Any, TypeId, type_name};
use std::collections::HashMap;
use std::panic::Location;
use std::sync::Arc;

use super::{Deployment, Resolved, Setting, SettingError, SettingSource};
use crate::{AppBuilder, Module, Scope, ScopeInput};

type Value = Arc<dyn Any + Send + Sync>;
type Site = &'static Location<'static>;
type Parser = dyn Fn(&str) -> Option<Value> + Send + Sync;

/// A setting offered to consumers as its ordinary Rust value.
#[must_use]
pub struct SettingOffer {
    pub(crate) id: TypeId,
    pub(crate) name: &'static str,
    key: &'static str,
    value: Value,
    pinned_at: Option<Site>,
    parse: Box<Parser>,
}

impl<T: Any + Send + Sync> Setting<T> {
    /// Offer `&T` as a dependency with `.with(MY_SETTING.offer())`.
    /// Give unrelated settings distinct Rust types, even for two booleans.
    /// The deployment key and source remain available for inspection.
    pub fn offer(self) -> SettingOffer {
        SettingOffer {
            id: TypeId::of::<T>(),
            name: type_name::<T>(),
            key: self.key,
            value: Arc::new(self.value),
            pinned_at: self.pinned_at,
            parse: Box::new(move |s| (self.parse)(s).map(|value| Arc::new(value) as Value)),
        }
    }
}

#[derive(Default)]
pub(crate) struct Config {
    deployment: Option<Deployment>,
    pins: HashMap<(TypeId, &'static str), (Value, Site)>,
}

impl Module {
    /// Supply a deployment snapshot for settings in this subtree.
    /// A more specific snapshot replaces the inherited snapshot.
    pub fn deployment(mut self, inputs: Deployment) -> Self {
        self.config.deployment = Some(inputs);
        self
    }

    /// Override the matching setting in this subtree. An enclosing application
    /// choice takes precedence over a reusable module's own pin.
    #[track_caller]
    pub fn pin<T: Any + Send + Sync>(mut self, setting: Setting<T>, value: T) -> Self {
        self.config.pins.insert(
            (TypeId::of::<T>(), setting.key),
            (Arc::new(value), Location::caller()),
        );
        self
    }
}

impl AppBuilder {
    /// Supply the root deployment snapshot.
    pub fn deployment(mut self, inputs: Deployment) -> Self {
        self.root = self.root.deployment(inputs);
        self
    }

    /// Choose a value for this setting across this application.
    #[track_caller]
    pub fn pin<T: Any + Send + Sync>(mut self, setting: Setting<T>, value: T) -> Self {
        self.root = self.root.pin(setting, value);
        self
    }
}

/// A scoped contribution to an existing typed setting.
#[must_use]
pub struct SettingOverride {
    pub(crate) target: TypeId,
    pub(crate) key: &'static str,
    pub(crate) read: ScopeInput<Option<Value>>,
}

impl SettingOverride {
    /// Re-read a changing input whenever the setting is used.
    pub fn live(mut self) -> Self {
        self.read = self.read.live();
        self
    }
}

impl<T: Any + Send + Sync> Setting<T> {
    /// Supply a scoped choice. An omitted value keeps the host's setting.
    pub fn from<I: Any + Send + Sync, V: Into<T>>(
        self,
        select: impl Fn(&I) -> Option<V> + Send + Sync + 'static,
    ) -> SettingOverride {
        SettingOverride {
            target: TypeId::of::<T>(),
            key: self.key,
            read: ScopeInput::new(move |input: &I| {
                select(input).map(|v| Arc::new(v.into()) as Value)
            }),
        }
    }

    /// Resolve this public setting in the running host. Debug output omits the value.
    pub fn current(&self) -> Result<Resolved<Arc<T>>, SettingError> {
        let key = self.key;
        let scope = Scope::current().map_err(|_| SettingError::Missing { key })?;
        let mut choices = scope
            .root_facts()
            .iter()
            .filter_map(|f| f.downcast_ref::<InstalledSetting>())
            .filter(|choice| choice.key == key && choice.value.is::<T>());
        let setting = choices.next().ok_or(SettingError::Missing { key })?;
        if choices.next().is_some() {
            return Err(SettingError::Conflict { key });
        }
        let (value, source) = setting.in_scope(&scope);
        Ok(Resolved {
            key,
            source,
            value: value.downcast().expect("checked setting type"),
        })
    }
}

pub(crate) struct InstalledSetting {
    pub(crate) supplier: Option<(usize, ScopeInput<Option<Value>>)>,
    pub(crate) value: Value,
    pub(crate) key: &'static str,
    pub(crate) source: SettingSource,
    pub(crate) pinned_at: Option<Site>,
}

impl SettingOffer {
    pub(crate) fn resolve<'a>(
        &self,
        scopes: impl Iterator<Item = &'a Config>,
    ) -> Result<InstalledSetting, SettingError> {
        let key = self.key;
        let mut deployment = None;
        // The first enclosing pin wins. Never parse an overridden value.
        for scope in scopes {
            if let Some((value, site)) = scope.pins.get(&(self.id, key)) {
                return Ok(InstalledSetting {
                    supplier: None,
                    value: value.clone(),
                    key,
                    source: SettingSource::Application,
                    pinned_at: Some(*site),
                });
            }
            deployment = scope.deployment.as_ref().or(deployment);
        }
        let (value, source) = if self.pinned_at.is_some() {
            (self.value.clone(), SettingSource::Application)
        } else if let Some(inputs) = deployment
            && let Some(choice) = inputs.read(key, self.name, &self.parse)?
        {
            choice
        } else {
            (self.value.clone(), SettingSource::Convention)
        };
        Ok(InstalledSetting {
            supplier: None,
            value,
            key,
            source,
            pinned_at: self.pinned_at,
        })
    }
}

impl InstalledSetting {
    pub(crate) fn in_scope(&self, scope: &Scope) -> (Value, SettingSource) {
        if let Some((id, read)) = &self.supplier
            && let Ok(choice) = read.in_scope(scope)
            && let Some(value) = choice.as_ref()
        {
            return (value.clone(), SettingSource::Contributor { id: *id });
        }
        (self.value.clone(), self.source)
    }
}
