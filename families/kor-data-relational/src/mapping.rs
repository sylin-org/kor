use std::marker::PhantomData;
use std::sync::Arc;

use crate::contract;
use kor_data::provider::{Descriptor, Partition, Requirements};
use linqr::entity::{ColType, ScalarDomain};
use linqr::{HasKey, policy::Policy};
use linqr_store::sql::{column_name, table_name};

use crate::{Column, Database, Dialect, Error, Session, Value};

/// A table choice for one model. Construction does not open the store.
impl<T: HasKey> kor_data::provider::Mapped<T> for Table<T> {}
pub struct Table<T> {
    pub(crate) descriptor: Descriptor,
    pub(crate) db: Database,
    pub(crate) layout: Arc<Layout>,
    // Only a configured source is tied to one physical layout. Data passes
    // its shape without the caller's residual key values.
    pub(crate) bound: Option<Box<Partition>>,
    pub(crate) fixed: bool,
    pub(crate) limit: Option<Arc<crate::limit::Bound>>,
    pub(crate) reactions: Vec<crate::reaction::Compiled>,
    #[cfg(feature = "blob")]
    pub(crate) placements: Vec<crate::content::Placement>,
    model: PhantomData<fn() -> T>,
}

#[derive(Clone)]
pub(crate) struct Layout {
    pub name: String,
    pub columns: Vec<Column>,
    pub(crate) unique: Vec<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemaChange {
    Created,
    Unchanged,
}

pub(crate) const ARCHIVED: &str = "__kor_archived";
pub(crate) const REVISION: &str = "__kor_revision";

pub(crate) fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

pub(crate) fn scope_column(key: &str) -> Result<String, Error> {
    let name = format!("__kor_scope_{key}");
    check_name(&name)?;
    Ok(name)
}

pub(crate) fn check_name(name: &str) -> Result<(), Error> {
    // PostgreSQL truncates ordinary identifiers beyond 63 bytes.
    if name.is_empty() || name.contains('\0') || name.len() > 63 {
        return Err(Error::Schema);
    }
    Ok(())
}

pub(crate) fn native(ty: ColType, dialect: Dialect) -> Result<String, Error> {
    use ColType::*;
    use Dialect::{Postgres, SqliteHeadless};
    Ok(match (ty, dialect) {
        (I64 | U64 | Bool, SqliteHeadless) => "INTEGER",
        (Uuid | Bytes, SqliteHeadless) => "BLOB",
        (Text | Sym, SqliteHeadless | Postgres) => "TEXT",
        (I64 | U64, Postgres) => "BIGINT",
        (Bool, Postgres) => "BOOLEAN",
        (Uuid, Postgres) => "UUID",
        (Bytes, Postgres) => "BYTEA",
        _ => return Err(Error::Unsupported),
    }
    .into())
}

impl Database {
    /// Map a model using its conventional name or the declared relational name.
    pub fn table<T: kor_data::Entity>(&self) -> Result<Table<T>, Error> {
        self.conventional(Descriptor::of::<T>().map_err(|_| Error::Schema)?)
    }
    pub(crate) fn conventional<T>(&self, descriptor: Descriptor) -> Result<Table<T>, Error> {
        let schema = descriptor.schema;
        let fixed = schema.note(linqr_store::sql::OWNER, "table").is_some();
        let mut name = table_name(schema);
        if !fixed && let Some(logical) = descriptor.name {
            name = logical.rsplit('.').next().unwrap().to_owned();
        }
        let mut table = self.map::<T>(descriptor, name)?;
        table.fixed = fixed;
        Ok(table)
    }

    /// Honor an explicit application table choice.
    pub fn named_table<T: kor_data::Entity>(
        &self,
        name: impl Into<String>,
    ) -> Result<Table<T>, Error> {
        self.map(
            Descriptor::of::<T>().map_err(|_| Error::Schema)?,
            name.into(),
        )
    }
    fn map<T>(&self, descriptor: Descriptor, name: String) -> Result<Table<T>, Error> {
        let schema = descriptor.schema;
        let content = (descriptor.content)().map_err(|_| Error::Incomplete)?;
        // Required embedded values flatten safely. An absent parent needs
        // a presence convention distinct from each nullable leaf.
        if schema
            .columns
            .iter()
            .any(|c| c.required_in().is_some() || (c.path.len() > 1 && c.nullable))
        {
            return Err(Error::Unsupported);
        }
        check_name(&name)?;
        if name.to_ascii_lowercase().contains("__k_")
            || name.eq_ignore_ascii_case("__kor_writers")
            || name.to_ascii_lowercase().starts_with("__kor_work_")
            || name.to_ascii_lowercase().starts_with("__kor_content_")
        {
            return Err(Error::Schema);
        }
        let mut columns = Vec::<Column>::with_capacity(schema.columns.len());
        for (index, field) in schema.columns.iter().enumerate() {
            let name = column_name(field);
            check_name(&name)?;
            if field.ty == ColType::Sym {
                // LinqR ranks every label in SQL and decodes by its u16 position.
                let labels = field.variants.ok_or(Error::Schema)?;
                if labels.is_empty() || field.domain != ScalarDomain::Enum(labels) {
                    return Err(Error::Schema);
                }
                if labels.len() > usize::from(u16::MAX) + 1
                    || labels.iter().any(|label| label.contains('\0'))
                {
                    return Err(Error::Unsupported);
                }
            }
            let key = schema.key.iter().position(|f| usize::from(f.0) == index);
            if name.eq_ignore_ascii_case(ARCHIVED)
                || name.eq_ignore_ascii_case(REVISION)
                || columns.iter().any(|c| c.name.eq_ignore_ascii_case(&name))
                || (key.is_some() && field.nullable)
            {
                return Err(Error::Schema);
            }
            columns.push(Column {
                name,
                declared: native(field.ty, self.dialect)?,
                nullable: field.nullable,
                primary: key.map_or(0, |position| position + 1),
            });
        }
        if schema.key.is_empty()
            || columns.iter().filter(|c| c.primary != 0).count() != schema.key.len()
        {
            return Err(Error::Schema);
        }
        let unique = unique_keys(schema, &columns)?;
        for id in &content {
            let column = &columns[usize::from(id.0)];
            if !cfg!(feature = "blob")
                || column.primary != 0
                || unique.iter().any(|key| key.contains(&column.name))
            {
                return Err(Error::Unsupported);
            }
        }
        Ok(Table {
            descriptor,
            db: self.clone(),
            fixed: true,
            bound: None,
            layout: Arc::new(Layout {
                name,
                columns,
                unique,
            }),
            limit: None,
            reactions: Vec::new(),
            #[cfg(feature = "blob")]
            placements: content
                .into_iter()
                .map(|id| crate::content::Placement::inline(schema, id))
                .collect(),
            model: PhantomData,
        })
    }
}

// A plain claim covers the whole mapping. Only its declared key may
// narrow it. Extra coordinates can make even a single ID need an index.
fn unique_keys(
    schema: &'static linqr::entity::Schema,
    columns: &[Column],
) -> Result<Vec<Vec<String>>, Error> {
    let mut unique = Vec::new();
    let extra = &columns[schema.columns.len()..];
    for field in kor_data::provider::unique_fields(schema) {
        if field.nullable {
            return Err(Error::Unsupported);
        }
        let name = column_name(field);
        let axis = field.note("kor.data", "unique").ok_or(Error::Schema)?;
        let scoped = scope_column(axis)?;
        let mut key = Vec::new();
        if extra.iter().any(|c| c.name == scoped) {
            key.push(scoped);
        }
        if schema.key.len() == 1
            && key.len() == extra.len()
            && columns.iter().any(|c| c.primary != 0 && c.name == name)
        {
            continue;
        }
        key.push(name);
        unique.push(key);
    }
    unique.sort();
    Ok(unique)
}

fn archive_column(dialect: Dialect) -> Result<Column, Error> {
    Ok(Column {
        name: ARCHIVED.into(),
        declared: native(ColType::Bool, dialect)?,
        nullable: false,
        primary: 0,
    })
}

impl Layout {
    pub(crate) fn retained(&self) -> bool {
        self.columns.last().is_some_and(|c| c.name == ARCHIVED)
    }

    pub(crate) fn sequenced(&self) -> bool {
        self.columns.last().is_some_and(|c| c.name == REVISION)
    }

    // Model fields keep their declaration order. Coordinates extend the key.
    fn scoped(
        self: &Arc<Self>,
        schema: &'static linqr::entity::Schema,
        dialect: Dialect,
        names: impl ExactSizeIterator<Item = &'static str>,
        retain: bool,
    ) -> Result<Arc<Self>, Error> {
        if names.len() == 0 && !retain {
            return Ok(self.clone());
        }
        let mut layout = self.as_ref().clone();
        // Keep the scoped lookup prefix useful even when no business ID is known.
        for column in layout.columns.iter_mut().filter(|c| c.primary != 0) {
            column.primary += names.len();
        }
        for (primary, key) in (1..).zip(names) {
            let name = scope_column(key)?;
            if layout
                .columns
                .iter()
                .any(|c| c.name.eq_ignore_ascii_case(&name))
            {
                return Err(Error::Schema);
            }
            layout.columns.push(Column {
                name,
                // Exact identity must survive both a NUL and the database collation.
                declared: native(ColType::Bytes, dialect)?,
                nullable: false,
                primary,
            });
        }
        layout.unique = unique_keys(schema, &layout.columns)?;
        // Membership never changes an identity or releases a unique key.
        if retain {
            layout.columns.push(archive_column(dialect)?);
        }
        Ok(Arc::new(layout))
    }

    pub fn keys(&self) -> Vec<&Column> {
        let mut keys: Vec<_> = self.columns.iter().filter(|c| c.primary != 0).collect();
        keys.sort_by_key(|c| c.primary);
        keys
    }

    pub(crate) fn key_predicate(&self, dialect: Dialect, start: usize) -> String {
        self.keys()
            .iter()
            .enumerate()
            .map(|(i, c)| format!("{} = {}", quote(&c.name), slot(dialect, start + i)))
            .collect::<Vec<_>>()
            .join(" AND ")
    }

    /// Bind the full identity in primary key order, after any predicate arguments.
    pub(crate) fn key_filter(
        &self,
        dialect: Dialect,
        proposal: &[Value],
        params: &mut Vec<Value>,
    ) -> String {
        let mut keys = self
            .columns
            .iter()
            .enumerate()
            .filter(|(_, c)| c.primary != 0)
            .collect::<Vec<_>>();
        keys.sort_by_key(|(_, c)| c.primary);
        let start = params.len();
        params.extend(keys.into_iter().map(|(i, _)| proposal[i].clone()));
        self.key_predicate(dialect, start)
    }

    pub(crate) fn ensure(
        &self,
        session: &mut dyn Session,
        dialect: Dialect,
        required: Vec<u8>,
        auxiliary: Vec<Layout>,
    ) -> Result<SchemaChange, Error> {
        let missing = session.columns(&self.name)?.is_empty();
        if missing {
            session.execute(&self.create(dialect), &[])?;
            for work in &auxiliary {
                session.execute(&work.create(dialect), &[])?;
            }
        }
        self.verify_all(session, &auxiliary)?;
        if missing {
            contract::install(session, dialect, &self.name, required)?;
            Ok(SchemaChange::Created)
        } else {
            contract::check(session, dialect, &self.name, &required)?;
            Ok(SchemaChange::Unchanged)
        }
    }

    pub(crate) fn create(&self, dialect: Dialect) -> String {
        let fields = self
            .columns
            .iter()
            .map(|col| {
                let required = if col.nullable { "" } else { " NOT NULL" };
                let collation = if dialect == Dialect::Postgres && col.declared == "TEXT" {
                    " COLLATE \"C\""
                } else {
                    ""
                };
                format!("{} {}{collation}{required}", quote(&col.name), col.declared)
            })
            .collect::<Vec<_>>()
            .join(", ");
        let keys = self
            .keys()
            .iter()
            .map(|col| quote(&col.name))
            .collect::<Vec<_>>()
            .join(", ");
        let mut constraints = format!("PRIMARY KEY ({keys})");
        for key in &self.unique {
            let names = key.iter().map(|c| quote(c)).collect::<Vec<_>>().join(", ");
            constraints.push_str(&format!(", UNIQUE ({names})"));
        }
        let strict = if dialect == Dialect::SqliteHeadless {
            " STRICT"
        } else {
            ""
        };
        format!(
            "CREATE TABLE {} ({fields}, {constraints}){strict}",
            quote(&self.name)
        )
    }

    pub(crate) fn verify_all(
        &self,
        session: &mut dyn Session,
        auxiliary: &[Layout],
    ) -> Result<(), Error> {
        self.verify(session)?;
        for table in auxiliary {
            table.verify(session)?;
        }
        Ok(())
    }

    pub fn verify(&self, session: &mut dyn Session) -> Result<(), Error> {
        let columns = session.columns(&self.name)?;
        if columns.len() != self.columns.len() || !self.columns.iter().all(|c| columns.contains(c))
        {
            return Err(Error::Schema);
        }
        let mut actual = session.unique_keys(&self.name)?;
        actual.sort();
        if actual != self.unique {
            return Err(Error::Schema);
        }
        Ok(())
    }
}

impl<T> Table<T> {
    /// Resolve one operation's table before opening a session. A narrower
    /// partition cannot enforce a unique key shared by several tables.
    pub(crate) fn partition_layout(
        &self,
        partition: &Partition,
        retain: bool,
    ) -> Result<Arc<Layout>, kor_data::Error> {
        // Auxiliary tables have no mapping for additional scope keys.
        let scoped = partition.has_name() || !partition.keys.is_empty() || retain;
        if (partition.has_name() && self.limit.is_some()) || (scoped && self.has_auxiliary()) {
            return Err(Error::Unsupported.into());
        }
        if let Some(shape) = &self.bound {
            if !shape.same_layout(partition) || retain != self.layout.retained() {
                return Err(kor_data::Error::Incompatible);
            }
            return Ok(self.layout.clone());
        }
        for field in kor_data::provider::unique_fields(self.descriptor.schema) {
            let axis = field.note("kor.data", "unique").ok_or(Error::Schema)?;
            if partition.is_split(axis) {
                return Err(kor_data::Error::Incompatible);
            }
        }
        let name = partition.relation(self.name(), self.fixed)?;
        let keys = partition.keys.iter().map(|k| k.0);
        let mut layout =
            self.layout
                .scoped(self.descriptor.schema, self.db.dialect, keys, retain)?;
        if layout.name != name {
            check_name(&name)?;
            Arc::make_mut(&mut layout).name = name;
        }
        Ok(layout)
    }

    pub(crate) fn can_enlist(&self) -> bool {
        #[cfg(feature = "blob")]
        if self
            .placements
            .iter()
            .any(crate::content::Placement::external_io)
        {
            return false;
        }
        self.reactions
            .iter()
            .all(|r| r.reaction.transition == kor_data::Transition::WhileMatching)
    }

    pub(crate) fn has_content(&self) -> bool {
        #[cfg(feature = "blob")]
        {
            !self.placements.is_empty()
        }
        #[cfg(not(feature = "blob"))]
        {
            false
        }
    }

    pub(crate) fn has_auxiliary(&self) -> bool {
        !self.reactions.is_empty() || self.has_content()
    }

    pub(crate) fn auxiliary(&self) -> Result<Vec<Layout>, Error> {
        let work = self.work_layout()?;
        #[cfg(feature = "blob")]
        if let Some(content) = self.content_layout()? {
            return Ok(work.into_iter().chain([content]).collect());
        }
        Ok(work.into_iter().collect())
    }

    pub(crate) fn requirements(&self, policy: &dyn Requirements) -> Result<Vec<u8>, Error> {
        let mut bytes = self.local_requirements(policy)?;
        if let Some(limit) = &self.limit {
            limit.attach(&self.layout, &mut bytes);
        }
        Ok(bytes)
    }
}
impl<T: HasKey> Table<T> {
    /// Administration has no member. It can still determine every residual
    /// key and retention column from the running application's declarations.
    pub(crate) fn effective_layout(&self) -> Result<Arc<Layout>, Error> {
        let Some(shape) = Partition::declared::<T>().map_err(administrative_error)? else {
            return Ok(self.layout.clone());
        };
        let retain = kor_data::retains::<T>().map_err(administrative_error)?;
        self.partition_layout(&shape, retain)
            .map_err(administrative_error)
    }

    pub(crate) fn effective_policy(&self) -> Result<Arc<Policy<T>>, Error>
    where
        T: kor_data::Entity,
    {
        match kor_data::provider::installed_rules::<T>().map_err(|_| Error::Incompatible)? {
            Some(policy) => Ok(policy),
            None => Ok(Arc::new(T::model_policy()?)),
        }
    }
}
impl<T> Table<T> {
    /// The resolved physical name, including an explicit override.
    pub fn name(&self) -> &str {
        &self.layout.name
    }
}
impl<T: HasKey> Table<T> {
    /// Check the physical layout without requiring a managed writer.
    pub async fn verify(&self) -> Result<(), Error> {
        let layout = self.effective_layout()?;
        let auxiliary = self.auxiliary()?;
        self.db
            .snapshot(move |session| layout.verify_all(session, &auxiliary))
            .await
    }

    /// Check the layout and installed writer contract in one read snapshot.
    /// This never creates tables or installs rules. Each subsequent write
    /// still checks the active contract inside its own transaction.
    pub async fn verify_with(&self, policy: &Policy<T>) -> Result<(), Error> {
        self.verify_layout(self.effective_layout()?, policy).await
    }
}
impl<T> Table<T> {
    async fn verify_layout(
        &self,
        layout: Arc<Layout>,
        policy: &dyn Requirements,
    ) -> Result<(), Error> {
        let auxiliary = self.auxiliary()?;
        let limit = self.limit.clone();
        let required = self.requirements(policy)?;
        let dialect = self.db.dialect;
        self.db
            .snapshot(move |session| {
                layout.verify_all(session, &auxiliary)?;
                let actual = contract::inspect(session, dialect, &layout.name)?;
                if let Some(limit) = limit {
                    limit.retention(&layout, &required, &actual)?;
                } else if actual != required {
                    return Err(Error::Incompatible);
                }
                Ok(())
            })
            .await
    }
}
impl<T: HasKey> Table<T> {
    /// Create a missing table or check the existing one. Never rewrite it.
    pub async fn ensure(&self) -> Result<SchemaChange, Error>
    where
        T: kor_data::Entity,
    {
        self.ensure_with(&*self.effective_policy()?).await
    }

    /// Install the initial writer requirements or confirm they are unchanged.
    pub async fn ensure_with(&self, policy: &Policy<T>) -> Result<SchemaChange, Error> {
        let install = self.install(self.effective_layout()?, policy)?;
        self.db.provision(install).await
    }

    /// Provision this table with the running host's declared keys and checks.
    /// No request, membership or actual key value is needed to check the layout.
    pub async fn ensure_managed(&self) -> Result<SchemaChange, Error>
    where
        T: kor_data::Entity,
    {
        let policy = kor_data::rules::<T>().map_err(|_| Error::Incompatible)?;
        self.ensure_with(&policy).await
    }
}
impl<T: 'static> Table<T> {
    pub(crate) async fn ensure_partition(
        &self,
        partition: &Partition,
        policy: &dyn Requirements,
    ) -> Result<SchemaChange, kor_data::Error> {
        let layout = self.partition_layout(partition, (self.descriptor.retained)()?)?;
        let install = self.install(layout, policy)?;
        self.db
            .managed(
                crate::transaction::Operation::Provision,
                move |session, _| install(session),
            )
            .await
    }

    fn install(
        &self,
        layout: Arc<Layout>,
        policy: &dyn Requirements,
    ) -> Result<impl FnOnce(&mut dyn Session) -> Result<SchemaChange, Error> + use<T>, Error> {
        let dialect = self.db.dialect;
        if self.limit.is_some() {
            return Err(Error::Incompatible);
        }
        let required = self.local_requirements(policy)?;
        let work = self.auxiliary()?;
        Ok(move |session: &mut dyn Session| layout.ensure(session, dialect, required, work))
    }
}
impl<T: HasKey> Table<T> {
    /// Deliberately switch writer requirements only if the old rules still match.
    /// Audit existing violations separately. Changing the contract leaves existing rows intact.
    pub async fn change_rules(&self, old: &Policy<T>, new: &Policy<T>) -> Result<(), Error> {
        self.change_layout_rules(self.effective_layout()?, old, new)
            .await
    }
}
impl<T> Table<T> {
    async fn change_layout_rules(
        &self,
        layout: Arc<Layout>,
        old: &dyn Requirements,
        new: &dyn Requirements,
    ) -> Result<(), Error> {
        let dialect = self.db.dialect;
        let auxiliary = self.auxiliary()?;
        let limit = self.limit.clone();
        let mut expected = self.requirements(old)?;
        let mut required = self.requirements(new)?;
        self.db
            .transaction(move |session| {
                layout.verify_all(session, &auxiliary)?;
                if let Some(limit) = limit {
                    // Changing local rules must keep the other writer's
                    // retention obligations, even in a one-sided host.
                    let actual = contract::inspect(session, dialect, &layout.name)?;
                    let retention = limit.retention(&layout, &expected, &actual)?;
                    retention.attach(&mut expected);
                    retention.attach(&mut required);
                }
                contract::change(session, dialect, &layout.name, expected, required)?;
                Ok(())
            })
            .await
    }
}

impl kor_data::provider::Catalog for Table<()> {
    fn pending(
        &self,
    ) -> linqr::BoxFuture<'_, Result<Vec<kor_data::Pending<Vec<linqr::ir::Scalar>>>, kor_data::Error>>
    {
        Box::pin(async move {
            Ok(crate::outbox::rows(
                &self.db,
                Arc::new(self.work_layout()?.ok_or(Error::Unsupported)?),
                self.descriptor.schema,
            )
            .await?)
        })
    }
    fn verify<'a>(
        &'a self,
        partition: &'a Partition,
        policy: &'a dyn Requirements,
    ) -> linqr::BoxFuture<'a, Result<(), kor_data::Error>> {
        Box::pin(async move {
            let layout = self.partition_layout(partition, (self.descriptor.retained)()?)?;
            Ok(self.verify_layout(layout, policy).await?)
        })
    }

    fn change_rules<'a>(
        &'a self,
        partition: &'a Partition,
        old: &'a dyn Requirements,
        new: &'a dyn Requirements,
    ) -> linqr::BoxFuture<'a, Result<(), kor_data::Error>> {
        Box::pin(async move {
            let layout = self.partition_layout(partition, (self.descriptor.retained)()?)?;
            Ok(self.change_layout_rules(layout, old, new).await?)
        })
    }
}

fn administrative_error(error: kor_data::Error) -> Error {
    match error {
        kor_data::Error::IncompleteCoverage => Error::IncompleteCoverage,
        kor_data::Error::Provider(error) => error
            .downcast::<Error>()
            .map_or(Error::Incompatible, |e| *e),
        _ => Error::Incompatible,
    }
}

pub(crate) fn slot(dialect: Dialect, i: usize) -> String {
    use linqr_store::sql::PlaceholderStyle;
    let marker = match dialect.capabilities().placeholder_style {
        PlaceholderStyle::DollarNumbered => '$',
        PlaceholderStyle::QuestionNumbered => '?',
    };
    format!("{marker}{}", i + 1)
}
