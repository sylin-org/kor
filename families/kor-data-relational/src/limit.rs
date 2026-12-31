//! A bounded count has two writers. They share one compiled predicate,
//! one audit and one transaction boundary, including during adoption.
use std::sync::Arc;

use kor_data::{CountLimit, Entity, Record, Tenant, provider::Intent};
use linqr::policy::Policy;
use linqr_store::sql::{bind_relational_params, compile_relational_where};

use crate::mapping::{Layout, TENANT, quote, slot};
use crate::{Database, Dialect, Error, SchemaChange, Session, Table, Value, contract};

/// A choice of two tables and the rule that connects them.
pub struct Related<P, C> {
    parent: Table<P>,
    children: Table<C>,
    bound: Arc<Bound>,
}

/// Counts of distinct (tenant, referenced key) pairs across the store.
#[derive(Debug, Default, Copy, Clone, PartialEq, Eq)]
pub struct Audit {
    pub missing_parents: u64,
    pub over_limit: u64,
}

impl Audit {
    fn require(self) -> Result<(), Error> {
        if self.missing_parents > 0 {
            Err(Error::MissingParent)
        } else if self.over_limit > 0 {
            Err(Error::OverLimit)
        } else {
            Ok(())
        }
    }
}

impl Database {
    /// Bind both ends of a declared limit using conventional table names.
    pub fn tables<P: Entity + Record, C: Entity + Record>(
        &self,
        rule: CountLimit<P, C>,
    ) -> Result<Related<P, C>, Error> {
        self.table()?.related(self.table()?, rule)
    }
}

impl<P: Record> Table<P> {
    /// Use explicitly selected tables on one connection factory.
    pub fn related<C: Record>(
        mut self,
        mut children: Table<C>,
        rule: CountLimit<P, C>,
    ) -> Result<Related<P, C>, Error> {
        if !Arc::ptr_eq(&self.db.open, &children.db.open)
            || self.name().eq_ignore_ascii_case(children.name())
            || self.limit.is_some()
            || children.limit.is_some()
        {
            return Err(Error::Incompatible);
        }
        let bound = Arc::new(Bound::compile(&self, &children, rule)?);
        self.limit = Some(bound.clone());
        children.limit = Some(bound.clone());
        Ok(Related {
            parent: self,
            children,
            bound,
        })
    }
}

impl<P: Record, C: Record> Related<P, C> {
    /// Both bindings retain the rule, even if mounted in different hosts.
    pub fn into_tables(self) -> (Table<P>, Table<C>) {
        (self.parent, self.children)
    }

    /// Check existing rows, including rows outside the caller's read permit.
    /// This is a store administration operation. It returns totals only.
    pub async fn audit(&self) -> Result<Audit, Error> {
        let bound = self.bound.clone();
        self.parent
            .db
            .snapshot(move |session| {
                bound.parent.verify(session)?;
                bound.children.verify(session)?;
                bound.audit(session, None)
            })
            .await
    }

    /// Create or verify the two bindings together.
    pub async fn ensure(&self) -> Result<SchemaChange, Error> {
        self.ensure_with(&Policy::new(), &Policy::new()).await
    }

    /// Preserve each endpoint's own requirements alongside the shared limit.
    pub async fn ensure_with(
        &self,
        parent: &Policy<P>,
        children: &Policy<C>,
    ) -> Result<SchemaChange, Error> {
        let bound = self.bound.clone();
        let p = self.parent.requirements(parent)?;
        let c = self.children.requirements(children)?;
        self.parent
            .db
            .transaction(move |session| {
                let first = bound.parent.ensure(session, bound.dialect, p)?;
                let second = bound.children.ensure(session, bound.dialect, c)?;
                if first != second {
                    // A missing half of an installed pair needs deliberate repair.
                    return Err(Error::Incompatible);
                }
                Ok(first)
            })
            .await
    }

    /// Add the limit to two existing, independently managed tables.
    pub async fn adopt(&self) -> Result<(), Error> {
        self.adopt_with(&Policy::new(), &Policy::new()).await
    }

    /// Replace both unlinked contracts and recheck every tenant under the
    /// same transaction. An earlier read-only audit cannot authorize this.
    pub async fn adopt_with(&self, parent: &Policy<P>, children: &Policy<C>) -> Result<(), Error> {
        let bound = self.bound.clone();
        let dialect = bound.dialect;
        let old_p = contract::describe(parent, dialect)?;
        let old_c = contract::describe(children, dialect)?;
        let p = self.parent.requirements(parent)?;
        let c = self.children.requirements(children)?;
        self.parent
            .db
            .transaction(move |session| {
                bound.parent.verify(session)?;
                bound.children.verify(session)?;
                contract::change(session, dialect, &bound.parent.name, old_p, p)?;
                contract::change(session, dialect, &bound.children.name, old_c, c)?;
                bound.audit(session, None)?.require()
            })
            .await
    }
}

pub(crate) struct Bound {
    parent: Arc<Layout>,
    children: Arc<Layout>,
    key: usize,
    capacity: usize,
    owner: usize,
    dependencies: Vec<usize>,
    dialect: Dialect,
    predicate: String,
    values: Vec<Value>,
    description: Vec<u8>,
}

impl Bound {
    fn compile<P: Record, C: Record>(
        p: &Table<P>,
        c: &Table<C>,
        rule: CountLimit<P, C>,
    ) -> Result<Self, Error> {
        let dialect = p.db.dialect;
        let (chunks, recipes, params) =
            compile_relational_where(rule.rows(), dialect, linqr_store::StorageError::unsupported)
                .map_err(|_| Error::Unsupported)?;
        let predicate = chunks.render(dialect.capabilities().placeholder_style);
        let values =
            bind_relational_params(&recipes, &params, dialect).map_err(|_| Error::Unsupported)?;
        // Two leading physical columns hold the tenant and revision.
        let key = 2 + usize::from(P::KEY_FIELDS[0].0);
        let capacity = 2 + usize::from(rule.capacity().0);
        let owner = 2 + usize::from(rule.owner().0);
        let mut dependencies = vec![owner];
        rule.rows().visit_columns(false, |field, _| {
            dependencies.push(2 + usize::from(field.0))
        });
        dependencies.sort_unstable();
        dependencies.dedup();
        let mut description = Vec::new();
        for schema in [P::schema(), C::schema()] {
            let fingerprint = linqr_store::schema_fingerprint(
                schema,
                "kor/count/1",
                linqr_store::sql::column_name,
            )
            .map_err(|_| Error::Schema)?;
            contract::segment(&mut description, fingerprint.as_bytes());
        }
        for part in [
            p.name(),
            c.name(),
            &p.layout.columns[key].name,
            &p.layout.columns[capacity].name,
            &c.layout.columns[owner].name,
            &predicate,
        ] {
            contract::segment(&mut description, part.as_bytes());
        }
        contract::encode(&mut description, values.clone())?;
        Ok(Self {
            parent: p.layout.clone(),
            children: c.layout.clone(),
            key,
            capacity,
            owner,
            dependencies,
            dialect,
            predicate,
            values,
            description,
        })
    }

    pub fn attach(&self, layout: &Layout, bytes: &mut Vec<u8>) {
        bytes.extend([0xfe, u8::from(layout.name == self.parent.name)]);
        contract::segment(bytes, &self.description);
    }

    // Only a new owner can gain a child. Leaving an owner cannot break
    // an upper bound. Retained references still require a live parent.
    pub fn affected(
        &self,
        session: &mut dyn Session,
        layout: &Layout,
        params: &[Value],
        intent: Intent,
    ) -> Result<Option<Value>, Error> {
        let (owner, fields) = if layout.name == self.parent.name {
            (self.key, std::slice::from_ref(&self.capacity))
        } else {
            (self.owner, self.dependencies.as_slice())
        };
        if params[owner] == Value::Null {
            return Ok(None);
        }
        if matches!(intent, Intent::Edit(_)) {
            let selected = fields
                .iter()
                .map(|&i| quote(&layout.columns[i].name))
                .collect::<Vec<_>>()
                .join(", ");
            let mut keys = Vec::new();
            let filter = layout
                .columns
                .iter()
                .enumerate()
                .filter(|(_, col)| col.primary != 0)
                .map(|(i, col)| {
                    keys.push(params[i].clone());
                    format!(
                        "{} = {}",
                        quote(&col.name),
                        slot(self.dialect, keys.len() - 1)
                    )
                })
                .collect::<Vec<_>>()
                .join(" AND ");
            let sql = format!(
                "SELECT {selected} FROM {} WHERE {filter}",
                quote(&layout.name)
            );
            let rows = session.query(&sql, &keys)?;
            if let [old] = rows.as_slice()
                && old.iter().eq(fields.iter().map(|&i| &params[i]))
            {
                // The conditional edit still has to match its full revision.
                return Ok(None);
            }
        }
        Ok(Some(params[owner].clone()))
    }

    pub fn check(
        &self,
        session: &mut dyn Session,
        tenant: Tenant,
        key: Value,
    ) -> Result<(), Error> {
        self.audit(session, Some((tenant, key)))?.require()
    }

    fn audit(
        &self,
        session: &mut dyn Session,
        focus: Option<(Tenant, Value)>,
    ) -> Result<Audit, Error> {
        let tenant = quote(TENANT);
        let owner = quote(&self.children.columns[self.owner].name);
        let mut params = self.values.clone();
        let filter = if let Some((scope, key)) = focus {
            let ts = slot(self.dialect, params.len());
            let ks = slot(self.dialect, params.len() + 1);
            params.extend([Value::I64(scope.0), key]);
            format!(" AND {tenant} = {ts} AND {owner} = {ks}")
        } else {
            String::new()
        };
        let sql = format!(
            "SELECT COUNT(*) FILTER (WHERE p.{tenant} IS NULL),
            COUNT(*) FILTER (WHERE g.amount > p.{capacity})
            FROM (SELECT {tenant} AS scoped, {owner} AS holder,
                    COUNT(*) FILTER (WHERE {predicate}) AS amount
                  FROM {children} WHERE {owner} IS NOT NULL{filter}
                  GROUP BY {tenant}, {owner}) g
            LEFT JOIN {parent} p ON p.{tenant} = g.scoped AND p.{key} = g.holder",
            capacity = quote(&self.parent.columns[self.capacity].name),
            key = quote(&self.parent.columns[self.key].name),
            parent = quote(&self.parent.name),
            children = quote(&self.children.name),
            predicate = self.predicate
        );
        let rows = session.query(&sql, &params)?;
        if let [row] = rows.as_slice()
            && let [Value::I64(missing), Value::I64(over)] = row.as_slice()
        {
            return Ok(Audit {
                missing_parents: (*missing).try_into().map_err(|_| Error::InvalidValue)?,
                over_limit: (*over).try_into().map_err(|_| Error::InvalidValue)?,
            });
        }
        Err(Error::InvalidValue)
    }
}
