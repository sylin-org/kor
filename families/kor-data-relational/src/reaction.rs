//! Compare one stored image on either side of a managed write.
//! All registered predicates share one scoped data read per image.

use crate::mapping::{Layout, REVISION, quote, slot};
use crate::{Dialect, Error, Session, Table, Value, contract, outbox};
use kor_data::provider::{Obligation, Requirements};
use kor_data::{Reaction, Transition, provider::Intent};
use linqr::HasKey;
use linqr_store::sql::{ChunkList, SqlChunk};

pub(crate) struct Compiled {
    pub(crate) reaction: Obligation,
    predicate: ChunkList,
    args: Vec<Value>,
}

impl<T: HasKey> Table<T> {
    /// Require durable work for a change in membership or a current match.
    /// A name identifies exactly one reaction within the table.
    pub fn with(self, reaction: Reaction<T>) -> Result<Self, Error> {
        self.attach(Obligation::new(&reaction))
    }
}
impl<T> Table<T> {
    pub(crate) fn attach(mut self, reaction: Obligation) -> Result<Self, Error> {
        if !Obligation::valid_name(&reaction.name) {
            return Err(Error::InvalidValue);
        }
        let at = self
            .reactions
            .binary_search_by(|c| c.reaction.name.cmp(&reaction.name))
            .err()
            .ok_or(Error::Incompatible)?;
        let (predicate, recipes, params) = reaction
            .when
            .relational(self.db.dialect)
            .map_err(|_| Error::Unsupported)?;
        let args = linqr_store::sql::bind_relational_params(&recipes, &params, self.db.dialect)
            .map_err(|_| Error::Unsupported)?;
        if self.reactions.is_empty() {
            if self.layout.retained()
                || self
                    .bound
                    .as_ref()
                    .is_some_and(|p| p.has_name() || !p.keys.is_empty())
            {
                return Err(Error::Unsupported);
            }
            let column = crate::Column {
                name: REVISION.into(),
                declared: crate::mapping::native(linqr::entity::ColType::I64, self.db.dialect)?,
                nullable: false,
                primary: 0,
            };
            std::sync::Arc::make_mut(&mut self.layout)
                .columns
                .push(column);
        }
        self.reactions.insert(
            at,
            Compiled {
                reaction,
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
        let mut next = if self.fixed {
            destination.named_table::<T>(self.name())?
        } else {
            destination.table::<T>()?
        };
        for r in &self.reactions {
            next = next.attach(r.reaction.clone())?;
        }
        Ok(next)
    }

    pub(crate) fn work_layout(&self) -> Result<Option<Layout>, Error> {
        (!self.reactions.is_empty())
            .then(|| outbox::layout(&self.layout, self.db.dialect))
            .transpose()
    }

    pub(crate) fn local_requirements(&self, policy: &dyn Requirements) -> Result<Vec<u8>, Error> {
        let dialect = self.db.dialect;
        let mut bytes = contract::describe(self.descriptor.schema, policy, dialect)?;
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
            // The original entry and exit tags are part of the durable writer contract.
            let mode = match r.reaction.transition {
                Transition::Exit => 0,
                Transition::Enter => 1,
                Transition::WhileMatching => 2,
            };
            bytes.extend([0xfd, 1, mode]);
            contract::segment(bytes, r.reaction.name.as_bytes());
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
            jobs.push((r.reaction.name.clone(), r.reaction.transition));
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
            dialect,
            select,
            args,
            jobs,
            insert,
            work,
        }))
    }
}

pub(crate) struct Changes {
    dialect: Dialect,
    select: String,
    args: Vec<Value>,
    jobs: Vec<(String, Transition)>,
    insert: String,
    work: Layout,
}

impl Changes {
    // Every work column is part of the key. Match the exact previous
    // revision so a missing or stale request cannot silently pass an edit.
    fn revise(&self, matching: bool) -> String {
        let table = quote(&self.work.name);
        let key = self
            .work
            .columns
            .iter()
            .enumerate()
            .map(|(i, col)| format!("{} = {}", quote(&col.name), slot(self.dialect, i)))
            .collect::<Vec<_>>()
            .join(" AND ");
        if matching {
            let revision = quote(REVISION);
            format!("UPDATE {table} SET {revision} = {revision} + 1 WHERE {key}")
        } else {
            format!("DELETE FROM {table} WHERE {key}")
        }
    }

    fn membership(&self, session: &mut dyn Session) -> Result<Option<Vec<bool>>, Error> {
        let rows = session.query(&self.select, &self.args)?;
        match rows.as_slice() {
            [] => Ok(None),
            [values] if values.len() == self.jobs.len() => values
                .iter()
                .map(|v| match v {
                    Value::I64(n @ (0 | 1)) => Ok(*n == 1),
                    _ => Err(Error::InvalidValue),
                })
                .collect::<Result<_, _>>()
                .map(Some),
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
        if intent == Intent::Delete {
            self.select.push_str(&layout.key_predicate(dialect, start));
            self.args.extend_from_slice(params);
        } else {
            self.select
                .push_str(&layout.key_filter(dialect, params, &mut self.args));
        }
        let was = match intent {
            Intent::Create => vec![false; self.jobs.len()],
            _ => match self.membership(session)? {
                Some(was) => was,
                None if intent == Intent::Replace => vec![false; self.jobs.len()],
                None => return Err(Error::Conflict),
            },
        };
        Ok(Before {
            changes: self,
            was,
            start,
            deleted: matches!(intent, Intent::Delete),
        })
    }
}

pub(crate) struct Before {
    changes: Changes,
    was: Vec<bool>,
    start: usize,
    deleted: bool,
}

impl Before {
    pub fn reconcile(self, session: &mut dyn Session, revision: i64) -> Result<(), Error> {
        let Self {
            changes,
            was,
            start,
            deleted,
        } = self;
        // A deleted record leaves every matching set. A missing row after
        // another kind of write is still a failure and rolls back the write.
        let now = match (changes.membership(session)?, deleted) {
            (Some(now), false) => now,
            (None, true) => vec![false; was.len()],
            _ => return Err(Error::InvalidValue),
        };
        let identity = &changes.args[start..];
        for ((name, transition), (prior, current)) in
            changes.jobs.iter().zip(was.into_iter().zip(now))
        {
            let revise;
            let (sql, stamp) = match (transition, prior, current) {
                (Transition::Enter | Transition::WhileMatching, false, true)
                | (Transition::Exit, true, false) => (&changes.insert, revision),
                (Transition::WhileMatching, true, _) => {
                    revise = changes.revise(current);
                    (&revise, revision - 1)
                }
                _ => continue,
            };
            let mut args = Vec::with_capacity(identity.len() + 2);
            args.extend([Value::Text(name.clone()), Value::I64(stamp)]);
            args.extend_from_slice(identity);
            if session.execute(sql, &args)? != 1 {
                return Err(Error::Incompatible);
            }
        }
        Ok(())
    }
}
