//! Share one checked contract across ordinary inserts or replacements.

use super::{Group, Intent, Operation, Partition, Prepared, Proposal, statement};
use crate::{Dialect, Error, Session, Table, Value};
use linqr::HasKey;
use std::{num::NonZeroUsize, sync::Arc};

pub(super) fn plan<T: HasKey>(
    table: Arc<Table<T>>,
    partition: &Partition,
    intent: Intent,
    retained: bool,
) -> Option<Group<T>> {
    if !matches!(intent, Intent::Create | Intent::Replace)
        || retained
        || table.limit.is_some()
        || table.has_auxiliary()
    {
        return None;
    }
    let layout = table.partition_layout(partition, false).ok()?;
    let size = NonZeroUsize::new(32)?;
    match table.db.dialect() {
        Dialect::Postgres => return Some(Group::transactional(size)),
        Dialect::SqliteHeadless => {}
        _ => return None,
    }
    // Keep even a wide model within SQLite's default host parameter limit.
    let size = size.min(NonZeroUsize::new(32_766 / layout.columns.len())?);
    let partition = partition.clone();
    Some(Group::new(size, move |proposals| {
        let db = table.db.clone();
        let prepared = prepare(&table, &partition, intent, size, proposals);
        Box::pin(async move {
            let (mut first, rest) = prepared?;
            let dialect = db.dialect();
            db.managed(Operation::Write, move |session, parents| {
                first.verify(session, dialect, parents)?;
                if rest.is_empty() || ordered(session, &first.layout.name)? {
                    first.execute(session, dialect)?;
                    for params in rest {
                        first.params = params;
                        first.verify(session, dialect, parents)?;
                        first.execute(session, dialect)?;
                    }
                    return Ok(());
                }
                insert(session, first, rest, dialect)
            })
            .await
        })
    }))
}

fn prepare<T: HasKey>(
    table: &Table<T>,
    partition: &Partition,
    intent: Intent,
    size: NonZeroUsize,
    proposals: Vec<Proposal<'_, T>>,
) -> Result<(Prepared, Vec<Vec<Value>>), kor_data::Error> {
    if proposals.len() > size.get() {
        return Err(kor_data::Error::Incompatible);
    }
    let mut checked = proposals.into_iter().map(|proposal| {
        let retained = proposal.retained();
        let (target, values, action, policy) = proposal.into_parts();
        if retained || target != *partition || action != intent {
            return Err(kor_data::Error::Incompatible);
        }
        Ok((values, policy))
    });
    let (values, policy) = checked.next().ok_or(kor_data::Error::Incompatible)??;
    let first = table.prepare_write(partition.clone(), false, values, intent, policy)?;
    let mut rest = Vec::with_capacity(checked.len());
    for row in checked {
        let (values, other) = row?;
        if !std::ptr::eq(policy, other) {
            return Err(kor_data::Error::Incompatible);
        }
        rest.push(table.parameters(partition, values)?);
    }
    Ok((first, rest))
}

// Immediate foreign keys are checked at statement end. A later row must
// not supply a missing parent. Triggers can also change the writer contract.
fn ordered(session: &mut dyn Session, name: &str) -> Result<bool, Error> {
    let sql = "SELECT 1 FROM pragma_foreign_key_list(?1, 'main')
               UNION ALL SELECT 1 FROM main.sqlite_schema
                 WHERE type='trigger' AND tbl_name=?1 COLLATE NOCASE
               UNION ALL SELECT 1 FROM temp.sqlite_schema
                 WHERE type='trigger' AND tbl_name=?1 COLLATE NOCASE LIMIT 1";
    Ok(!session.query(sql, &[Value::Text(name.into())])?.is_empty())
}

fn insert(
    session: &mut dyn Session,
    mut first: Prepared,
    rest: Vec<Vec<Value>>,
    dialect: Dialect,
) -> Result<(), Error> {
    let count = rest.len() + 1;
    first.params.reserve(first.params.len() * rest.len());
    first.params.extend(rest.into_iter().flatten());
    let sql = statement(&first.layout, first.intent, dialect, count);
    if session.execute(&sql, &first.params)? != count as u64 {
        return Err(Error::InvalidValue);
    }
    Ok(())
}
