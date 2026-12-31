//! Transfer stored values directly. A copy must preserve revisions and work
//! identities without running a second round of managed writes.

use crate::execute::scalar;
use crate::mapping::{Layout, REVISION, TENANT, quote, slot};
use crate::{Dialect, Error, Session};
use linqr::ir::{Scalar, ValueType};
use linqr_store::sql::{check_relational_scalar, scalar_to_relational};
use std::sync::Arc;

pub(super) struct CopyTable {
    from: Arc<Layout>,
    to: Arc<Layout>,
    types: Vec<ValueType>,
}

impl CopyTable {
    pub(super) fn new(
        from: Arc<Layout>,
        to: Arc<Layout>,
        types: Vec<ValueType>,
    ) -> Result<Self, Error> {
        // Native declarations can differ between engines.
        if from.columns.len() != types.len()
            || to.columns.len() != types.len()
            || from.unique != to.unique
            || from
                .columns
                .iter()
                .zip(&to.columns)
                .zip(&types)
                .any(|((a, b), ty)| {
                    a.name != b.name
                        || a.primary != b.primary
                        || a.nullable != b.nullable
                        || a.nullable != ty.nullable
                })
        {
            return Err(Error::Schema);
        }
        Ok(Self { from, to, types })
    }

    pub(super) fn read(
        &self,
        session: &mut dyn Session,
        dialect: Dialect,
    ) -> Result<Vec<Vec<Scalar>>, Error> {
        self.snapshot(&self.from, session, dialect)
    }

    fn snapshot(
        &self,
        layout: &Layout,
        session: &mut dyn Session,
        dialect: Dialect,
    ) -> Result<Vec<Vec<Scalar>>, Error> {
        layout.verify(session)?;
        let order = layout
            .keys()
            .iter()
            .map(|c| quote(&c.name))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT {} FROM {} ORDER BY {order}",
            fields(layout),
            quote(&layout.name)
        );
        let revision = layout
            .columns
            .iter()
            .position(|c| c.name == REVISION)
            .ok_or(Error::Schema)?;
        let mut rows = Vec::new();
        for row in session.query(&sql, &[])? {
            if row.len() != self.types.len() {
                return Err(Error::InvalidValue);
            }
            let values = row
                .into_iter()
                .zip(&self.types)
                .map(|(v, ty)| scalar(v, *ty, dialect).map_err(|_| Error::InvalidValue))
                .collect::<Result<Vec<_>, _>>()?;
            if !matches!(values[revision], Scalar::I64(n) if n > 0) {
                return Err(Error::InvalidValue);
            }
            rows.push(values);
        }
        Ok(rows)
    }

    pub(super) fn import(
        &self,
        session: &mut dyn Session,
        dialect: Dialect,
        rows: &[Vec<Scalar>],
    ) -> Result<(), Error> {
        self.to.verify(session)?;
        let table = quote(&self.to.name);
        let probe = format!("SELECT {} FROM {table} LIMIT 1", quote(TENANT));
        if !session.query(&probe, &[])?.is_empty() {
            return Err(Error::Mismatch);
        }
        let slots = (0..self.types.len())
            .map(|i| slot(dialect, i))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "INSERT INTO {table} ({}) VALUES ({slots})",
            fields(&self.to)
        );
        for row in rows {
            if row.len() != self.types.len() {
                return Err(Error::InvalidValue);
            }
            let mut params = Vec::with_capacity(row.len());
            for (i, value) in row.iter().enumerate() {
                check_relational_scalar(value, i).map_err(|_| Error::InvalidValue)?;
                params.push(
                    scalar_to_relational(value, dialect.capabilities())
                        .map_err(|_| Error::InvalidValue)?,
                );
            }
            if session.execute(&sql, &params)? != 1 {
                return Err(Error::Mismatch);
            }
        }
        Ok(())
    }

    pub(super) fn verify(
        &self,
        session: &mut dyn Session,
        dialect: Dialect,
        expected: &[Vec<Scalar>],
    ) -> Result<(), Error> {
        if self.snapshot(&self.to, session, dialect)? != expected {
            return Err(Error::Mismatch);
        }
        Ok(())
    }
}

fn fields(layout: &Layout) -> String {
    layout
        .columns
        .iter()
        .map(|c| quote(&c.name))
        .collect::<Vec<_>>()
        .join(", ")
}
