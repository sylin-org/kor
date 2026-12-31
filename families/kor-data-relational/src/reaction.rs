//! Compare one stored image on either side of a managed write.
//! All registered predicates share one scoped data read per image.

use crate::mapping::{Layout, quote, slot};
use crate::{Dialect, Error, Session, Table, Value, contract, outbox};
use kor_data::{Reaction, Transition, provider::Intent};
use linqr::{HasKey, policy::Policy};
use linqr_store::sql::{ChunkList, SqlChunk};

pub(crate) struct Compiled<T: HasKey> {
    when: linqr::Rule<T>,
    name: String,
    transition: Transition,
    predicate: ChunkList,
    args: Vec<Value>,
}

impl<T: HasKey> Table<T> {
    /// Require a durable request when a record crosses this condition.
    /// A name identifies exactly one reaction within the table.
    pub fn with(mut self, reaction: Reaction<T>) -> Result<Self, Error> {
        if reaction.name.trim().is_empty() || reaction.name.contains('\0') {
            return Err(Error::InvalidValue);
        }
        let at = self
            .reactions
            .binary_search_by(|c| c.name.cmp(&reaction.name))
            .err()
            .ok_or(Error::Incompatible)?;
        let (predicate, args) = contract::predicate(&reaction.when, self.db.dialect)?;
        self.reactions.insert(
            at,
            Compiled {
                when: reaction.when,
                name: reaction.name,
                transition: reaction.transition,
                predicate,
                args,
            },
        );
        self.work_layout()?;
        Ok(self)
    }

    /// Compile the same declarations for the destination dialect.
    pub(crate) fn retarget(&self, destination: &crate::Database) -> Result<Self, Error>
    where
        T: kor_data::Entity,
    {
        let mut next = destination.named_table::<T>(self.name())?;
        for r in &self.reactions {
            next = next.with(Reaction {
                name: r.name.clone(),
                when: r.when.clone(),
                transition: r.transition,
            })?;
        }
        Ok(next)
    }

    pub(crate) fn work_layout(&self) -> Result<Option<Layout>, Error> {
        (!self.reactions.is_empty())
            .then(|| outbox::layout(&self.layout, self.db.dialect))
            .transpose()
    }

    pub(crate) fn local_requirements(&self, policy: &Policy<T>) -> Result<Vec<u8>, Error> {
        let dialect = self.db.dialect;
        let mut bytes = contract::describe(policy, dialect)?;
        #[cfg(feature = "blob")]
        for placement in &self.placements {
            placement.describe(&mut bytes);
        }
        self.describe_reactions(&mut bytes)?;
        Ok(bytes)
    }

    pub(crate) fn describe_reactions(&self, bytes: &mut Vec<u8>) -> Result<(), Error> {
        let dialect = self.db.dialect;
        for r in &self.reactions {
            bytes.extend([0xfd, 1, u8::from(r.transition == Transition::Enter)]);
            contract::segment(bytes, r.name.as_bytes());
            let sql = r.predicate.render(dialect.capabilities().placeholder_style);
            contract::segment(bytes, sql.as_bytes());
            contract::encode(bytes, r.args.clone())?;
        }
        Ok(())
    }

    pub(crate) fn changes(&self) -> Result<Option<Changes>, Error> {
        let Some(work) = self.work_layout()? else {
            return Ok(None);
        };
        let dialect = self.db.dialect;
        let mut tests = Vec::new();
        let mut args = Vec::new();
        let mut jobs = Vec::new();
        for r in &self.reactions {
            let mut filter = ChunkList::new();
            for part in r.predicate.as_slice() {
                match part {
                    SqlChunk::Raw(text) => filter.push_raw(text),
                    SqlChunk::Bind(index) => filter.push_bind(args.len() + index),
                    SqlChunk::Table { .. } => return Err(Error::Unsupported),
                }
            }
            args.extend_from_slice(&r.args);
            let condition = filter.render(dialect.capabilities().placeholder_style);
            tests.push(format!(
                "CAST(CASE WHEN {condition} THEN 1 ELSE 0 END AS BIGINT)"
            ));
            jobs.push((r.name.clone(), r.transition));
        }
        let select = format!(
            "SELECT {} FROM {} WHERE ",
            tests.join(", "),
            quote(self.name())
        );
        let fields = work
            .columns
            .iter()
            .map(|col| quote(&col.name))
            .collect::<Vec<_>>()
            .join(", ");
        let slots = (0..work.columns.len())
            .map(|i| slot(dialect, i))
            .collect::<Vec<_>>()
            .join(", ");
        let insert = format!(
            "INSERT INTO {} ({fields}) VALUES ({slots})",
            quote(&work.name)
        );
        Ok(Some(Changes {
            select,
            args,
            jobs,
            insert,
            work,
        }))
    }
}

pub(crate) struct Changes {
    select: String,
    args: Vec<Value>,
    jobs: Vec<(String, Transition)>,
    insert: String,
    work: Layout,
}

impl Changes {
    fn membership(
        &self,
        session: &mut dyn Session,
        allow_missing: bool,
    ) -> Result<Vec<bool>, Error> {
        let rows = session.query(&self.select, &self.args)?;
        match rows.as_slice() {
            [] if allow_missing => Ok(vec![false; self.jobs.len()]),
            [values] if values.len() == self.jobs.len() => values
                .iter()
                .map(|v| match v {
                    Value::I64(n @ (0 | 1)) => Ok(*n == 1),
                    _ => Err(Error::InvalidValue),
                })
                .collect(),
            _ => Err(Error::InvalidValue),
        }
    }

    pub fn before(
        mut self,
        session: &mut dyn Session,
        layout: &Layout,
        dialect: Dialect,
        params: &[Value],
        intent: Intent,
    ) -> Result<Before, Error> {
        self.work.verify(session)?;
        let start = self.args.len();
        self.select
            .push_str(&layout.key_filter(dialect, params, &mut self.args));
        let was = if intent == Intent::Create {
            vec![false; self.jobs.len()]
        } else {
            self.membership(session, intent == Intent::Replace)?
        };
        Ok(Before {
            changes: self,
            was,
            start,
        })
    }
}

pub(crate) struct Before {
    changes: Changes,
    was: Vec<bool>,
    start: usize,
}

impl Before {
    pub fn reconcile(self, session: &mut dyn Session, revision: i64) -> Result<(), Error> {
        let Self {
            changes,
            was,
            start,
        } = self;
        let now = changes.membership(session, false)?;
        let identity = &changes.args[start..];
        for ((name, transition), (prior, current)) in
            changes.jobs.into_iter().zip(was.into_iter().zip(now))
        {
            if prior == current || current != (transition == Transition::Enter) {
                continue;
            }
            let mut args = vec![identity[0].clone(), Value::Text(name), Value::I64(revision)];
            args.extend_from_slice(&identity[1..]);
            if session.execute(&changes.insert, &args)? != 1 {
                return Err(Error::Incompatible);
            }
        }
        Ok(())
    }
}
