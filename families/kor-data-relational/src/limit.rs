//! A bounded count has two writers. They share one compiled predicate,
//! one audit and one transaction boundary, including during adoption.
use std::sync::Arc;

use kor_data::{
    CountLimit, Entity, Record,
    provider::{Intent, Partition},
};
use linqr::policy::Policy;

use crate::mapping::{Layout, TENANT, quote, slot};
use crate::{Database, Dialect, Error, SchemaChange, Session, Table, Value, contract};

/// A choice of two tables and the rule that connects them.
pub struct Related<P: Record, C: Record> {
    pub(crate) parent: Table<P>,
    pub(crate) children: Table<C>,
    pub(crate) rule: CountLimit<P, C>,
    pub(crate) bound: Arc<Bound>,
}

// A writer must account for the other table even in a host that only
// mounts this end. Both contracts change when either model gains a bin.
// Ordinary pairs keep their original bytes. An old writer cannot match
// a contract whose count or parent check now depends on membership.
#[derive(Clone, Copy, Default)]
pub(crate) struct Retention {
    parent: bool,
    children: bool,
}

impl Retention {
    pub(crate) fn attach(self, bytes: &mut Vec<u8>) {
        if self.parent || self.children {
            bytes.extend([0xfa, u8::from(self.parent), u8::from(self.children)]);
        }
    }
}

/// Counts of distinct referenced keys in each scope across the store.
#[derive(Debug, Default, Copy, Clone, PartialEq, Eq)]
pub struct Audit {
    pub missing_parents: u64,
    pub over_limit: u64,
}

impl Audit {
    pub(crate) fn require(self) -> Result<(), Error> {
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
    /// Install both writers using the keys and policies assembled in this host.
    /// Refuse a relationship that would span different sets of scope keys.
    pub async fn ensure_related<C: Record>(
        &self,
        children: &Table<C>,
    ) -> Result<SchemaChange, Error> {
        let p = kor_data::rules::<P>().map_err(|_| Error::Incompatible)?;
        let c = kor_data::rules::<C>().map_err(|_| Error::Incompatible)?;
        self.install_pair(children, &p, &c).await
    }

    async fn install_pair<C: Record>(
        &self,
        children: &Table<C>,
        parent_policy: &Policy<P>,
        child_policy: &Policy<C>,
    ) -> Result<SchemaChange, Error> {
        let (Some(bound), Some(other)) = (&self.limit, &children.limit) else {
            return Err(Error::Incompatible);
        };
        if !Arc::ptr_eq(bound, other)
            || self.name() != bound.parent.name
            || children.name() != bound.children.name
        {
            return Err(Error::Incompatible);
        }
        let bound = bound.administer(self.effective_layout()?, children.effective_layout()?)?;
        let retention = bound.membership();
        let mut p = self.requirements(parent_policy)?;
        let mut c = children.requirements(child_policy)?;
        retention.attach(&mut p);
        retention.attach(&mut c);
        let parent_work = self.auxiliary()?;
        let child_work = children.auxiliary()?;
        let dialect = bound.dialect;
        self.db
            .provision(move |session| {
                let first = bound.parent.ensure(session, dialect, p, parent_work)?;
                let second = bound.children.ensure(session, dialect, c, child_work)?;
                if first != second {
                    return Err(Error::Incompatible);
                }
                Ok(first)
            })
            .await
    }

    /// Use explicitly selected tables on one connection factory.
    pub fn related<C: Record>(
        mut self,
        mut children: Table<C>,
        rule: CountLimit<P, C>,
    ) -> Result<Related<P, C>, Error> {
        if !Arc::ptr_eq(&self.db.open, &children.db.open)
            || self.db.owner != children.db.owner
            || self.layout.has_tenant() != children.layout.has_tenant()
            || self.name().eq_ignore_ascii_case(children.name())
            || self.limit.is_some()
            || children.limit.is_some()
        {
            return Err(Error::Incompatible);
        }
        let bound = Arc::new(Bound::compile(&self, &children, &rule)?);
        self.limit = Some(bound.clone());
        children.limit = Some(bound.clone());
        Ok(Related {
            parent: self,
            children,
            rule,
            bound,
        })
    }
}

impl<P: Record, C: Record> Related<P, C> {
    fn effective_bound(&self) -> Result<Arc<Bound>, Error> {
        self.bound.administer(
            self.parent.effective_layout()?,
            self.children.effective_layout()?,
        )
    }

    /// Both bindings retain the rule, even if mounted in different hosts.
    pub fn into_tables(self) -> (Table<P>, Table<C>) {
        (self.parent, self.children)
    }

    /// Check existing rows, including rows outside the caller's read permit.
    /// This is a store administration operation. It returns totals only.
    pub async fn audit(&self) -> Result<Audit, Error> {
        let bound = self.effective_bound()?;
        let parent_work = self.parent.auxiliary()?;
        let child_work = self.children.auxiliary()?;
        self.parent
            .db
            .snapshot(move |session| {
                bound.parent.verify_all(session, &parent_work)?;
                bound.children.verify_all(session, &child_work)?;
                bound.audit(session, None)
            })
            .await
    }

    /// Create or verify the two bindings together.
    pub async fn ensure(&self) -> Result<SchemaChange, Error>
    where
        P: Entity,
        C: Entity,
    {
        self.ensure_with(
            &*self.parent.effective_policy()?,
            &*self.children.effective_policy()?,
        )
        .await
    }

    /// Preserve each endpoint's own requirements alongside the shared limit.
    pub async fn ensure_with(
        &self,
        parent: &Policy<P>,
        children: &Policy<C>,
    ) -> Result<SchemaChange, Error> {
        self.parent
            .install_pair(&self.children, parent, children)
            .await
    }

    /// Add the limit to two existing, independently managed tables.
    pub async fn adopt(&self) -> Result<(), Error>
    where
        P: Entity,
        C: Entity,
    {
        self.adopt_with(
            &*self.parent.effective_policy()?,
            &*self.children.effective_policy()?,
        )
        .await
    }

    /// Replace both unlinked contracts and recheck all rows under the
    /// same transaction. An earlier read-only audit cannot authorize this.
    pub async fn adopt_with(&self, parent: &Policy<P>, children: &Policy<C>) -> Result<(), Error> {
        let bound = self.effective_bound()?;
        let dialect = bound.dialect;
        let old_p = self.parent.local_requirements(parent)?;
        let old_c = self.children.local_requirements(children)?;
        let mut p = self.parent.requirements(parent)?;
        let mut c = self.children.requirements(children)?;
        bound.attach_retention(&mut p);
        bound.attach_retention(&mut c);
        let parent_work = self.parent.auxiliary()?;
        let child_work = self.children.auxiliary()?;
        self.parent
            .db
            .transaction(move |session| {
                bound.parent.verify_all(session, &parent_work)?;
                bound.children.verify_all(session, &child_work)?;
                contract::change(session, dialect, &bound.parent.name, old_p, p)?;
                contract::change(session, dialect, &bound.children.name, old_c, c)?;
                bound.audit(session, None)?.require()
            })
            .await
    }
}

#[derive(Clone)]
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
        rule: &CountLimit<P, C>,
    ) -> Result<Self, Error> {
        let dialect = p.db.dialect;
        let (chunks, values) = contract::predicate(rule.rows(), dialect)?;
        let predicate = chunks.render(dialect.capabilities().placeholder_style);
        let key = p.layout.offset() + usize::from(P::KEY_FIELDS[0].0);
        let capacity = p.layout.offset() + usize::from(rule.capacity().0);
        let owner = c.layout.offset() + usize::from(rule.owner().0);
        let mut dependencies = vec![owner];
        rule.rows().visit_columns(false, |field, _| {
            dependencies.push(c.layout.offset() + usize::from(field.0))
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

    /// Bind the already compiled rule to the two layouts as a pair. The
    /// compiler keeps the model columns in place. Scope columns follow them,
    /// before the optional membership flag, and must match at both ends.
    pub(crate) fn administer(
        self: &Arc<Self>,
        parent: Arc<Layout>,
        children: Arc<Layout>,
    ) -> Result<Arc<Self>, Error> {
        if Arc::ptr_eq(&self.parent, &parent) && Arc::ptr_eq(&self.children, &children) {
            return Ok(self.clone());
        }
        fn axes<'a>(base: &Layout, layout: &'a Layout) -> Result<&'a [crate::Column], Error> {
            if layout.name != base.name || layout.has_tenant() != base.has_tenant() {
                return Err(Error::Incompatible);
            }
            let end = layout.columns.len() - usize::from(layout.retained());
            layout
                .columns
                .get(base.columns.len()..end)
                .ok_or(Error::Incompatible)
        }
        if axes(&self.parent, &parent)? != axes(&self.children, &children)? {
            return Err(Error::Incompatible);
        }
        Ok(Arc::new(Self {
            parent,
            children,
            ..self.as_ref().clone()
        }))
    }

    fn membership(&self) -> Retention {
        Retention {
            parent: self.parent.retained(),
            children: self.children.retained(),
        }
    }

    pub(crate) fn attach_retention(&self, bytes: &mut Vec<u8>) {
        self.membership().attach(bytes);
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
            let filter = layout.key_filter(self.dialect, params, &mut keys);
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

    pub fn verify(
        &self,
        session: &mut dyn Session,
        writing: &Layout,
        required: &[u8],
    ) -> Result<Retention, Error> {
        let actual = contract::locked(session, self.dialect, &writing.name)?;
        self.retention(writing, required, &actual)
    }

    pub(crate) fn retention(
        &self,
        writing: &Layout,
        required: &[u8],
        actual: &[u8],
    ) -> Result<Retention, Error> {
        let retention = match actual.strip_prefix(required) {
            Some([]) => Retention::default(),
            Some([0xfa, parent @ 0..=1, children @ 0..=1]) if *parent + *children > 0 => {
                Retention {
                    parent: *parent == 1,
                    children: *children == 1,
                }
            }
            _ => return Err(Error::Incompatible),
        };
        let own = if writing.name == self.parent.name {
            retention.parent
        } else {
            retention.children
        };
        if own != writing.retained() {
            return Err(Error::Incompatible);
        }
        Ok(retention)
    }

    pub fn check(
        &self,
        session: &mut dyn Session,
        partition: &Partition,
        key: Value,
        retention: Retention,
    ) -> Result<(), Error> {
        self.audit(session, Some((partition, key, retention)))?
            .require()
    }

    pub(crate) fn audit(
        &self,
        session: &mut dyn Session,
        focus: Option<(&Partition, Value, Retention)>,
    ) -> Result<Audit, Error> {
        let owner = quote(&self.children.columns[self.owner].name);
        let mut params = self.values.clone();
        let mut group = String::new();
        let mut join = String::new();
        let mut filter = String::new();
        // Group and join on each coordinate even for a whole-store audit.
        // Only a focused check binds the coordinate to a particular value.
        let mut coordinate = |column: String, value: Option<Value>| {
            group.push_str(&format!(", {column}"));
            join.push_str(&format!(" AND p.{column} = g.{column}"));
            if let Some(value) = value {
                let binding = slot(self.dialect, params.len());
                params.push(value);
                filter.push_str(&format!(" AND {column} = {binding}"));
            }
        };
        if self.parent.has_tenant() {
            coordinate(
                quote(TENANT),
                focus
                    .as_ref()
                    .map(|(scope, _, _)| Value::I64(scope.tenant.unwrap_or_default().0)),
            );
        }
        let retention = if let Some((scope, key, retention)) = focus {
            for (name, value) in scope.keys.iter() {
                coordinate(
                    quote(&crate::mapping::scope_column(name)?),
                    Some(Value::Bytes(value.as_bytes().to_vec())),
                );
            }
            let ks = slot(self.dialect, params.len());
            params.push(key);
            filter.push_str(&format!(" AND {owner} = {ks}"));
            retention
        } else {
            // A full-store audit must group on every scope column, even
            // when no member has supplied a value for that scope.
            let id = self.parent.columns[self.key].primary;
            for column in &self.parent.columns {
                if (self.parent.offset()..id).contains(&column.primary) {
                    coordinate(quote(&column.name), None);
                }
            }
            self.membership()
        };
        let archived = quote(crate::mapping::ARCHIVED);
        if retention.children {
            filter.push_str(&format!(" AND NOT {archived}"));
        }
        if retention.parent {
            join.push_str(&format!(" AND NOT p.{archived}"));
        }
        let sql = format!(
            "SELECT COUNT(*) FILTER (WHERE p.{key} IS NULL),
            COUNT(*) FILTER (WHERE g.amount > p.{capacity})
            FROM (SELECT {owner} AS holder{group},
                    COUNT(*) FILTER (WHERE {predicate}) AS amount
                  FROM {children} WHERE {owner} IS NOT NULL{filter}
                  GROUP BY {owner}{group}) g
            LEFT JOIN {parent} p ON p.{key} = g.holder{join}",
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
