//! Resolve a new placement by intent and an existing one by recorded
//! identity. A default never chooses the location of an edit or an open.

use super::{Content, Placement, library_key, lookup};
use crate::{Database, Error, Table, Value};
use kor_data::{Destination, Error as Refusal, Tenant, blob};
use kor_storage::Library;
use linqr::{HasKey, ir::FieldId};

impl<T: HasKey> Table<T> {
    /// Offer named destinations for new values of this field. The same
    /// catalog can read earlier work after an application default changes.
    pub fn libraries(
        mut self,
        field: impl Fn(&T::Proxy) -> blob::BlobField,
        choices: impl IntoIterator<Item = (Destination<T>, Library)>,
    ) -> Result<Self, Error> {
        let target = self.unassigned(field)?;
        for (role, library) in choices {
            let name = role.name();
            if name.trim().is_empty() || name.contains('\0') {
                return Err(Error::InvalidValue);
            }
            if target
                .named
                .iter()
                .any(|(existing, lib)| *existing == name || lib.identity() == library.identity())
            {
                return Err(Error::Incompatible);
            }
            target.named.push((name, library));
        }
        if target.named.is_empty() {
            return Err(Error::InvalidValue);
        }
        target.named.sort_by_key(|(name, _)| *name);
        Ok(self)
    }

    pub(super) fn unassigned(
        &mut self,
        field: impl Fn(&T::Proxy) -> blob::BlobField,
    ) -> Result<&mut Placement, Error> {
        let id = blob::select::<T>(field).map_err(|_| Error::InvalidValue)?;
        let place = self
            .placements
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or(Error::InvalidValue)?;
        if place.library.is_some() || !place.named.is_empty() {
            return Err(Error::Incompatible);
        }
        Ok(place)
    }

    pub(crate) fn destination_for(
        &self,
        id: FieldId,
        request: Option<&'static str>,
    ) -> Result<Option<&'static str>, Refusal> {
        let place = self
            .placements
            .iter()
            .find(|p| p.id == id)
            .ok_or(Refusal::InvalidValue)?;
        if place.named.is_empty() {
            return match request {
                Some(name) => Err(Refusal::MissingDestination(name)),
                None => Ok(None),
            };
        }
        Ok(Some(place.select(request)?.0))
    }
}

impl Placement {
    fn select(&self, request: Option<&'static str>) -> Result<&(&'static str, Library), Refusal> {
        match (request, self.named.as_slice()) {
            (Some(name), choices) => choices
                .iter()
                .find(|(key, _)| *key == name)
                .ok_or(Refusal::MissingDestination(name)),
            (None, [only]) => Ok(only),
            _ => Err(Refusal::AmbiguousDestination),
        }
    }

    pub(super) fn bound_to(&self, lib: &Library) -> Self {
        Self {
            id: self.id,
            field: self.field.clone(),
            library: Some(lib.clone()),
            named: Vec::new(),
        }
    }

    fn matching(&self, rows: &[Vec<Value>]) -> Result<&(&'static str, Library), Refusal> {
        let [row] = rows else {
            return Err(Refusal::Unavailable);
        };
        let [Value::Bytes(key)] = row.as_slice() else {
            return Err(Refusal::InvalidValue);
        };
        self.named
            .iter()
            .find(|(_, lib)| library_key(lib) == *key)
            .ok_or(Refusal::RouteChanged)
    }

    pub(super) async fn recorded(
        self,
        db: &Database,
        table: &str,
        key: &[Value],
    ) -> Result<Self, Refusal> {
        if self.named.is_empty() {
            return Ok(self);
        }
        let sql = lookup(table, db.dialect(), db.legacy_tenants, "library");
        let key = key.to_owned();
        let rows = db
            .session(crate::Access::ReadOnly, move |s| s.query(&sql, &key))
            .await?;
        let (_, library) = self.matching(&rows)?;
        Ok(self.bound_to(library))
    }
}

impl Content {
    pub(super) async fn choose(&mut self, db: &Database, tenant: Tenant) -> Result<(), Refusal> {
        for field in &mut self.fields {
            let place = &field.place;
            if !place.accepts_names() {
                continue;
            }
            let request = field.value.destination().or(self.requested);
            if field.value.pending().is_some() {
                field.place = place.bound_to(&place.select(request)?.1);
            } else {
                // The blob identity resolves its own bytes even after a default changes.
                let key = place.key(
                    db.dialect(),
                    db.legacy_tenants.then_some(tenant),
                    field.value.version(),
                );
                let recorded = place.clone().recorded(db, &self.layout.name, &key).await?;
                if let Some(name) = field.value.destination().or(self.explicit)
                    && place.select(Some(name))?.1.identity()
                        != recorded
                            .library
                            .as_ref()
                            .ok_or(Refusal::Unavailable)?
                            .identity()
                {
                    return Err(Refusal::RouteChanged);
                }
                field.place = recorded;
            }
        }
        Ok(())
    }
}
