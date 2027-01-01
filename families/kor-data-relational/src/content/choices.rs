//! Resolve a new placement by intent and an existing one by recorded
//! identity. A default never chooses the location of an edit or an open.

use super::{Content, Placement, library_key, lookup, owner_match};
use crate::{
    Database, Error, Table, Value,
    mapping::{Layout, REVISION, TENANT, quote, slot},
};
use kor_data::{Destination, Error as Refusal, blob, provider::Intent};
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

    // Select only the old location, including when this edit supplies new
    // bytes. The later guarded UPDATE must win the same revision.
    async fn current(
        &self,
        db: &Database,
        model: &Layout,
        table: &str,
        params: &[Value],
        revision: i64,
    ) -> Result<&(&'static str, Library), Refusal> {
        let d = db.dialect();
        let mut args = vec![Value::Text(self.field.clone())];
        let keys = model.key_filter(d, params, &mut args);
        let mut selected = quote(&self.field);
        if model.has_tenant() {
            selected.push_str(&format!(", {}", quote(TENANT)));
        }
        let sql = format!(
            "SELECT c.library FROM {} AS c JOIN \
            (SELECT {selected} FROM {} WHERE {keys} AND {}={}) AS m \
            ON {} WHERE c.field={} AND c.size>=0",
            quote(table),
            quote(&model.name),
            quote(REVISION),
            slot(d, args.len()),
            owner_match(model, &self.field),
            slot(d, 0)
        );
        args.push(Value::I64(revision));
        let rows = db
            .session(crate::Access::ReadOnly, move |s| s.query(&sql, &args))
            .await?;
        if rows.is_empty() {
            return Err(Refusal::Conflict);
        }
        self.matching(&rows)
    }
}

impl Content {
    pub(super) async fn choose(
        &mut self,
        db: &Database,
        intent: Intent,
        params: &[Value],
    ) -> Result<(), Refusal> {
        for field in &mut self.fields {
            let place = &field.place;
            if !place.accepts_names() {
                continue;
            }
            let (_, library) = match intent {
                Intent::Edit(revision) => {
                    let recorded = place
                        .current(db, &self.owner, &self.layout.name, params, revision)
                        .await?;
                    if [self.requested, field.value.destination()]
                        .into_iter()
                        .flatten()
                        .any(|name| name != recorded.0)
                    {
                        return Err(Refusal::RouteChanged);
                    }
                    recorded
                }
                Intent::Archive(_) | Intent::Restore(_) | Intent::Delete(_) => {
                    return Err(Refusal::Incompatible);
                }
                Intent::Create | Intent::Replace => {
                    place.select(field.value.destination().or(self.requested))?
                }
            };
            field.place = place.bound_to(library);
        }
        Ok(())
    }
}
