use std::marker::PhantomData;
use std::sync::Arc;

use crate::contract;
use linqr::entity::{ColType, ScalarDomain};
use linqr::{HasKey, policy::Policy};
use linqr_store::sql::{column_name, table_name};

use crate::{Column, Database, Dialect, Error, Session, Value};

/// A table choice for one model. Construction does not open the store.
pub struct Table<T: HasKey> {
    pub(crate) db: Database,
    pub(crate) layout: Arc<Layout>,
    pub(crate) limit: Option<Arc<crate::limit::Bound>>,
    pub(crate) reactions: Vec<crate::reaction::Compiled<T>>,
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

pub(crate) const TENANT: &str = "__kor_tenant";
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
        self.named_table::<T>(table_name(T::schema()))
    }

    /// Honor an explicit application table choice.
    pub fn named_table<T: kor_data::Entity>(
        &self,
        name: impl Into<String>,
    ) -> Result<Table<T>, Error> {
        let content =
            kor_data::provider::managed::owned_content::<T>().map_err(|_| Error::Incomplete)?;
        // Required embedded values flatten safely. An absent parent needs
        // a presence convention distinct from each nullable leaf.
        if T::schema()
            .columns
            .iter()
            .any(|c| c.required_in().is_some() || (c.path.len() > 1 && c.nullable))
        {
            return Err(Error::Unsupported);
        }
        crate::read::fields::<T>()?;
        let name = name.into();
        check_name(&name)?;
        if name.eq_ignore_ascii_case("__kor_writers")
            || name.to_ascii_lowercase().starts_with("__kor_work_")
            || name.to_ascii_lowercase().starts_with("__kor_content_")
        {
            return Err(Error::Schema);
        }
        let mut columns = Vec::new();
        for (name, primary) in [(TENANT, 1), (REVISION, 0)] {
            columns.push(Column {
                name: name.into(),
                declared: native(ColType::I64, self.dialect)?,
                nullable: false,
                primary,
            });
        }
        for (index, field) in T::schema().columns.iter().enumerate() {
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
            let key = T::KEY_FIELDS.iter().position(|f| usize::from(f.0) == index);
            if name.eq_ignore_ascii_case(ARCHIVED)
                || columns.iter().any(|c| c.name.eq_ignore_ascii_case(&name))
                || (key.is_some() && field.nullable)
            {
                return Err(Error::Schema);
            }
            columns.push(Column {
                name,
                declared: native(field.ty, self.dialect)?,
                nullable: field.nullable,
                primary: key.map_or(0, |position| position + 2),
            });
        }
        if T::KEY_FIELDS.is_empty()
            || columns.len() != T::LEAVES + 2
            || columns.iter().filter(|c| c.primary > 1).count() != T::KEY_FIELDS.len()
        {
            return Err(Error::Schema);
        }
        let unique = unique_keys::<T>(&columns)?;
        for id in &content {
            let column = &columns[2 + usize::from(id.0)];
            if !cfg!(feature = "blob")
                || column.primary != 0
                || unique.iter().any(|key| key.contains(&column.name))
            {
                return Err(Error::Unsupported);
            }
        }
        Ok(Table {
            db: self.clone(),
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
                .map(crate::content::Placement::inline::<T>)
                .collect(),
            model: PhantomData,
        })
    }
}

// A unique field belongs to its declared dimension. A narrower branch
// must not split a tenant-wide guarantee. A sole business key used to
// guarantee uniqueness by itself, but a wider primary key may no longer do so.
fn unique_keys<T: HasKey>(columns: &[Column]) -> Result<Vec<Vec<String>>, Error> {
    let mut unique = Vec::new();
    let extra = &columns[2 + T::LEAVES..];
    for field in kor_data::provider::unique_fields::<T>() {
        if field.nullable {
            return Err(Error::Unsupported);
        }
        let name = column_name(field);
        let axis = field.note("kor.data", "unique").ok_or(Error::Schema)?;
        let scoped = scope_column(axis)?;
        let mut key = vec![TENANT.into()];
        if extra.iter().any(|c| c.name == scoped) {
            key.push(scoped);
        }
        if T::KEY_FIELDS.len() == 1
            && key.len() == 1 + extra.len()
            && columns.iter().any(|c| c.primary > 1 && c.name == name)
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

    // Keep the original column positions stable for the model and its
    // revision. Every additional coordinate participates in the primary key.
    fn scoped<T: HasKey>(
        self: &Arc<Self>,
        dialect: Dialect,
        names: impl ExactSizeIterator<Item = &'static str>,
        retain: bool,
    ) -> Result<Arc<Self>, Error> {
        if names.len() == 0 && !retain {
            return Ok(self.clone());
        }
        let mut layout = self.as_ref().clone();
        // Keep the scoped lookup prefix useful even when no business ID is known.
        for column in layout.columns.iter_mut().filter(|c| c.primary > 1) {
            column.primary += names.len();
        }
        for (primary, key) in (2..).zip(names) {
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
        layout.unique = unique_keys::<T>(&layout.columns)?;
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
        keys.into_iter()
            .map(|(i, c)| {
                params.push(proposal[i].clone());
                format!("{} = {}", quote(&c.name), slot(dialect, params.len() - 1))
            })
            .collect::<Vec<_>>()
            .join(" AND ")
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

    fn verify_all(&self, session: &mut dyn Session, auxiliary: &[Layout]) -> Result<(), Error> {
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

impl<T: HasKey> Table<T> {
    pub(crate) fn scoped_layout(
        &self,
        names: impl ExactSizeIterator<Item = &'static str>,
        retain: bool,
    ) -> Result<Arc<Layout>, Error> {
        if (names.len() > 0 || retain)
            && (!self.reactions.is_empty() || !kor_data::provider::content_fields::<T>().is_empty())
        {
            // The durable work and content layouts currently carry tenant only.
            return Err(Error::Unsupported);
        }
        self.layout.scoped::<T>(self.db.dialect, names, retain)
    }

    pub(crate) fn auxiliary(&self) -> Result<Vec<Layout>, Error> {
        let work = self.work_layout()?;
        #[cfg(feature = "blob")]
        if let Some(content) = self.content_layout()? {
            return Ok(work.into_iter().chain([content]).collect());
        }
        Ok(work.into_iter().collect())
    }

    pub(crate) fn requirements(&self, policy: &Policy<T>) -> Result<Vec<u8>, Error> {
        let mut bytes = self.local_requirements(policy)?;
        if let Some(limit) = &self.limit {
            limit.attach(&self.layout, &mut bytes);
        }
        Ok(bytes)
    }

    /// The resolved physical name, including an explicit override.
    pub fn name(&self) -> &str {
        &self.layout.name
    }

    /// Check the physical layout without requiring a managed writer.
    pub async fn verify(&self) -> Result<(), Error> {
        let layout = self.layout.clone();
        let auxiliary = self.auxiliary()?;
        self.db
            .run(move |session| layout.verify_all(session, &auxiliary))
            .await
    }

    /// Check the layout and installed writer contract in one read snapshot.
    /// This never creates tables or installs rules. Each subsequent write
    /// still checks the active contract inside its own transaction.
    pub async fn verify_with(&self, policy: &Policy<T>) -> Result<(), Error> {
        let layout = self.layout.clone();
        let auxiliary = self.auxiliary()?;
        let required = self.requirements(policy)?;
        let dialect = self.db.dialect;
        self.db
            .snapshot(move |session| {
                layout.verify_all(session, &auxiliary)?;
                contract::inspect(session, dialect, &layout.name, &required)
            })
            .await
    }

    /// Create a missing table or check the existing one. Never rewrite it.
    pub async fn ensure(&self) -> Result<SchemaChange, Error>
    where
        T: kor_data::Entity,
    {
        self.ensure_with(&T::model_policy()?).await
    }

    /// Install the initial writer requirements or confirm they are unchanged.
    pub async fn ensure_with(&self, policy: &Policy<T>) -> Result<SchemaChange, Error> {
        self.install(self.layout.clone(), policy).await
    }

    /// Provision this table with the running host's declared keys and checks.
    /// No request, membership or actual key value is needed to check the layout.
    pub async fn ensure_managed(&self) -> Result<SchemaChange, Error> {
        let keys = kor_data::scope_keys::<T>().map_err(|_| Error::Incompatible)?;
        let policy = kor_data::rules::<T>().map_err(|_| Error::Incompatible)?;
        let retain = kor_data::retains::<T>().map_err(|_| Error::Incompatible)?;
        self.install(self.scoped_layout(keys.names(), retain)?, &policy)
            .await
    }

    async fn install(
        &self,
        layout: Arc<Layout>,
        policy: &Policy<T>,
    ) -> Result<SchemaChange, Error> {
        let dialect = self.db.dialect;
        if self.limit.is_some() {
            return Err(Error::Incompatible);
        }
        let required = self.local_requirements(policy)?;
        let work = self.auxiliary()?;
        self.db
            .transaction(move |session| layout.ensure(session, dialect, required, work))
            .await
    }

    /// Deliberately switch writer requirements only if the old rules still match.
    /// Audit existing violations separately. Changing the contract leaves existing rows intact.
    pub async fn change_rules(&self, old: &Policy<T>, new: &Policy<T>) -> Result<(), Error> {
        let layout = self.layout.clone();
        let dialect = self.db.dialect;
        let expected = self.requirements(old)?;
        let required = self.requirements(new)?;
        self.db
            .transaction(move |session| {
                layout.verify(session)?;
                contract::change(session, dialect, &layout.name, expected, required)?;
                Ok(())
            })
            .await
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
