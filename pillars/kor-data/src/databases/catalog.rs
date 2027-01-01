//! An owner can inspect a location without acquiring a record or requesting a
//! member's identity. Keep these inputs out of the scope used for live reads.
use super::{Databases, Instance, Model};
use crate::provider::{Catalog, Partition};
use crate::route::{Sources, decide};
use crate::{Entity, Error, Store, container, rules};
use kor::Scope;
use linqr::policy::Policy;
use std::sync::Arc;

impl<T: Entity> Sources<T> {
    fn configured(&self) -> Result<&Model<T>, Error> {
        match self {
            Self::Configured(model) => Ok(model),
            _ => Err(Error::NoSource),
        }
    }
}

impl Databases {
    /// Check the current partition on every active location in one inventory
    /// snapshot. Never provision on this path. A dynamic placement requires
    /// explicit coverage via `at`. An empty inventory cannot pass.
    pub async fn verify<T: Entity>(&self) -> Result<(), Error> {
        let active = self.inventory.read().unwrap().active.clone();
        if active.is_empty() {
            return Err(Error::NoSource);
        }
        for (name, instance) in active {
            self.at(name.clone())
                .check::<T>(&instance)
                .await
                .map_err(|error| Error::AtStore(name, Box::new(error)))?;
        }
        Ok(())
    }

    /// Limit administration to one location, regardless of the current default.
    pub fn at(&self, store: Store) -> DatabaseLocation<'_> {
        DatabaseLocation {
            db: self,
            store,
            keys: vec![],
        }
    }
}

/// Administrative selection for exactly one configured location.
#[must_use]
pub struct DatabaseLocation<'a> {
    db: &'a Databases,
    store: Store,
    keys: Vec<(&'static str, String)>,
}

impl DatabaseLocation<'_> {
    /// Identify a dynamic placement using its full published coordinates.
    /// The input selects a physical mapping. It grants no access to rows.
    pub fn key(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.keys.push((name, value.into()));
        self
    }

    fn bind<T: Entity>(
        &self,
        instance: &Instance,
        model: &Model<T>,
    ) -> Result<(Box<dyn Catalog<T>>, Partition), Error> {
        let host = model.databases.get().ok_or(Error::NoSource)?;
        if !Arc::ptr_eq(&host.inventory, &self.db.inventory) {
            return Err(Error::Incompatible);
        }
        let shape = if self.keys.is_empty() && model.place.is_none() {
            let mut shape = Partition::declared::<T>()?.ok_or(Error::IncompleteCoverage)?;
            if let Some((axis, value)) = &instance.owner {
                shape.assign(axis, value)?;
            }
            shape
        } else {
            let mut keys = self.keys.clone();
            keys.sort_unstable_by_key(|(name, _)| *name);
            let declarations = crate::scope_keys::<T>().map_err(Error::Scope)?;
            if !declarations.names().eq(keys.iter().map(|(name, _)| *name)) {
                return Err(Error::IncompleteCoverage);
            }
            let mut partition = container::resolve::<T>(Partition::new(None, keys))?;
            decide(model.place.as_deref(), &partition, Some(self.store.clone()))?;
            if let Some((axis, value)) = &instance.owner {
                partition.dedicate(axis, value)?;
            }
            partition.shape()
        };
        let factory = model
            .bind
            .get(instance.provider)
            .ok_or(Error::Incompatible)?;
        let catalog = (factory.catalog)(instance, &shape)?;
        Ok((catalog, shape))
    }

    async fn check<T: Entity>(&self, instance: &Instance) -> Result<(), Error> {
        let policy = rules::<T>().map_err(Error::Access)?;
        let sources = Scope::get::<Sources<T>>().map_err(Error::Scope)?;
        let (catalog, shape) = self.bind(instance, sources.configured()?)?;
        catalog.verify(&shape, &policy).await
    }

    pub async fn verify<T: Entity>(&self) -> Result<(), Error> {
        let instance = self.db.inventory.read().unwrap().get(&self.store)?;
        self.check::<T>(&instance).await
    }

    /// Ask the adapter to prepare this mapping under the location's grant,
    /// then verify the result. With no creation grant this only verifies.
    /// This host checks an already prepared binding again without recreating it.
    pub async fn make_available<T: Entity>(&self) -> Result<(), Error> {
        let instance = self.db.inventory.read().unwrap().get(&self.store)?;
        let policy = rules::<T>().map_err(Error::Access)?;
        let sources = Scope::get::<Sources<T>>().map_err(Error::Scope)?;
        let model = sources.configured()?;
        let (catalog, shape) = self.bind(&instance, model)?;
        if instance.create {
            model.source(&instance, &shape)?.prepare().await?;
        }
        catalog.verify(&shape, &policy).await
    }

    /// Replace the rules for the whole table, including every row sharing
    /// it across scope values. The installed rules must still match the
    /// running host. Never issue a series of unrelated changes as one commit.
    pub async fn change_rules<T: Entity>(&self, next: &Policy<T>) -> Result<(), Error> {
        let instance = self.db.inventory.read().unwrap().get(&self.store)?;
        let old = rules::<T>().map_err(Error::Access)?;
        let sources = Scope::get::<Sources<T>>().map_err(Error::Scope)?;
        let (catalog, shape) = self.bind(&instance, sources.configured()?)?;
        catalog.change_rules(&shape, &old, next).await
    }
}
