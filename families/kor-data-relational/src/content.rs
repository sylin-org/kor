//! A record carries an immutable version. Its payload has a separate read
//! path so that even complete metadata reads can leave the bytes alone.

use crate::mapping::{Layout, check_name, native, quote, slot};
use crate::{Column, Database, Dialect, Error, Session, Table, Value, contract};
use kor_data::{Blob, Destination, Error as Refusal, Tenant, blob, provider::Intent};
use linqr::{HasKey, Uuid, entity::ColType, ir::FieldId};
use sha2::{Digest, Sha256};
use std::sync::Arc;

#[cfg(feature = "storage")]
use kor_storage::{Library, Version};

#[cfg(feature = "storage")]
mod choices;
#[cfg(feature = "storage")]
mod maintenance;
#[cfg(feature = "storage")]
mod relocate;

#[cfg(feature = "storage")]
fn library_key(library: &Library) -> Vec<u8> {
    let mut id = library.identity().to_be_bytes().to_vec();
    // The root and a private partition of that root are distinct locations.
    if library.partitioned() {
        id.push(1);
    }
    id
}

#[derive(Clone)]
pub(crate) struct Placement {
    id: FieldId,
    field: String,
    #[cfg(feature = "storage")]
    library: Option<Library>,
    #[cfg(feature = "storage")]
    named: Vec<(&'static str, Library)>,
}

impl Placement {
    pub fn inline<T: HasKey>(id: FieldId) -> Self {
        Self {
            id,
            field: linqr_store::sql::column_name(T::schema().col(id)),
            #[cfg(feature = "storage")]
            library: None,
            #[cfg(feature = "storage")]
            named: Vec::new(),
        }
    }

    pub(crate) fn external_io(&self) -> bool {
        !self.library_id().is_empty() || self.accepts_names()
    }

    fn accepts_names(&self) -> bool {
        #[cfg(feature = "storage")]
        {
            !self.named.is_empty()
        }
        #[cfg(not(feature = "storage"))]
        {
            false
        }
    }

    fn library_id(&self) -> Vec<u8> {
        #[cfg(feature = "storage")]
        if let Some(library) = &self.library {
            return library_key(library);
        }
        Vec::new()
    }

    pub fn describe(&self, bytes: &mut Vec<u8>) {
        bytes.extend([0xfc, 2]);
        contract::segment(bytes, self.field.as_bytes());
        contract::segment(bytes, &self.library_id());
        #[cfg(feature = "storage")]
        for (name, library) in &self.named {
            bytes.push(0xfb);
            contract::segment(bytes, name.as_bytes());
            contract::segment(bytes, &library_key(library));
        }
    }

    fn key(&self, dialect: Dialect, tenant: Option<Tenant>, version: Uuid) -> Vec<Value> {
        let id = version.as_u128();
        let version = match dialect {
            Dialect::Postgres => Value::Uuid(id),
            _ => Value::Bytes(id.to_be_bytes().to_vec()),
        };
        tenant
            .map(|id| Value::I64(id.0))
            .into_iter()
            .chain([Value::Text(self.field.clone()), version])
            .collect()
    }

    async fn open(
        self,
        db: Database,
        owner: Arc<Layout>,
        tenant: Tenant,
        version: Uuid,
    ) -> Result<Arc<[u8]>, Refusal> {
        let table = content_name(&owner.name)?;
        let d = db.dialect();
        let key = self.key(d, owner.has_tenant().then_some(tenant), version);
        #[cfg(feature = "storage")]
        let access = self.recorded(&db, &table, &key).await?;
        #[cfg(feature = "storage")]
        let selected = access.library_id();
        #[cfg(not(feature = "storage"))]
        let selected = self.library_id();
        #[cfg(feature = "storage")]
        let access = access.access(&db, &owner.name).await?;
        let sql = lookup(
            &table,
            d,
            owner.has_tenant(),
            "library, size, checksum, payload",
        );
        let rows = db
            .session(crate::Access::ReadOnly, move |s| s.query(&sql, &key))
            .await?;
        let mut rows = rows.into_iter();
        let Some(row) = rows.next() else {
            return Err(Refusal::Unavailable);
        };
        let Ok(
            [
                Value::Bytes(library),
                Value::I64(size),
                Value::Bytes(checksum),
                payload,
            ],
        ) = <[_; 4]>::try_from(row)
        else {
            return Err(Refusal::InvalidValue);
        };
        if rows.next().is_some() || library != selected {
            return Err(Refusal::RouteChanged);
        }
        let bytes = match payload {
            Value::Bytes(bytes) if library.is_empty() => bytes,
            #[cfg(feature = "storage")]
            Value::Null => {
                let lib = access.ok_or(Refusal::InvalidValue)?;
                lib.read(Version(version.as_u128()))
                    .await
                    .map_err(|_| Refusal::Unavailable)?
            }
            _ => return Err(Refusal::InvalidValue),
        };
        verify(bytes, size, checksum)
            .await
            .map(Into::into)
            .map_err(Into::into)
    }
}

// Keep the evidence in the database. A lost file followed by a retried
// publication must never redirect a committed reference to different bytes.
async fn verify(bytes: Vec<u8>, size: i64, checksum: Vec<u8>) -> Result<Vec<u8>, Error> {
    blocking::unblock(move || {
        if usize::try_from(size) != Ok(bytes.len()) || Sha256::digest(&bytes).as_slice() != checksum
        {
            return Err(Error::Mismatch);
        }
        Ok(bytes)
    })
    .await
}

fn content_name(model: &str) -> Result<String, Error> {
    let name = format!("__kor_content_{model}");
    check_name(&name)?;
    Ok(name)
}

fn key_filter(dialect: Dialect, legacy: bool, start: usize) -> String {
    legacy
        .then_some("tenant")
        .into_iter()
        .chain(["field", "version"])
        .enumerate()
        .map(|(i, name)| format!("{name}={}", slot(dialect, start + i)))
        .collect::<Vec<_>>()
        .join(" AND ")
}

fn lookup(table: &str, dialect: Dialect, legacy: bool, fields: &str) -> String {
    let key = key_filter(dialect, legacy, 0);
    format!(
        "SELECT {fields} FROM {} WHERE {key} AND size >= 0",
        quote(table)
    )
}

#[cfg(feature = "storage")]
fn owner_match(model: &Layout, field: &str) -> String {
    let mut link = format!("m.{}=c.version", quote(field));
    if model.has_tenant() {
        link.push_str(&format!(
            " AND m.{}=c.tenant",
            quote(crate::mapping::TENANT)
        ));
    }
    link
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
        self.unassigned(field)?.library = Some(library);
        Ok(self)
    }

    pub(crate) fn content_layout(&self) -> Result<Option<Layout>, Error> {
        if self.placements.is_empty() {
            return Ok(None);
        }
        use ColType::*;
        let mut columns = Vec::new();
        for (name, ty, key) in self
            .layout
            .has_tenant()
            .then_some(("tenant", I64, true))
            .into_iter()
            .chain([
                ("field", Text, true),
                ("version", Uuid, true),
                ("library", Bytes, false),
                ("size", I64, false),
                ("checksum", Bytes, false),
                ("payload", Bytes, false),
            ])
        {
            columns.push(Column {
                name: name.into(),
                declared: native(ty, self.db.dialect())?,
                nullable: name == "payload",
                primary: if key { columns.len() + 1 } else { 0 },
            });
        }
        Ok(Some(Layout {
            name: content_name(self.name())?,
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
            let table = self.layout.clone();
            let p = placement.clone();
            blob::get(record, p.id)?.bind_from(origin, move |version| {
                Box::pin(p.clone().open(db.clone(), table.clone(), tenant, version))
            })?;
        }
        Ok(())
    }

    pub(crate) fn content(&self, record: &T, intent: Intent) -> Result<Option<Content>, Refusal> {
        let Some(layout) = self.content_layout()? else {
            return Ok(None);
        };
        let fields = self
            .placements
            .iter()
            .map(|p| {
                let value = blob::get(record, p.id)?;
                if let Some(name) = value.destination()
                    && !p.accepts_names()
                {
                    return Err(Refusal::MissingDestination(name));
                }
                Ok(Field {
                    place: p.clone(),
                    value,
                    checksum: None,
                })
            })
            .collect::<Result<_, Refusal>>()?;
        // A model-wide choice targets named fields. Fixed siblings keep
        // their placement. With no named fields the request cannot be met.
        let requested = match intent {
            Intent::Archive | Intent::Restore | Intent::Delete => {
                return Err(Refusal::Incompatible);
            }
            Intent::Create | Intent::Replace => Destination::<T>::preferred(),
        };
        if let Some(name) = requested
            && !self.placements.iter().any(Placement::accepts_names)
        {
            return Err(Refusal::MissingDestination(name));
        }
        Ok(Some(Content {
            owner: self.layout.clone(),
            layout,
            fields,
            #[cfg(feature = "storage")]
            pins: Vec::new(),
            #[cfg(feature = "storage")]
            requested,
            #[cfg(feature = "storage")]
            explicit: Destination::<T>::scoped(),
        }))
    }
}

struct Field {
    place: Placement,
    value: Blob,
    checksum: Option<Vec<u8>>,
}

pub(crate) struct Content {
    owner: Arc<Layout>,
    layout: Layout,
    fields: Vec<Field>,
    #[cfg(feature = "storage")]
    pins: Vec<Library>,
    #[cfg(feature = "storage")]
    requested: Option<&'static str>,
    #[cfg(feature = "storage")]
    explicit: Option<&'static str>,
}

/// Finish external I/O before beginning the native write transaction.
pub(crate) async fn prepare(
    content: Option<Content>,
    tenant: Tenant,
    _db: &Database,
) -> Result<Option<Content>, Refusal> {
    let Some(mut content) = content else {
        return Ok(None);
    };
    #[cfg(feature = "storage")]
    content.choose(_db, tenant).await?;
    for Field {
        place,
        value,
        checksum,
    } in &mut content.fields
    {
        if let Some(bytes) = value.pending() {
            *checksum = Some(blocking::unblock(move || Sha256::digest(&bytes).to_vec()).await);
        } else {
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
    {
        for Field { place, value, .. } in &content.fields {
            if let Some(lib) = place.access(_db, &content.owner.name).await? {
                if let Some(bytes) = value.pending() {
                    publish(&lib, Version(value.version().as_u128()), bytes).await?;
                }
                content.pins.push(lib);
            }
        }
    }
    Ok(Some(content))
}

#[cfg(feature = "storage")]
async fn publish(lib: &Library, version: Version, bytes: Arc<[u8]>) -> Result<(), Refusal> {
    match lib
        .publish(version, std::io::Cursor::new(bytes.clone()))
        .await
    {
        Ok(meta) if meta.length == bytes.len() as u64 => Ok(()),
        Ok(_) => Err(Refusal::InvalidValue),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            if lib.read(version).await.map_err(|_| Refusal::Unavailable)? == bytes.as_ref() {
                Ok(())
            } else {
                Err(Refusal::Conflict)
            }
        }
        Err(e) => Err(Refusal::Provider(Box::new(e))),
    }
}

impl Content {
    pub fn commit(
        &self,
        session: &mut dyn Session,
        dialect: Dialect,
        tenant: Tenant,
    ) -> Result<(), Error> {
        self.layout.verify(session)?;
        let name = &self.layout.name;
        let legacy = self.owner.has_tenant();
        for Field {
            place,
            value,
            checksum,
        } in &self.fields
        {
            let mut params = place.key(dialect, legacy.then_some(tenant), value.version());
            let library = place.library_id();
            let Some(bytes) = value.pending() else {
                // A title edit verifies the reference without reading the payload.
                let rows = session.query(&lookup(name, dialect, legacy, "library"), &params)?;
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
            let key_len = params.len();
            params.extend([
                Value::Bytes(library),
                Value::I64(i64::try_from(bytes.len()).map_err(|_| Error::InvalidValue)?),
                Value::Bytes(checksum.clone().ok_or(Error::InvalidValue)?),
                payload,
            ]);
            let slots = (0..params.len())
                .map(|i| slot(dialect, i))
                .collect::<Vec<_>>()
                .join(", ");
            let columns = self
                .layout
                .columns
                .iter()
                .map(|c| quote(&c.name))
                .collect::<Vec<_>>()
                .join(", ");
            let sql = format!(
                "INSERT INTO {} ({columns}) VALUES ({slots}) ON CONFLICT DO NOTHING",
                quote(name)
            );
            if session.execute(&sql, &params)? == 0 {
                let rows = session.query(
                    &lookup(name, dialect, legacy, "library, size, checksum, payload"),
                    &params[..key_len],
                )?;
                if !matches!(rows.as_slice(), [row] if row == &params[key_len..]) {
                    return Err(Error::Conflict);
                }
            }
        }
        Ok(())
    }
}
