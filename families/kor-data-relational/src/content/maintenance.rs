//! The writer registry owns the private directory, even when several
//! tables or databases share a public library. The exclusive guard spans
//! the committed inventory and the sweep, never the other way around.

use super::{Placement, owner_match};
use crate::{
    Database, Dialect, Error, Session, Table, Value, contract,
    mapping::{Layout, quote, slot},
};
use kor_storage::{Library, Version};
use linqr::{HasKey, policy::Policy};
use std::collections::{HashMap, HashSet};

// The first statement must acquire an exclusive writer-contract lock.
// A subsequent statement must see any transaction we just waited for.
pub(super) fn barrier(dialect: Dialect) -> Result<&'static str, Error> {
    match dialect {
        Dialect::SqliteHeadless => Ok("BEGIN IMMEDIATE"),
        Dialect::Postgres => Ok("BEGIN ISOLATION LEVEL READ COMMITTED"),
        _ => Err(Error::Unsupported),
    }
}

fn storage_error(error: std::io::Error) -> Error {
    match error.kind() {
        std::io::ErrorKind::WouldBlock => Error::Busy,
        std::io::ErrorKind::Unsupported => Error::Unsupported,
        _ => Error::Unavailable,
    }
}

pub(super) fn id(value: &Value) -> Result<u128, Error> {
    match value {
        Value::Uuid(id) => Ok(*id),
        Value::Bytes(bytes) => Ok(u128::from_be_bytes(
            bytes
                .as_slice()
                .try_into()
                .map_err(|_| Error::InvalidValue)?,
        )),
        _ => Err(Error::InvalidValue),
    }
}

pub(super) fn namespace(s: &mut dyn Session, dialect: Dialect, model: &str) -> Result<u128, Error> {
    let sql = format!(
        "SELECT namespace FROM __kor_writers WHERE model={}",
        slot(dialect, 0)
    );
    let rows = s.query(&sql, &[Value::Text(model.to_owned())])?;
    if let [row] = rows.as_slice()
        && let [owner] = row.as_slice()
    {
        return id(owner);
    }
    Err(Error::Incompatible)
}

impl Placement {
    pub(super) async fn access(
        &self,
        db: &Database,
        model: &str,
    ) -> Result<Option<Library>, Error> {
        let Some(lib) = &self.library else {
            return Ok(None);
        };
        if !lib.partitioned() {
            return Ok(Some(lib.clone()));
        }
        let model = model.to_owned();
        let dialect = db.dialect();
        let owner = db
            .session(crate::Access::ReadOnly, move |s| {
                namespace(s, dialect, &model)
            })
            .await?;
        Ok(Some(lib.access(owner).await.map_err(storage_error)?))
    }
}

impl<T: HasKey> Table<T> {
    /// Reclaim unused objects in this table's private partitions. This
    /// administrative operation sees all tenants and leaves public files alone.
    pub async fn reclaim(&self) -> Result<usize, Error>
    where
        T: kor_data::Entity,
    {
        self.reclaim_with(&*self.effective_policy()?).await
    }

    /// Check the installed rules before retiring any references.
    pub async fn reclaim_with(&self, policy: &Policy<T>) -> Result<usize, Error> {
        self.collect(policy, None).await
    }

    /// Clean a library that is no longer selected, including unused copies
    /// left behind by a relocation that never committed.
    pub async fn reclaim_from(&self, library: &Library) -> Result<usize, Error>
    where
        T: kor_data::Entity,
    {
        self.reclaim_from_with(library, &*self.effective_policy()?)
            .await
    }

    /// Verify the active policy before collecting an earlier placement.
    pub async fn reclaim_from_with(
        &self,
        library: &Library,
        policy: &Policy<T>,
    ) -> Result<usize, Error> {
        self.collect(policy, Some(library)).await
    }

    async fn collect(
        &self,
        policy: &Policy<T>,
        previous: Option<&Library>,
    ) -> Result<usize, Error> {
        let required = self.requirements(policy)?;
        let model = self.effective_layout()?;
        let work = self.work_layout()?;
        let layout = self.content_layout()?.ok_or(Error::Unsupported)?;
        let dialect = self.db.dialect();
        let mut libraries = HashMap::new();
        let mut placements = Vec::new();
        for place in &self.placements {
            for lib in place
                .library
                .iter()
                .chain(place.named.iter().map(|(_, lib)| lib))
            {
                if !lib.partitioned() {
                    return Err(Error::Unsupported);
                }
                let bound = place.bound_to(lib);
                libraries.insert(bound.library_id(), lib);
                placements.push(bound);
            }
        }
        if let Some(lib) = previous {
            if !lib.partitioned()
                || libraries
                    .values()
                    .any(|bound| bound.identity() == lib.identity())
            {
                return Err(Error::Incompatible);
            }
            libraries.clear();
            libraries.insert(super::library_key(lib), lib);
        }
        if libraries.is_empty() {
            return Err(Error::Unsupported);
        }
        let name = model.name.clone();
        let owner = self
            .db
            .session(crate::Access::ReadOnly, move |s| {
                namespace(s, dialect, &name)
            })
            .await?;
        let mut guards = Vec::new();
        for (key, lib) in libraries {
            guards.push((
                key,
                lib.maintain(owner).await.map_err(storage_error)?,
                HashSet::new(),
            ));
        }
        let retired = previous.is_some();
        let guards = self
            .db
            .in_transaction(barrier(dialect)?, crate::Access::ReadWrite, move |s| {
                // A process may lose its file guard while PostgreSQL is still
                // completing its last COMMIT. Drain that session as well.
                contract::drain(s, dialect, &model.name, &required)?;
                if namespace(s, dialect, &model.name)? != owner {
                    return Err(Error::Incompatible);
                }
                model.verify_all(s, work.as_slice())?;
                layout.verify(s)?;
                if !retired {
                    for place in &placements {
                        retire(s, dialect, &model, &layout.name, place)?;
                    }
                }
                let sql = format!(
                    "SELECT library, version FROM {} WHERE size >= 0 AND payload IS NULL",
                    quote(&layout.name)
                );
                for row in s.query(&sql, &[])? {
                    let [Value::Bytes(key), version] = row.as_slice() else {
                        return Err(Error::InvalidValue);
                    };
                    if let Some((_, _, live)) = guards.iter_mut().find(|(k, _, _)| k == key) {
                        if retired {
                            return Err(Error::Incompatible);
                        }
                        live.insert(Version(id(version)?));
                    } else if !retired {
                        return Err(Error::Incompatible);
                    }
                }
                Ok(guards)
            })
            .await?;
        // If commit is unknown, the guard drops without removing anything.
        // A new caller must acquire it again and take a fresh inventory.
        blocking::unblock(move || {
            let mut removed = 0;
            for (_, mut guard, live) in guards {
                removed += guard.retain(&live).map_err(storage_error)?;
            }
            Ok(removed)
        })
        .await
    }
}

// A retired key can never point at a replay with different bytes. Keeping
// just the key and a negative size also prevents revival through stale handles.
fn retire(
    s: &mut dyn Session,
    dialect: Dialect,
    model: &Layout,
    content: &str,
    place: &Placement,
) -> Result<(), Error> {
    let sql = format!(
        "UPDATE {} AS c SET size=-1 WHERE c.field={} AND c.library={} \
         AND c.size>=0 AND c.payload IS NULL AND NOT EXISTS \
         (SELECT 1 FROM {} AS m WHERE {})",
        quote(content),
        slot(dialect, 0),
        slot(dialect, 1),
        quote(&model.name),
        owner_match(model, &place.field)
    );
    s.execute(
        &sql,
        &[
            Value::Text(place.field.clone()),
            Value::Bytes(place.library_id()),
        ],
    )?;
    Ok(())
}
