#![forbid(unsafe_code)]
//! Scoped collection bindings for KoR Prelude.

mod shape;
use kor_data::{
    Entity, Tenant,
    provider::{Intent, Observation, Proposal, Read, Selection, Write, managed},
};
use linqr::{BoxFuture, Fetch, HasKey, Rule, ir::Scalar, policy::Policy};
use linqr_store::doc::{DocDialect, DocPipeline, DocVal, DocumentCompiler, DocumentResult};
pub use shape::{Field, Layout, Shape};
use std::marker::PhantomData;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaChange {
    Created,
    Unchanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Rules(linqr::policy::RuleError),
    InvalidValue,
    Unsupported,
    Incomplete,
    Schema,
    Decode,
    Conflict,
    Incompatible,
    Unavailable,
    UnknownCommit,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Rules(error) => return error.fmt(f),
            Self::InvalidValue => "A value cannot be stored in this document.",
            Self::Unsupported => "The collection cannot execute this operation.",
            Self::Incomplete => "Check for skipped fields or nested structs without #[value].",
            Self::Schema => "Verify the collection shape and scoped indexes.",
            Self::Decode => "The document does not match the requested shape.",
            Self::Conflict => "The document changed or the key was taken. Read it again.",
            Self::Incompatible => "Check the installed document writer requirements.",
            Self::Unavailable => {
                "The collection is unavailable. Check the connection and replica set."
            }
            Self::UnknownCommit => "The commit result is unknown. Reconcile before retrying.",
        })
    }
}
impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Rules(error) => Some(error),
            _ => None,
        }
    }
}

impl From<linqr::policy::RuleError> for Error {
    fn from(error: linqr::policy::RuleError) -> Self {
        Self::Rules(error)
    }
}
impl From<Error> for kor_data::Error {
    fn from(error: Error) -> Self {
        match error {
            Error::Conflict => Self::Conflict,
            Error::InvalidValue => Self::InvalidValue,
            Error::Decode => Self::Decode,
            Error::Incompatible => Self::Incompatible,
            Error::UnknownCommit => Self::UnknownCommit,
            other => Self::Provider(Box::new(other)),
        }
    }
}

/// The compiled requirement retains literal values. Keep it out of diagnostics.
pub struct Requirement {
    pub stages: Vec<DocVal>,
    pub params: Vec<Scalar>,
}

/// Native collection operations. The family handles the mapping, declarations
/// and LinqR compilation. Each call runs on a blocking worker.
pub trait Provider: Send + Sync + 'static {
    const DIALECT: DocDialect;
    fn ensure(&self, layout: &Layout, required: &Requirement) -> Result<SchemaChange, Error>;
    fn query(
        &self,
        layout: &Layout,
        query: &DocPipeline,
        params: &[Scalar],
    ) -> Result<Vec<Vec<Scalar>>, Error>;
    fn write(
        &self,
        layout: &Layout,
        required: &Requirement,
        tenant: Tenant,
        intent: Intent,
        values: &[Scalar],
    ) -> Result<i64, Error>;
}

pub struct Database<P>(Arc<P>);

impl<P: Provider> kor_data::provider::Database for Database<P> {
    type Binding<T: Entity> = Collection<T, P>;

    fn bind<T: Entity>(&self) -> Result<Self::Binding<T>, kor_data::Error> {
        Ok(self.collection::<T>()?)
    }

    async fn provision<T: Entity>(binding: &Self::Binding<T>) -> Result<(), kor_data::Error> {
        let keys = kor_data::scope_keys::<T>().map_err(kor_data::Error::Scope)?;
        if keys.names().len() != 0 || kor_data::retains::<T>()? {
            return Err(kor_data::Error::Incompatible);
        }
        let policy = kor_data::rules::<T>().map_err(kor_data::Error::Access)?;
        binding.ensure_with(&policy).await?;
        Ok(())
    }
}

impl<P: Provider> Database<P> {
    pub fn new(provider: P) -> Self {
        Self(Arc::new(provider))
    }
    pub fn collection<T: Entity>(&self) -> Result<Collection<T, P>, Error> {
        self.named_collection(linqr_store::doc::collection_name(T::schema()))
    }
    pub fn named_collection<T: Entity>(
        &self,
        name: impl Into<String>,
    ) -> Result<Collection<T, P>, Error> {
        Ok(Collection {
            provider: self.0.clone(),
            layout: Arc::new(Layout::new::<T>(name.into())?),
            model: PhantomData,
        })
    }
}

pub struct Collection<T, P> {
    provider: Arc<P>,
    layout: Arc<Layout>,
    model: PhantomData<fn() -> T>,
}

impl<T: HasKey, P: Provider> Collection<T, P> {
    pub fn name(&self) -> &str {
        &self.layout.name
    }

    fn requirement(&self, policy: &Policy<T>) -> Result<Requirement, Error> {
        let (plan, params) = linqr_store::lower_to_physical(None, &policy.passing(), Fetch::All)
            .map_err(|_| Error::Unsupported)?;
        let pipeline = DocumentCompiler::compile_with_dialect(&plan, P::DIALECT, false)
            .map_err(|_| Error::Unsupported)?;
        Ok(Requirement {
            stages: pipeline.stages,
            params,
        })
    }

    pub async fn ensure(&self) -> Result<SchemaChange, Error>
    where
        T: kor_data::Entity,
    {
        self.ensure_with(&T::model_policy()?).await
    }

    pub async fn ensure_with(&self, policy: &Policy<T>) -> Result<SchemaChange, Error> {
        let required = self.requirement(policy)?;
        let layout = self.layout.clone();
        let backend = self.provider.clone();
        blocking::unblock(move || backend.ensure(&layout, &required)).await
    }
}

fn prepare<T: HasKey>(
    dialect: DocDialect,
    tenant: Tenant,
    visible: Option<&Rule<T>>,
    question: &dyn Selection<T>,
    fetch: Fetch,
    tracked: bool,
) -> Result<(DocPipeline, Vec<Scalar>), Error> {
    let (plan, params) = managed::lower(tenant.0, None, visible, question, fetch, tracked)
        .map_err(|_| Error::Unsupported)?;
    if plan.is_multi_relation() || plan.mandatory_scope.is_empty() {
        return Err(Error::Unsupported);
    }
    let compiled = DocumentCompiler::compile_with_dialect(&plan, dialect, false)
        .map_err(|_| Error::Unsupported)?;
    if compiled.relation_slots != 1
        || compiled.result != DocumentResult::Projected
        || (tracked && compiled.outputs.len() != T::LEAVES + 1)
    {
        return Err(Error::Unsupported);
    }
    for stage in &compiled.stages {
        let DocVal::Doc(entries) = stage else {
            return Err(Error::Unsupported);
        };
        if !matches!(entries.as_slice(),[(name,_)] if matches!(name.as_ref(),"$match"|"$sort"|"$addFields"|"$unset"|"$limit"|"$skip"|"$project"|"$group"|"$set"))
        {
            return Err(Error::Unsupported);
        }
    }
    Ok((compiled, params))
}

impl<T: HasKey, P: Provider> Read<T> for Collection<T, P> {
    fn read(
        &self,
        scope: &kor_data::provider::ReadScope<'_, T>,
        question: &dyn Selection<T>,
        fetch: Fetch,
        tracked: bool,
    ) -> BoxFuture<'static, Result<Vec<Observation>, kor_data::Error>> {
        if scope.rows.is_some() || !scope.partition.keys.is_empty() {
            return Box::pin(async { Err(kor_data::Error::Incompatible) });
        }
        let prepared = prepare(
            P::DIALECT,
            scope.partition.tenant,
            scope.visible,
            question,
            fetch,
            tracked,
        );
        let layout = self.layout.clone();
        let backend = self.provider.clone();
        Box::pin(async move {
            let (query, params) = prepared?;
            let rows = blocking::unblock(move || backend.query(&layout, &query, &params)).await?;
            rows.into_iter()
                .map(|mut values| {
                    let revision = if tracked {
                        match values.pop() {
                            Some(Scalar::I64(n)) if n > 0 && values.len() == T::LEAVES => Some(n),
                            _ => return Err(kor_data::Error::Decode),
                        }
                    } else {
                        None
                    };
                    Ok(Observation {
                        values,
                        revision,
                        archived: false,
                    })
                })
                .collect()
        })
    }
}

impl<T: HasKey, P: Provider> Write<T> for Collection<T, P> {
    fn write(&self, proposal: Proposal<'_, T>) -> BoxFuture<'static, Result<i64, kor_data::Error>> {
        if proposal.retained() {
            return Box::pin(async { Err(kor_data::Error::Incompatible) });
        }
        let (partition, values, intent, policy) = proposal.into_parts();
        if !partition.keys.is_empty() {
            return Box::pin(async { Err(kor_data::Error::Incompatible) });
        }
        let tenant = partition.tenant;
        let required = self.requirement(policy);
        let layout = self.layout.clone();
        let backend = self.provider.clone();
        Box::pin(async move {
            let required = required?;
            layout.validate(&values)?;
            if matches!(intent,Intent::Edit(n) if !(1..i64::MAX).contains(&n)) {
                return Err(kor_data::Error::InvalidValue);
            }
            let stamp = blocking::unblock(move || {
                backend.write(&layout, &required, tenant, intent, &values)
            })
            .await?;
            match intent {
                Intent::Edit(n) if stamp == n + 1 => Ok(stamp),
                Intent::Create if stamp == 1 => Ok(stamp),
                Intent::Replace if stamp > 0 => Ok(stamp),
                _ => Err(kor_data::Error::UnknownCommit),
            }
        })
    }
}
