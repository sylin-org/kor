//! Copy immutable versions outside the write lock. Switch their physical
//! locations only if the complete set of observations is still current.

use super::{
    Placement, key_filter,
    maintenance::{id, namespace},
    publish,
};
use crate::{
    Dialect, Error, Session, Table, Value, contract,
    mapping::{Layout, REVISION, quote, slot},
};
use kor_storage::{Library, Version};
use linqr::{HasKey, policy::Policy};
use std::sync::Arc;

struct Move {
    model: Arc<Layout>,
    content: Layout,
    work: Option<Layout>,
    dialect: Dialect,
    from: Placement,
    to: Placement,
    previous: Vec<u8>,
    required: Vec<u8>,
}

type Rows = Vec<Vec<Value>>;

struct Snapshot {
    namespace: u128,
    owners: Rows,
    versions: Rows,
    payloads: Vec<Value>,
}

impl<T: HasKey> Table<T> {
    /// Move one binary field to another placement in this database. Includes
    /// every tenant. A concurrent edit invalidates the copy. No domain write,
    /// revision or reaction is produced by a successful switch.
    pub async fn relocate_to(&self, next: &Self) -> Result<usize, Error>
    where
        T: kor_data::Entity,
    {
        self.relocate_with(next, &*self.effective_policy()?).await
    }

    /// Keep the installed write rules while moving one field.
    pub async fn relocate_with(&self, next: &Self, policy: &Policy<T>) -> Result<usize, Error> {
        if !Arc::ptr_eq(&self.db.open, &next.db.open)
            || self.db.owner != next.db.owner
            || self.layout.has_tenant() != next.layout.has_tenant()
            || self.name() != next.name()
            || self.limit.is_some()
            || next.limit.is_some()
        {
            return Err(Error::Incompatible);
        }
        if self
            .placements
            .iter()
            .chain(&next.placements)
            .any(|p| !p.named.is_empty())
        {
            return Err(Error::Unsupported);
        }
        let mut before = Vec::new();
        let mut after = Vec::new();
        self.describe_reactions(&mut before)?;
        next.describe_reactions(&mut after)?;
        if before != after {
            return Err(Error::Incompatible);
        }
        let mut changes = self
            .placements
            .iter()
            .zip(&next.placements)
            .filter(|(a, b)| a.library_id() != b.library_id());
        let (Some((from, to)), None) = (changes.next(), changes.next()) else {
            return Err(Error::Unsupported);
        };
        if [from, to]
            .iter()
            .any(|p| p.library.as_ref().is_some_and(|lib| !lib.partitioned()))
        {
            return Err(Error::Unsupported);
        }
        let plan = Arc::new(Move {
            model: self.effective_layout()?,
            work: self.work_layout()?,
            content: self.content_layout()?.ok_or(Error::Unsupported)?,
            dialect: self.db.dialect(),
            from: from.clone(),
            to: to.clone(),
            previous: self.requirements(policy)?,
            required: next.requirements(policy)?,
        });
        let source = from.access(&self.db, &plan.model.name).await?;
        let target = to.access(&self.db, &plan.model.name).await?;
        let read = plan.clone();
        let mut snapshot = self.db.snapshot(move |s| read.read(s)).await?;
        snapshot.copy(&source, &target).await?;
        // The CAS waits for writers that already hold a shared contract lock.
        // PostgreSQL must read a fresh snapshot *after* that wait. New writers
        // cannot pass the contract check until the switch has committed.
        let begin = super::maintenance::barrier(plan.dialect)?;
        let (count, _pins) = self
            .db
            .in_transaction(begin, crate::Access::ReadWrite, move |s| {
                let count = plan.switch(s, snapshot)?;
                Ok((count, (source, target)))
            })
            .await?;
        Ok(count)
    }
}

impl Move {
    fn owners(&self, s: &mut dyn Session) -> Result<Rows, Error> {
        let keys = self
            .model
            .keys()
            .iter()
            .map(|c| quote(&c.name))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT {keys}, {}, {} FROM {} ORDER BY {keys}",
            quote(REVISION),
            quote(&self.from.field),
            quote(&self.model.name)
        );
        s.query(&sql, &[])
    }

    fn versions(&self, s: &mut dyn Session, payload: bool) -> Result<Rows, Error> {
        let bytes = if payload { ", payload" } else { "" };
        let prefix = if self.model.has_tenant() {
            "tenant, "
        } else {
            ""
        };
        let sql = format!(
            "SELECT {prefix}version, size, library, checksum{bytes} FROM {} WHERE field={} AND size>=0 ORDER BY {prefix}version",
            quote(&self.content.name),
            slot(self.dialect, 0)
        );
        s.query(&sql, &[Value::Text(self.from.field.clone())])
    }

    // Owner rows begin with the business key on fresh tables. An integer
    // key there must never be interpreted as a legacy tenant identifier.
    fn split_tenant<'a>(&self, row: &'a [Value]) -> Result<(Option<i64>, &'a [Value]), Error> {
        if !self.model.has_tenant() {
            return Ok((None, row));
        }
        match row {
            [Value::I64(tenant), values @ ..] => Ok((Some(*tenant), values)),
            _ => Err(Error::InvalidValue),
        }
    }

    fn read(&self, s: &mut dyn Session) -> Result<Snapshot, Error> {
        self.verify_layout(s)?;
        if contract::inspect(s, self.dialect, &self.model.name)? != self.previous {
            return Err(Error::Incompatible);
        }
        let owners = self.owners(s)?;
        let mut versions = self.versions(s, true)?;
        let mut payloads = Vec::with_capacity(versions.len());
        let mut keys = std::collections::HashSet::new();
        let expected = self.from.library_id();
        for row in &mut versions {
            payloads.push(row.pop().ok_or(Error::InvalidValue)?);
            let (tenant, values) = self.split_tenant(row)?;
            let [
                version,
                Value::I64(_),
                Value::Bytes(location),
                Value::Bytes(_),
            ] = values
            else {
                return Err(Error::InvalidValue);
            };
            if *location != expected || !keys.insert((tenant, id(version)?)) {
                return Err(Error::Incompatible);
            }
        }
        for owner in &owners {
            let (tenant, values) = self.split_tenant(owner)?;
            let value = values.last().ok_or(Error::InvalidValue)?;
            if !keys.contains(&(tenant, id(value)?)) {
                return Err(Error::Incomplete);
            }
        }
        Ok(Snapshot {
            namespace: namespace(s, self.dialect, &self.model.name)?,
            owners,
            versions,
            payloads,
        })
    }

    fn verify_layout(&self, s: &mut dyn Session) -> Result<(), Error> {
        self.model.verify_all(s, self.work.as_slice())?;
        self.content.verify(s)
    }

    fn switch(&self, s: &mut dyn Session, snapshot: Snapshot) -> Result<usize, Error> {
        self.verify_layout(s)?;
        contract::change(
            s,
            self.dialect,
            &self.model.name,
            self.previous.clone(),
            self.required.clone(),
        )?;
        if namespace(s, self.dialect, &self.model.name)? != snapshot.namespace
            || self.owners(s)? != snapshot.owners
            || self.versions(s, false)? != snapshot.versions
        {
            return Err(Error::Conflict);
        }
        let [library, payload] = [0, 1].map(|n| slot(self.dialect, n));
        let key = key_filter(self.dialect, self.model.has_tenant(), 2);
        let sql = format!(
            "UPDATE {} SET library={library}, payload={payload} WHERE {key}",
            quote(&self.content.name)
        );
        for (row, payload) in snapshot.versions.iter().zip(snapshot.payloads) {
            let (tenant, values) = self.split_tenant(row)?;
            let mut params = vec![Value::Bytes(self.to.library_id()), payload];
            params.extend(tenant.map(Value::I64));
            params.extend([Value::Text(self.from.field.clone()), values[0].clone()]);
            if s.execute(&sql, &params)? != 1 {
                return Err(Error::Conflict);
            }
        }
        Ok(snapshot.versions.len())
    }
}

impl Snapshot {
    async fn copy(
        &mut self,
        source: &Option<Library>,
        target: &Option<Library>,
    ) -> Result<(), Error> {
        for (row, slot) in self.versions.iter().zip(&mut self.payloads) {
            let [.., version, Value::I64(size), _, Value::Bytes(checksum)] = row.as_slice() else {
                return Err(Error::InvalidValue);
            };
            let version = Version(id(version)?);
            let bytes = match (source, std::mem::replace(slot, Value::Null)) {
                (None, Value::Bytes(bytes)) => bytes,
                (Some(lib), Value::Null) => {
                    lib.read(version).await.map_err(|_| Error::Unavailable)?
                }
                _ => return Err(Error::InvalidValue),
            };
            let bytes = super::verify(bytes, *size, checksum.clone()).await?;
            if let Some(lib) = target {
                let bytes: Arc<[u8]> = bytes.into();
                publish(lib, version, bytes.clone())
                    .await
                    .map_err(|e| match e {
                        kor_data::Error::Conflict => Error::Mismatch,
                        _ => Error::Unavailable,
                    })?;
                if lib.read(version).await.map_err(|_| Error::Unavailable)? != bytes.as_ref() {
                    return Err(Error::Mismatch);
                }
            } else {
                *slot = Value::Bytes(bytes);
            }
        }
        Ok(())
    }
}
