//! Owned binary content. A complete observation can keep the exact version
//! available without fetching its bytes until the application asks for them.

use crate::{Error, Refused};
use linqr::capture::{Probe, Val};
use linqr::collections::prepared::ColumnVisitor;
use linqr::entity::{
    ColType, ColumnDef, Field, NotAColumn, NotNested, Note, ScalarDomain, leaf_column,
};
use linqr::ir::{ColumnOrigin, FieldId, PlanArena, Scalar};
use linqr::{BoxFuture, ColumnType, DecodeError, FromRow, HasKey, Queryable, Uuid};
use std::any::{Any, TypeId};
use std::sync::{Arc, OnceLock};

mod destination;
pub use destination::Destination;

type Opener = dyn Fn(Uuid) -> BoxFuture<'static, Result<Arc<[u8]>, Error>> + Send + Sync;

struct Reader {
    origin: Box<dyn Any + Send + Sync>,
    open: Box<Opener>,
}

/// Binary content owned by a record. Assign a new blob to replace the bytes.
/// Clones share the same bytes or the same version-bound reader.
#[derive(Clone)]
pub struct Blob(Slot);

// A provider that only stores the UUID slot would lose the content. Declare
// the bytes separately so a mapping that checks completeness must account
// for them, even under an optional parent whose notes have been overridden.
impl kor::declared::Embedded for Blob {
    fn paths() -> Vec<Vec<&'static str>> {
        vec![vec!["bytes"]]
    }
}

#[derive(Clone)]
struct Slot {
    version: Uuid,
    destination: Option<&'static str>,
    content: Content,
}

#[derive(Clone)]
enum Content {
    Pending(Arc<[u8]>),
    Stored(Arc<OnceLock<Reader>>),
}

impl From<Arc<[u8]>> for Blob {
    fn from(bytes: Arc<[u8]>) -> Self {
        Self::new(bytes, None)
    }
}

impl From<Vec<u8>> for Blob {
    fn from(bytes: Vec<u8>) -> Self {
        Self::new(bytes.into(), None)
    }
}

impl From<&[u8]> for Blob {
    fn from(bytes: &[u8]) -> Self {
        Self::new(bytes.into(), None)
    }
}

impl Blob {
    fn new(bytes: Arc<[u8]>, destination: Option<&'static str>) -> Self {
        Self(Slot {
            version: kor::__fresh_id(),
            destination,
            content: Content::Pending(bytes),
        })
    }

    /// Read this version in full. Opening an observed value does not consult
    /// the current application's default destination.
    pub async fn open(&self) -> Result<Arc<[u8]>, Error> {
        match &self.0.content {
            Content::Pending(bytes) => Ok(bytes.clone()),
            Content::Stored(reader) => {
                let reader = reader.get().ok_or(Error::Unavailable)?;
                (reader.open)(self.version()).await
            }
        }
    }

    /// The immutable version a provider must preserve across unrelated edits.
    pub fn version(&self) -> Uuid {
        self.0.version
    }

    /// Borrow the application's bytes for publication without copying them.
    pub fn pending(&self) -> Option<Arc<[u8]>> {
        match &self.0.content {
            Content::Pending(bytes) => Some(bytes.clone()),
            Content::Stored(_) => None,
        }
    }

    /// Name requested for a publication. Even on a refused copy, the
    /// original reader stays bound to the observed version.
    pub fn destination(&self) -> Option<&'static str> {
        self.0.destination
    }

    /// Prepare an independent copy for a new record. Resolve the choice
    /// before reading the source and keep it with the proposal across retries.
    pub async fn copy_for<T: crate::Entity>(
        &self,
        field: impl Fn(&T::Proxy) -> BlobField,
        destination: Option<&Destination<T>>,
    ) -> Result<Self, Refused<Self>> {
        self.prepare_copy::<T>(field, destination.copied(), None)
            .await
    }

    async fn prepare_copy<T: crate::Entity>(
        &self,
        field: impl Fn(&T::Proxy) -> BlobField,
        explicit: Option<Destination<T>>,
        preference: Option<Destination<T>>,
    ) -> Result<Self, Refused<Self>> {
        let requested = explicit
            .map(|choice| choice.name())
            .or_else(|| Destination::resolve(preference));
        let refusal = |name, reason| {
            let mut proposal = self.clone();
            proposal.0.destination = name;
            Refused { proposal, reason }
        };
        let selected = self
            .resolve::<T>(field, requested)
            .map_err(|e| refusal(requested, e))?;
        let bytes = self.open().await.map_err(|e| refusal(selected, e))?;
        Ok(Self::new(bytes, selected))
    }

    fn resolve<T: crate::Entity>(
        &self,
        field: impl Fn(&T::Proxy) -> BlobField,
        requested: Option<&'static str>,
    ) -> Result<Option<&'static str>, Error> {
        if matches!(&self.0.content, Content::Stored(reader) if reader.get().is_none()) {
            return Err(Error::Unavailable);
        }
        let crate::record::Selected {
            source, partition, ..
        } = crate::record::current::<T>()?;
        let writer = source.write.as_ref().ok_or(Error::ReadOnly)?;
        let selected = writer.destination(&partition, select::<T>(field)?, requested)?;
        if let Some(name) = requested
            && selected != Some(name)
        {
            return Err(Error::MissingDestination(name));
        }
        Ok(selected)
    }

    /// Attach the provider's reader when it decodes a complete observation.
    /// A later binding cannot redirect any clone. Fresh values retain their
    /// bytes even if the provider subsequently refuses a save.
    pub fn bind(
        &self,
        opener: impl Fn(Uuid) -> BoxFuture<'static, Result<Arc<[u8]>, Error>> + Send + Sync + 'static,
    ) -> Result<(), Error> {
        self.bind_from((), opener)
    }

    /// Pin the supplying provider's private evidence alongside the reader.
    /// A later write can check the original binding without opening bytes.
    pub fn bind_from(
        &self,
        origin: impl Any + Send + Sync,
        opener: impl Fn(Uuid) -> BoxFuture<'static, Result<Arc<[u8]>, Error>> + Send + Sync + 'static,
    ) -> Result<(), Error> {
        if let Content::Stored(reader) = &self.0.content {
            reader
                .set(Reader {
                    origin: Box::new(origin),
                    open: Box::new(opener),
                })
                .map_err(|_| Error::RouteChanged)?;
        }
        Ok(())
    }

    /// Recover a provider's binding evidence. A fresh value or an unbound
    /// version carries no origin. [`Self::bind`] uses the unit type.
    pub fn origin<T: Any>(&self) -> Option<&T> {
        let Content::Stored(reader) = &self.0.content else {
            return None;
        };
        reader.get()?.origin.downcast_ref()
    }
}

/// Prepare a new version of one blob in an owned record. This does no write.
/// Name the field once so that the checked placement and the value being
/// replaced always refer to the same field. A refusal returns the whole record.
///
/// Use `preferring archive` to offer a default or `to archive` to choose
/// explicitly. Omit both to follow the caller and host. See [`Blob::copy_for`]
/// when the source belongs to a different record.
#[macro_export]
macro_rules! copy_blob {
    ($record:expr, $($field:ident).+ $(, $mode:ident $choice:expr)? $(,)?) => {
        $crate::blob::__copy_blob(
            $record,
            |proxy| proxy.$($field).+,
            |value| &mut value.$($field).+,
            $crate::copy_blob!(@choice $($mode $choice)?),
        )
    };
    (@choice) => { (::core::option::Option::None, ::core::option::Option::None) };
    (@choice to $choice:expr) => {
        (::core::option::Option::Some($choice), ::core::option::Option::None)
    };
    (@choice preferring $choice:expr) => {
        (::core::option::Option::None, ::core::convert::Into::into($choice))
    };
}

#[doc(hidden)]
pub async fn __copy_blob<T: crate::Entity>(
    mut record: T,
    field: impl Fn(&T::Proxy) -> BlobField,
    access: impl FnOnce(&mut T) -> &mut Blob,
    (explicit, preference): (Option<Destination<T>>, Option<Destination<T>>),
) -> Result<T, Refused<T>> {
    let slot = access(&mut record);
    match slot.prepare_copy::<T>(field, explicit, preference).await {
        Ok(copy) => {
            *slot = copy;
            Ok(record)
        }
        Err(Refused { proposal, reason }) => {
            *slot = proposal;
            Err(Refused {
                proposal: record,
                reason,
            })
        }
    }
}

// Only the private slot is a LinqR column. This lets the typed visitor
// recover the value without exposing a selectable UUID on the model.
impl ColumnType for Slot {
    const COL: ColType = Uuid::COL;
    const DOMAIN: ScalarDomain = Uuid::DOMAIN;
    const VALIDATES: bool = Uuid::VALIDATES;

    fn to_scalar(&self) -> Scalar {
        self.version.to_scalar()
    }

    fn try_from_scalar(s: Scalar) -> Result<Self, DecodeError> {
        Ok(Self {
            version: Uuid::try_from_scalar(s)?,
            destination: None,
            content: Content::Stored(Arc::default()),
        })
    }

    fn dup(&self) -> Self {
        self.clone()
    }
}

/// A placement selector. A stored version is neither a queryable value nor
/// a projection of the content.
///
/// ```compile_fail
/// use kor_data::Blob;
/// use linqr::Queryable;
/// #[derive(Queryable)]
/// struct Document { id: i64, content: Blob }
/// let projection = Document::plan().select(|d| d.content);
/// ```
#[derive(Clone, Copy)]
pub struct BlobField(Val<Uuid>);

const MARKER: Note = Note {
    owner: "kor.data",
    key: "blob",
    value: "version",
};

impl Field for Blob {
    type Proxy = BlobField;
    type Fields = NotNested;
    type Leaf = NotAColumn;
    type NullableProxy = NotAColumn;
    type NullableFields = NotNested;
    type NullableLeaf = NotAColumn;
    const LEAVES: usize = 1;

    fn push_columns(prefix: &[&'static str], name: &'static str, out: &mut Vec<ColumnDef>) {
        let mut column = leaf_column::<Slot>(prefix, name);
        column.notes = &[MARKER];
        out.push(column);
    }

    fn make_proxy_at(_: Probe, base: u16) -> BlobField {
        BlobField(Val::field(FieldId(base)))
    }
    fn fields_at(_: u16) -> NotNested {
        NotNested
    }
    fn nullable_fields_at(_: u16) -> NotNested {
        NotNested
    }
    fn leaf_at(_: &mut PlanArena, _: u16) -> NotAColumn {
        NotAColumn
    }
    fn make_nullable_proxy_at(_: Probe, _: u16) -> NotAColumn {
        NotAColumn
    }
    fn nullable_leaf_at(_: &mut PlanArena, _: u16) -> NotAColumn {
        NotAColumn
    }

    fn scalar_at(&self, _: usize) -> Scalar {
        self.0.to_scalar()
    }
    fn duplicate(&self) -> Self {
        self.clone()
    }
    fn try_field_from_row(it: &mut dyn Iterator<Item = Scalar>) -> Result<Self, DecodeError> {
        Slot::try_from_row(it).map(Self)
    }
    fn visit_leaf<T: Queryable, V: ColumnVisitor<T>>(
        _: usize,
        _: u16,
        visitor: V,
        read: impl Fn(&T) -> &Self,
    ) -> V::Out {
        visitor.column(|row| &read(row).0)
    }
}

struct IsBlob {
    marked: bool,
}
impl<T: Queryable> ColumnVisitor<T> for IsBlob {
    type Out = bool;
    fn column<C: ColumnType>(self, _: impl Fn(&T) -> &C) -> bool {
        TypeId::of::<C>() == TypeId::of::<Slot>()
    }
    fn indirect(self, _: FieldId) -> bool {
        self.marked
    }
}

/// Identify content slots before binding a model. An optional parent hides
/// its concrete children from the visitor. For those slots only the schema
/// note survives, and an author can replace it. Check the model's declared
/// paths separately before promising complete persistence.
pub fn fields<T: HasKey>() -> Vec<FieldId> {
    T::schema()
        .columns
        .iter()
        .enumerate()
        .filter(|(_, column)| column.ty == Slot::COL)
        .filter_map(|(index, column)| {
            let field = FieldId(index as u16);
            let marked = column.note(MARKER.owner, MARKER.key) == Some(MARKER.value);
            T::visit_column(field, IsBlob { marked }).then_some(field)
        })
        .collect()
}

struct Read<'a, T>(&'a T);
impl<T: Queryable> ColumnVisitor<T> for Read<'_, T> {
    type Out = Option<Blob>;
    fn column<C: ColumnType>(self, read: impl Fn(&T) -> &C) -> Self::Out {
        (read(self.0) as &dyn Any)
            .downcast_ref::<Slot>()
            .cloned()
            .map(Blob)
    }
    fn indirect(self, _: FieldId) -> Self::Out {
        None
    }
}

/// Recover a shared handle from a concrete field. A UUID or a note alone
/// cannot manufacture access to the corresponding content.
pub fn get<T: HasKey>(record: &T, field: FieldId) -> Result<Blob, Error> {
    if usize::from(field.0) >= T::LEAVES {
        return Err(Error::InvalidValue);
    }
    T::visit_column(field, Read(record)).ok_or(Error::InvalidValue)
}

/// Resolve a typed placement choice against this model and capture.
pub fn select<T: HasKey>(selector: impl Fn(&T::Proxy) -> BlobField) -> Result<FieldId, Error> {
    let plan = T::plan().select(|row| selector(row).0);
    plan.prepare().map_err(|_| Error::InvalidValue)?;
    let mut origins = plan.projection_origins();
    match (origins.next(), origins.next()) {
        (Some(ColumnOrigin::Direct { schema, field }), None)
            if std::ptr::eq(schema, T::schema())
                && T::visit_column(field, IsBlob { marked: false }) =>
        {
            Ok(field)
        }
        _ => Err(Error::InvalidValue),
    }
}

#[cfg(test)]
mod tests;
