//! Offline handoff of an entire managed catalog. The destination stays
//! inactive until its rows and outstanding work match the retired source.
mod copy;
mod fence;

use std::sync::Arc;

use crate::limit::Bound;
use crate::mapping::{ARCHIVED, Layout};
use crate::{Database, Error, Related, Table};
use copy::CopyTable;
use kor_data::{Entity, Record};
use linqr::ir::{ValueKind, ValueType};
use linqr::policy::Policy;

/// Describe the managed tables to carry to a fresh, isolated store.
/// Include each table inside its administration scope. The resulting
/// description owns the resolved names and layouts, never a user session.
/// Transfer checks that the source catalog contains exactly this set.
#[must_use]
pub struct Handoff {
    from: Database,
    to: Database,
    bindings: Vec<Binding>,
    copies: Vec<CopyTable>,
    checks: Vec<(Arc<Bound>, Arc<Bound>)>,
}

struct Binding {
    source: Arc<Layout>,
    target: Arc<Layout>,
    work: Option<Layout>,
    original: Vec<u8>,
    required: Vec<u8>,
}

impl Database {
    /// Select a destination. No connection opens until transfer.
    pub fn handoff_to(&self, destination: &Self) -> Handoff {
        Handoff {
            from: self.clone(),
            to: destination.clone(),
            bindings: vec![],
            copies: vec![],
            checks: vec![],
        }
    }
}

impl Handoff {
    /// Keep this table's physical name, keys and reactions.
    pub fn include<T: Entity>(self, table: Table<T>) -> Result<Self, Error> {
        let policy = table.effective_policy()?;
        self.include_with(table, &policy)
    }

    /// Recompile the local requirements against both dialects.
    pub fn include_with<T: Entity>(
        mut self,
        table: Table<T>,
        policy: &Policy<T>,
    ) -> Result<Self, Error> {
        if table.limit.is_some() {
            return Err(Error::Incompatible);
        }
        let next = table.retarget(&self.to)?;
        let binding = self.bind(table, next, policy)?;
        self.bindings.push(binding);
        Ok(self)
    }

    /// Move both writers and their shared requirement together.
    pub fn include_related<P: Entity + Record, C: Entity + Record>(
        self,
        pair: Related<P, C>,
    ) -> Result<Self, Error> {
        let parent = pair.parent.effective_policy()?;
        let children = pair.children.effective_policy()?;
        self.include_related_with(pair, &parent, &children)
    }

    /// Retain the individual requirements on both members of the pair.
    pub fn include_related_with<P: Entity + Record, C: Entity + Record>(
        mut self,
        pair: Related<P, C>,
        parent: &Policy<P>,
        children: &Policy<C>,
    ) -> Result<Self, Error> {
        let next = pair
            .parent
            .retarget(&self.to)?
            .related(pair.children.retarget(&self.to)?, pair.rule)?;
        let mut parent = self.bind(pair.parent, next.parent, parent)?;
        let mut children = self.bind(pair.children, next.children, children)?;
        let source = pair
            .bound
            .administer(parent.source.clone(), children.source.clone())?;
        let target = next
            .bound
            .administer(parent.target.clone(), children.target.clone())?;
        for binding in [&mut parent, &mut children] {
            source.attach_retention(&mut binding.original);
            target.attach_retention(&mut binding.required);
        }
        self.checks.push((source, target));
        self.bindings.extend([parent, children]);
        Ok(self)
    }

    fn bind<T: Entity>(
        &mut self,
        table: Table<T>,
        next: Table<T>,
        policy: &Policy<T>,
    ) -> Result<Binding, Error> {
        // A row copy alone cannot transfer owned content.
        if !kor_data::provider::content_fields::<T>().is_empty() {
            return Err(Error::Unsupported);
        }
        let source = table.effective_layout()?;
        let target = next.effective_layout()?;
        if !Arc::ptr_eq(&table.db.open, &self.from.open)
            || table.db.owner != self.from.owner
            || self.from.owner != self.to.owner
            || source.has_tenant() != self.from.legacy_tenants
            || source.has_tenant() != target.has_tenant()
            || source.name != target.name
            || self
                .bindings
                .iter()
                .any(|b| b.source.name.eq_ignore_ascii_case(&source.name))
        {
            return Err(Error::Incompatible);
        }
        let work = next.work_layout()?;
        let int = ValueType::of(ValueKind::I64, false);
        let mut types = vec![int; source.offset()];
        types.extend(T::schema().columns.iter().map(|c| c.value_type()));
        // Scope values are exact binary identities. Archive membership is
        // independent of the revision, even on SQLite where both are integers.
        for column in &source.columns[types.len()..] {
            let kind = if column.name == ARCHIVED {
                ValueKind::Bool
            } else {
                ValueKind::Bytes
            };
            types.push(ValueType::of(kind, false));
        }
        self.copies
            .push(CopyTable::new(source.clone(), target.clone(), types)?);
        if let Some(original) = table.work_layout()? {
            let mut types = vec![int; usize::from(original.has_tenant())];
            types.extend([ValueType::of(ValueKind::Str, false), int]);
            types.extend(
                T::KEY_FIELDS
                    .iter()
                    .map(|&id| T::schema().col(id).value_type()),
            );
            let target = work.clone().ok_or(Error::Incompatible)?;
            self.copies
                .push(CopyTable::new(Arc::new(original), Arc::new(target), types)?);
        }
        Ok(Binding {
            original: table.requirements(policy)?,
            required: next.requirements(policy)?,
            source,
            target,
            work,
        })
    }

    /// Stop managed writes at the source and transfer all committed rows.
    /// After an interrupted copy, run this again against the same two stores.
    /// The source remains readable. A successful move retires it permanently.
    pub async fn transfer(self) -> Result<(), Error> {
        if self.bindings.is_empty() || Arc::ptr_eq(&self.from.open, &self.to.open) {
            return Err(Error::Incompatible);
        }
        let from = self.from.dialect;
        let to = self.to.dialect;
        let plan = Arc::new(self);
        let id = fence::retire(&plan).await?;

        // Take a new snapshot only after earlier writers have committed or
        // rolled back. In particular, a PostgreSQL snapshot taken while
        // waiting on a previous writer could still predate its commit.
        let read = plan.clone();
        let (images, seeds) = plan
            .from
            .snapshot(move |session| {
                for (check, _) in &read.checks {
                    check.audit(session, None)?.require()?;
                }
                // A delete may have committed after the initial inventory.
                let seeds = fence::retired_seeds(session, &read.bindings, id)?;
                let images = read
                    .copies
                    .iter()
                    .map(|table| table.read(session, from))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok((images, seeds))
            })
            .await?;
        let write = plan.clone();
        plan.to
            .transaction(move |session| {
                // Changing admission is invisible to concurrent writers until
                // every import, comparison and audit commits with it.
                fence::accept(session, to, &write.bindings, id, &seeds)?;
                for (table, rows) in write.copies.iter().zip(&images) {
                    table.import(session, to, rows)?;
                }
                for (table, rows) in write.copies.iter().zip(&images) {
                    table.verify(session, to, rows)?;
                }
                for (_, check) in &write.checks {
                    check.audit(session, None)?.require()?;
                }
                fence::verify(session, &write.bindings, &seeds)
            })
            .await
    }
}
