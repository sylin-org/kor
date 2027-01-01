//! A fresh destination issues one transfer identity. A retry must find that
//! same identity stored on both sides. Neither side accepts ordinary writes
//! while the transfer is outstanding.

use super::{Binding, Handoff};
use crate::{Dialect, Error, SchemaChange, Session, Value, contract};
use std::collections::BTreeMap;
use std::sync::Arc;

type Id = [u8; 16];
const OUT: u8 = 1;
const IN: u8 = 2;

fn reserve_id(session: &mut dyn Session, dialect: Dialect) -> Result<Id, Error> {
    let sql = match dialect {
        Dialect::SqliteHeadless => "SELECT randomblob(16)",
        Dialect::Postgres => "SELECT gen_random_uuid()",
        _ => return Err(Error::Unsupported),
    };
    let rows = session.query(sql, &[])?;
    if let [row] = rows.as_slice() {
        match row.as_slice() {
            [Value::Bytes(b)] => return b.as_slice().try_into().map_err(|_| Error::InvalidValue),
            [Value::Uuid(id)] => return Ok(id.to_be_bytes()),
            _ => {}
        }
    }
    Err(Error::InvalidValue)
}

fn inactive(direction: u8, id: Id, contract: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0xff, direction];
    bytes.extend(id);
    bytes.extend_from_slice(contract);
    bytes
}

fn mark(session: &mut dyn Session, dialect: Dialect, direction: u8, id: Id) -> Result<(), Error> {
    let sql = match dialect {
        Dialect::SqliteHeadless => "INSERT INTO __kor_writers (model, required) VALUES ('',?1)",
        Dialect::Postgres => "INSERT INTO __kor_writers (model, required) VALUES ('',$1)",
        _ => return Err(Error::Unsupported),
    };
    if session.execute(sql, &[Value::Bytes(inactive(direction, id, &[]))])? != 1 {
        return Err(Error::Incompatible);
    }
    Ok(())
}

fn inventory(
    session: &mut dyn Session,
    bindings: &[Binding],
    direction: u8,
) -> Result<(Option<Id>, Vec<i64>), Error> {
    let mut entries = BTreeMap::new();
    for mut row in session.query("SELECT model, required FROM __kor_writers", &[])? {
        let (Some(Value::Bytes(bytes)), Some(Value::Text(model))) = (row.pop(), row.pop()) else {
            return Err(Error::Incompatible);
        };
        if entries.insert(model, bytes).is_some() {
            return Err(Error::Incompatible);
        }
    }
    let blocked = match entries.remove("") {
        None => None,
        Some(mark) if mark.starts_with(&[0xff, direction]) => {
            Some(mark[2..].try_into().map_err(|_| Error::Incompatible)?)
        }
        _ => return Err(Error::Incompatible),
    };
    if entries.len() != bindings.len() {
        return Err(Error::IncompleteCoverage);
    }
    // A seed belongs to the physical binding even when it has no rows.
    // Keep binding order independent of the provider's catalog scan order.
    let mut seeds = Vec::with_capacity(bindings.len());
    for b in bindings {
        let (layout, expected) = if direction == OUT {
            (&b.source, &b.original)
        } else {
            (&b.target, &b.required)
        };
        let Some(actual) = entries.remove(&layout.name) else {
            return Err(Error::IncompleteCoverage);
        };
        let (seed, actual) = contract::unpack(actual)?;
        if direction == IN && blocked.is_some() && seed != 1 {
            return Err(Error::Incompatible);
        }
        seeds.push(seed);
        layout.verify(session)?;
        if !match blocked {
            Some(id) => actual == inactive(direction, id, expected),
            None => actual == *expected,
        } {
            return Err(Error::Incompatible);
        }
    }
    Ok((blocked, seeds))
}

pub(super) async fn retire(plan: &Arc<Handoff>) -> Result<Id, Error> {
    let from = plan.from.dialect;
    let to = plan.to.dialect;
    // Fail while the original can still accept repairs. The copy takes a
    // fresh snapshot after retirement, including any last committed edits.
    let check = plan.clone();
    let prior = plan
        .from
        .snapshot(move |s| {
            let (prior, _) = inventory(s, &check.bindings, OUT)?;
            if prior.is_none() {
                for table in &check.copies {
                    table.read(s, from)?;
                }
                for (audit, _) in &check.checks {
                    audit.audit(s, None)?.require()?;
                }
            }
            Ok(prior)
        })
        .await?;
    let tables = plan.clone();
    if let Some(id) = prior {
        // A retry must find the reservation. It cannot create a new target.
        return plan
            .to
            .snapshot(move |s| {
                if inventory(s, &tables.bindings, IN)?.0 != Some(id) {
                    return Err(Error::Incompatible);
                }
                Ok(id)
            })
            .await;
    }
    let id = plan
        .to
        .provision(move |s| {
            // An active source always needs a fresh target. It must never be
            // able to claim another transfer's reserved destination.
            if !s.columns("__kor_writers")?.is_empty() {
                return Err(Error::Incompatible);
            }
            let id = reserve_id(s, to)?;
            for b in &tables.bindings {
                let created = b.target.ensure(
                    s,
                    to,
                    inactive(IN, id, &b.required),
                    b.work.clone().into_iter().collect(),
                )?;
                if created != SchemaChange::Created {
                    return Err(Error::Incompatible);
                }
            }
            mark(s, to, IN, id)?;
            Ok(id)
        })
        .await?;
    let tables = plan.clone();
    plan.from
        .transaction(move |s| {
            if inventory(s, &tables.bindings, OUT)?.0.is_some() {
                return Err(Error::Incompatible);
            }
            // Existing writes hold a shared lock on their requirement.
            // Replacing every requirement waits for these writers to finish.
            for b in &tables.bindings {
                contract::change(
                    s,
                    from,
                    &b.source.name,
                    b.original.clone(),
                    inactive(OUT, id, &b.original),
                )?;
            }
            mark(s, from, OUT, id)
        })
        .await?;
    Ok(id)
}

pub(super) fn retired_seeds(
    session: &mut dyn Session,
    bindings: &[Binding],
    id: Id,
) -> Result<Vec<i64>, Error> {
    let (retired, seeds) = inventory(session, bindings, OUT)?;
    if retired != Some(id) {
        return Err(Error::Incompatible);
    }
    Ok(seeds)
}

pub(super) fn accept(
    session: &mut dyn Session,
    dialect: Dialect,
    bindings: &[Binding],
    id: Id,
    seeds: &[i64],
) -> Result<(), Error> {
    if seeds.len() != bindings.len() || inventory(session, bindings, IN)?.0 != Some(id) {
        return Err(Error::Incompatible);
    }
    for (b, &seed) in bindings.iter().zip(seeds) {
        contract::change_with_seed(
            session,
            dialect,
            &b.target.name,
            inactive(IN, id, &b.required),
            b.required.clone(),
            seed,
        )?;
    }
    if session.execute("DELETE FROM __kor_writers WHERE model = ''", &[])? != 1 {
        return Err(Error::Incompatible);
    }
    Ok(())
}

pub(super) fn verify(
    session: &mut dyn Session,
    bindings: &[Binding],
    seeds: &[i64],
) -> Result<(), Error> {
    let (reservation, actual) = inventory(session, bindings, IN)?;
    if reservation.is_some() || actual != seeds {
        return Err(Error::Mismatch);
    }
    Ok(())
}
