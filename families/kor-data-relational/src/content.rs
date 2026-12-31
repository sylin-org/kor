//! A record carries an immutable version. Its payload has a separate read
//! path so that even complete metadata reads can leave the bytes alone.

use crate::mapping::{Layout, check_name, native, quote, slot};
use crate::{Column, Database, Dialect, Error, Session, Table, Value, contract};
use kor_data::{Blob, Error as Refusal, Tenant, blob};
use linqr::{HasKey, Uuid, entity::ColType, ir::FieldId};
use std::sync::Arc;

#[cfg(feature = "storage")]
use kor_storage::{Library, Version};

#[derive(Clone)]
pub(crate) struct Placement {
    id: FieldId,
    field: String,
    #[cfg(feature = "storage")]
    library: Option<Library>,
}

impl Placement {
    pub fn inline<T: HasKey>(id: FieldId) -> Self {
        Self {
            id,
            field: linqr_store::sql::column_name(T::schema().col(id)),
            #[cfg(feature = "storage")]
            library: None,
        }
    }

    fn library_id(&self) -> Vec<u8> {
        #[cfg(feature = "storage")]
        if let Some(library) = &self.library {
            return library.identity().to_be_bytes().to_vec();
        }
        Vec::new()
    }

    pub fn describe(&self, bytes: &mut Vec<u8>) {
        bytes.extend([0xfc, 1]);
        contract::segment(bytes, self.field.as_bytes());
        contract::segment(bytes, &self.library_id());
    }

    fn key(&self, dialect: Dialect, tenant: Tenant, version: Uuid) -> Vec<Value> {
        let id = version.as_u128();
        let version = match dialect {
            Dialect::Postgres => Value::Uuid(id),
            _ => Value::Bytes(id.to_be_bytes().to_vec()),
        };
        vec![
            Value::I64(tenant.0),
            Value::Text(self.field.clone()),
            version,
        ]
    }

    async fn open(
        self,
        db: Database,
        table: String,
        tenant: Tenant,
        version: Uuid,
    ) -> Result<Arc<[u8]>, Refusal> {
        let d = db.dialect();
        let key = self.key(d, tenant, version);
        let rows = db
            .run(move |s| s.query(&lookup(&table, d, "library, size, payload"), &key))
            .await?;
        let mut rows = rows.into_iter();
        let Some(row) = rows.next() else {
            return Err(Refusal::Unavailable);
        };
        let Ok([Value::Bytes(library), Value::I64(size), payload]) = <[_; 3]>::try_from(row) else {
            return Err(Refusal::InvalidValue);
        };
        if rows.next().is_some() || library != self.library_id() {
            return Err(Refusal::RouteChanged);
        }
        let bytes = match payload {
            Value::Bytes(bytes) if library.is_empty() => bytes,
            #[cfg(feature = "storage")]
            Value::Null => {
                let lib = self.library.ok_or(Refusal::InvalidValue)?;
                lib.read(Version(version.as_u128()))
                    .await
                    .map_err(|_| Refusal::Unavailable)?
            }
            _ => return Err(Refusal::InvalidValue),
        };
        if usize::try_from(size) != Ok(bytes.len()) {
            return Err(Refusal::InvalidValue);
        }
        Ok(bytes.into())
    }
}

fn lookup(table: &str, dialect: Dialect, fields: &str) -> String {
    format!(
        "SELECT {fields} FROM {} WHERE tenant={} AND field={} AND version={}",
        quote(table),
        slot(dialect, 0),
        slot(dialect, 1),
        slot(dialect, 2)
    )
}

// A naked UUID from a different host or tenant must never resolve by accident.
struct Origin {
    owner: Arc<Layout>,
    tenant: Tenant,
    field: FieldId,
}

impl<T: HasKey> Table<T> {
    /// Keep this field's bytes in the selected library. Other binary fields
    /// continue to use the database unless selected separately.
    #[cfg(feature = "storage")]
    pub fn external(
        mut self,
        field: impl Fn(&T::Proxy) -> blob::BlobField,
        library: Library,
    ) -> Result<Self, Error> {
        let id = blob::select::<T>(field).map_err(|_| Error::InvalidValue)?;
        let target = self
            .placements
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or(Error::InvalidValue)?;
        if target.library.is_some() {
            return Err(Error::Incompatible);
        }
        target.library = Some(library);
        Ok(self)
    }

    fn content_name(&self) -> Result<String, Error> {
        let name = format!("__kor_content_{}", self.name());
        check_name(&name)?;
        Ok(name)
    }

    pub(crate) fn content_layout(&self) -> Result<Option<Layout>, Error> {
        if self.placements.is_empty() {
            return Ok(None);
        }
        use ColType::*;
        let mut columns = Vec::new();
        for (name, ty, primary) in [
            ("tenant", I64, 1),
            ("field", Text, 2),
            ("version", Uuid, 3),
            ("library", Bytes, 0),
            ("size", I64, 0),
            ("payload", Bytes, 0),
        ] {
            columns.push(Column {
                name: name.into(),
                declared: native(ty, self.db.dialect())?,
                nullable: name == "payload",
                primary,
            });
        }
        Ok(Some(Layout {
            name: self.content_name()?,
            columns,
            unique: vec![],
        }))
    }

    pub(crate) fn bind_content(&self, tenant: Tenant, record: &T) -> Result<(), Refusal> {
        for placement in &self.placements {
            let origin = Origin {
                owner: self.layout.clone(),
                tenant,
                field: placement.id,
            };
            let db = self.db.clone();
            let table = self.content_name()?;
            let p = placement.clone();
            blob::get(record, p.id)?.bind_from(origin, move |version| {
                Box::pin(p.clone().open(db.clone(), table.clone(), tenant, version))
            })?;
        }
        Ok(())
    }

    pub(crate) fn content(&self, record: &T) -> Result<Option<Content>, Refusal> {
        let Some(layout) = self.content_layout()? else {
            return Ok(None);
        };
        let fields = self
            .placements
            .iter()
            .map(|p| Ok((p.clone(), blob::get(record, p.id)?)))
            .collect::<Result<_, Refusal>>()?;
        Ok(Some(Content {
            owner: self.layout.clone(),
            layout,
            fields,
        }))
    }
}

pub(crate) struct Content {
    owner: Arc<Layout>,
    layout: Layout,
    fields: Vec<(Placement, Blob)>,
}

/// Finish external I/O before beginning the native write transaction.
pub(crate) async fn prepare(
    content: Option<Content>,
    tenant: Tenant,
) -> Result<Option<Content>, Refusal> {
    let Some(content) = content else {
        return Ok(None);
    };
    for (place, value) in &content.fields {
        if value.pending().is_none() {
            let origin = value.origin::<Origin>().ok_or(Refusal::RouteChanged)?;
            if origin.tenant != tenant
                || origin.field != place.id
                || !Arc::ptr_eq(&origin.owner, &content.owner)
            {
                return Err(Refusal::RouteChanged);
            }
        }
    }
    #[cfg(feature = "storage")]
    for (place, value) in &content.fields {
        if let (Some(lib), Some(bytes)) = (&place.library, value.pending()) {
            let version = Version(value.version().as_u128());
            match lib
                .publish(version, std::io::Cursor::new(bytes.clone()))
                .await
            {
                Ok(meta) if meta.length == bytes.len() as u64 => (),
                Ok(_) => return Err(Refusal::InvalidValue),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    // Replayed IDs alone prove neither equality nor a successful record commit.
                    if lib.read(version).await.map_err(|_| Refusal::Unavailable)? != bytes.as_ref()
                    {
                        return Err(Refusal::Conflict);
                    }
                }
                Err(e) => return Err(Refusal::Provider(Box::new(e))),
            }
        }
    }
    Ok(Some(content))
}

impl Content {
    pub fn commit(
        self,
        session: &mut dyn Session,
        dialect: Dialect,
        tenant: Tenant,
    ) -> Result<(), Error> {
        self.layout.verify(session)?;
        let name = &self.layout.name;
        for (place, value) in self.fields {
            let mut params = place.key(dialect, tenant, value.version());
            let library = place.library_id();
            let Some(bytes) = value.pending() else {
                // A title edit verifies the reference without reading the payload.
                let rows = session.query(&lookup(name, dialect, "library"), &params)?;
                if rows != [vec![Value::Bytes(library)]] {
                    return Err(Error::Incompatible);
                }
                continue;
            };
            let payload = if library.is_empty() {
                Value::Bytes(bytes.to_vec())
            } else {
                Value::Null
            };
            params.extend([
                Value::Bytes(library),
                Value::I64(i64::try_from(bytes.len()).map_err(|_| Error::InvalidValue)?),
                payload,
            ]);
            let slots = (0..params.len())
                .map(|i| slot(dialect, i))
                .collect::<Vec<_>>()
                .join(", ");
            let sql = format!(
                "INSERT INTO {} (tenant, field, version, library, size, payload) VALUES ({slots}) ON CONFLICT DO NOTHING",
                quote(name)
            );
            if session.execute(&sql, &params)? == 0 {
                let rows = session.query(
                    &lookup(name, dialect, "library, size, payload"),
                    &params[..3],
                )?;
                if !matches!(rows.as_slice(), [row] if row == &params[3..]) {
                    return Err(Error::Conflict);
                }
            }
        }
        Ok(())
    }
}
