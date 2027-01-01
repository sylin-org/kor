#![forbid(unsafe_code)]
//! Scoped collection bindings for KoR Prelude.

mod shape;
use kor_data::{
    Entity,
    provider::{
        Intent, Observation, Partition, Proposal, Read, ReadScope, Selection, Write, managed,
        unique_fields,
    },
};
use linqr::{
    BoxFuture, Fetch, HasKey,
    ir::{ParamId, Scalar},
    policy::Policy,
};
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
    IncompleteCoverage,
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
            Self::IncompleteCoverage => {
                "The declared scope cannot identify every collection. Select a specific placement."
            }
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
            Error::IncompleteCoverage => Self::IncompleteCoverage,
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
    /// Check the native layout and, if supplied, the installed writer contract.
    /// Never create a collection, repair an index or install rules here.
    fn verify(&self, layout: &Layout, required: Option<&Requirement>) -> Result<(), Error>;
    fn ensure(&self, layout: &Layout, required: &Requirement) -> Result<SchemaChange, Error>;
    fn query(
        &self,
        layout: &Layout,
        query: &DocPipeline,
        params: &[Scalar],
    ) -> Result<Vec<Vec<Scalar>>, Error>;
    /// Stop iterating the native cursor when the consumer returns false.
    fn scan(
        &self,
        _layout: &Layout,
        _query: &DocPipeline,
        _params: &[Scalar],
        _emit: &mut dyn FnMut(Vec<Scalar>) -> bool,
    ) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
    /// The supplied coordinates follow `layout.scope` in order. Bind them on
    /// both the stored object and every conditional write.
    fn write(
        &self,
        layout: &Layout,
        required: &Requirement,
        coordinates: &[Scalar],
        intent: Intent,
        values: &[Scalar],
    ) -> Result<(), Error>;
}

pub struct Database<P> {
    provider: Arc<P>,
    legacy_tenants: bool,
}

impl<P: Provider> kor_data::provider::Database for Database<P> {
    type Binding<T: Entity> = Collection<T, P>;

    fn bind<T: Entity>(&self, partition: &Partition) -> Result<Self::Binding<T>, kor_data::Error> {
        let mut binding = self.collection::<T>()?;
        binding.layout = binding.resolve(partition)?;
        binding.bound = Some(Box::new(partition.clone()));
        Ok(binding)
    }

    fn identifier<T: Entity>(
        binding: &Self::Binding<T>,
        partition: &Partition,
    ) -> Result<Option<String>, kor_data::Error> {
        Ok(Some(binding.resolve(partition)?.name.clone()))
    }

    fn catalog<T: Entity>(
        binding: Arc<Self::Binding<T>>,
    ) -> Result<Arc<dyn kor_data::provider::Catalog<T>>, kor_data::Error> {
        Ok(binding)
    }

    async fn provision<T: Entity>(
        binding: &Self::Binding<T>,
        partition: &Partition,
    ) -> Result<(), kor_data::Error> {
        let policy = kor_data::rules::<T>().map_err(kor_data::Error::Access)?;
        binding
            .install(binding.admin_layout(partition)?, &policy)
            .await?;
        Ok(())
    }
}

impl<P: Provider> Database<P> {
    pub fn new(provider: P) -> Self {
        Self {
            provider: Arc::new(provider),
            legacy_tenants: false,
        }
    }

    /// Open the earlier Prelude layout that requires a numeric tenant on every document.
    pub fn with_legacy_tenants(mut self) -> Self {
        self.legacy_tenants = true;
        self
    }

    pub fn collection<T: Entity>(&self) -> Result<Collection<T, P>, Error> {
        let schema = T::schema();
        // LinqR also honors a relational table declaration as the collection fallback.
        let fixed = schema.note(linqr_store::doc::OWNER, "collection").is_some()
            || schema.note("relational", "table").is_some();
        let mut name = linqr_store::doc::collection_name(schema);
        if !fixed
            && let Some(logical) =
                kor_data::provider::resource_name::<T>().map_err(|_| Error::Schema)?
        {
            name = logical.to_owned();
        }
        self.map(name, fixed)
    }
    pub fn named_collection<T: Entity>(
        &self,
        name: impl Into<String>,
    ) -> Result<Collection<T, P>, Error> {
        self.map(name.into(), true)
    }

    fn map<T: Entity>(&self, name: String, fixed: bool) -> Result<Collection<T, P>, Error> {
        if name.to_ascii_lowercase().contains("__k_") {
            return Err(Error::Schema);
        }
        Ok(Collection {
            provider: self.provider.clone(),
            layout: Arc::new(Layout::new::<T>(name, self.legacy_tenants)?),
            bound: None,
            fixed,
            model: PhantomData,
        })
    }
}

pub struct Collection<T, P> {
    provider: Arc<P>,
    layout: Arc<Layout>,
    // A configured source receives the physical shape without row values.
    // Explicit collections still resolve against each operation's partition.
    bound: Option<Box<Partition>>,
    fixed: bool,
    model: PhantomData<fn() -> T>,
}

impl<T: Entity, P: Provider> kor_data::provider::Catalog<T> for Collection<T, P> {
    fn verify<'a>(
        &'a self,
        partition: &'a Partition,
        policy: &'a Policy<T>,
    ) -> BoxFuture<'a, Result<(), kor_data::Error>> {
        Box::pin(async move {
            let layout = self.admin_layout(partition)?;
            self.inspect(layout, Some(policy)).await?;
            Ok(())
        })
    }
}

impl<T: HasKey, P: Provider> Collection<T, P> {
    pub fn name(&self) -> &str {
        &self.layout.name
    }

    fn resolve(&self, partition: &Partition) -> Result<Arc<Layout>, kor_data::Error> {
        if let Some(shape) = &self.bound {
            if !shape.same_layout(partition) {
                return Err(kor_data::Error::Incompatible);
            }
            return Ok(self.layout.clone());
        }
        if partition.owner().is_some()
            || (partition.has_tenant() && !self.layout.legacy_tenants)
            || (self.fixed && !partition.keys.is_empty())
        {
            return Err(kor_data::Error::Incompatible);
        }
        for field in unique_fields::<T>() {
            let axis = field.note("kor.data", "unique").ok_or(Error::Schema)?;
            if partition.is_split(axis) {
                return Err(kor_data::Error::Incompatible);
            }
        }
        let name = partition.identifier(self.name(), self.fixed, '#')?;
        if name == self.name() && partition.keys.is_empty() {
            return Ok(self.layout.clone());
        }
        Ok(Arc::new(self.layout.scoped::<T>(name, &partition.keys)?))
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

    fn admin_layout(&self, partition: &Partition) -> Result<Arc<Layout>, kor_data::Error> {
        if kor_data::retains::<T>()? {
            return Err(kor_data::Error::Incompatible);
        }
        self.resolve(partition)
    }

    fn effective_layout(&self) -> Result<Arc<Layout>, Error> {
        match Partition::declared::<T>().and_then(|shape| match shape {
            Some(shape) => self.admin_layout(&shape),
            None => Ok(self.layout.clone()),
        }) {
            Ok(layout) => Ok(layout),
            Err(kor_data::Error::IncompleteCoverage) => Err(Error::IncompleteCoverage),
            Err(kor_data::Error::Provider(error)) => Err(error
                .downcast::<Error>()
                .map_or(Error::Incompatible, |e| *e)),
            Err(_) => Err(Error::Incompatible),
        }
    }

    /// Check the declared collection and indexes without creating them.
    pub async fn verify(&self) -> Result<(), Error> {
        self.inspect(self.effective_layout()?, None).await
    }

    /// Also compare the installed writer rules, including captured values.
    pub async fn verify_with(&self, policy: &Policy<T>) -> Result<(), Error> {
        self.inspect(self.effective_layout()?, Some(policy)).await
    }

    async fn inspect(&self, layout: Arc<Layout>, policy: Option<&Policy<T>>) -> Result<(), Error> {
        let required = policy.map(|p| self.requirement(p)).transpose()?;
        let backend = self.provider.clone();
        blocking::unblock(move || backend.verify(&layout, required.as_ref())).await
    }

    /// Use the host's assembled declarations, or the model alone outside a host.
    pub async fn ensure(&self) -> Result<SchemaChange, Error>
    where
        T: kor_data::Entity,
    {
        let policy =
            match kor_data::provider::installed_rules::<T>().map_err(|_| Error::Incompatible)? {
                Some(policy) => policy,
                None => Arc::new(T::model_policy()?),
            };
        self.ensure_with(&policy).await
    }

    pub async fn ensure_with(&self, policy: &Policy<T>) -> Result<SchemaChange, Error> {
        self.install(self.effective_layout()?, policy).await
    }

    async fn install(
        &self,
        layout: Arc<Layout>,
        policy: &Policy<T>,
    ) -> Result<SchemaChange, Error> {
        let required = self.requirement(policy)?;
        let backend = self.provider.clone();
        blocking::unblock(move || backend.ensure(&layout, &required)).await
    }
}

fn prepare<T: HasKey>(
    dialect: DocDialect,
    layout: &Layout,
    scope: &ReadScope<'_, T>,
    question: &dyn Selection<T>,
    fetch: Fetch,
    whole: bool,
) -> Result<(DocPipeline, Vec<Scalar>), Error> {
    let tenant = layout
        .legacy_tenants
        .then_some(scope.partition.tenant.unwrap_or_default().0);
    let (plan, mut params) = managed::lower(tenant, None, scope.visible, question, fetch, whole)
        .map_err(|_| Error::Unsupported)?;
    // A column-only permit can supply an empty rule. Managed lowering owns
    // the row predicates and rejects invalid rules even when they have no stages.
    if plan.is_multi_relation() {
        return Err(Error::Unsupported);
    }
    let mut compiled = DocumentCompiler::compile_with_dialect(&plan, dialect, false)
        .map_err(|_| Error::Unsupported)?;
    if compiled.relation_slots != 1
        || compiled.result != DocumentResult::Projected
        || (whole && compiled.outputs.len() != T::LEAVES)
    {
        return Err(Error::Unsupported);
    }
    // Contributed coordinates delimit the source, before permits, filters and windows.
    if !scope.partition.keys.is_empty() {
        let mut fields = Vec::new();
        let residual = &layout.scope[usize::from(tenant.is_some())..];
        for ((name, _), (_, value)) in residual.iter().zip(scope.partition.keys.iter()) {
            let id = ParamId(params.len().try_into().map_err(|_| Error::Unsupported)?);
            params.push(Scalar::Bytes(value.as_bytes().to_vec()));
            fields.push((format!("left.{name}").into(), DocVal::Param(id)));
        }
        compiled
            .stages
            .insert(0, DocVal::Doc(vec![("$match".into(), DocVal::Doc(fields))]));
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
    fn scan(
        &self,
        scope: &ReadScope<'_, T>,
        question: &dyn Selection<T>,
        whole: bool,
    ) -> Result<kor_data::provider::Cursor, kor_data::Error> {
        if scope.rows.is_some() || kor_data::provider::in_transaction() {
            return Err(kor_data::Error::Incompatible);
        }
        let layout = self.resolve(scope.partition)?;
        let (query, params) = prepare(P::DIALECT, &layout, scope, question, Fetch::All, whole)?;
        let backend = self.provider.clone();
        kor_data::provider::cursor(move |emit| {
            Ok(backend.scan(&layout, &query, &params, &mut |values| {
                emit(Observation { values })
            })?)
        })
    }

    fn read(
        &self,
        scope: &ReadScope<'_, T>,
        question: &dyn Selection<T>,
        fetch: Fetch,
        whole: bool,
    ) -> BoxFuture<'static, Result<Vec<Observation>, kor_data::Error>> {
        if scope.rows.is_some() {
            return Box::pin(async { Err(kor_data::Error::Incompatible) });
        }
        let prepared = self.resolve(scope.partition).and_then(|layout| {
            let (query, params) = prepare(P::DIALECT, &layout, scope, question, fetch, whole)?;
            Ok((layout, query, params))
        });
        let backend = self.provider.clone();
        Box::pin(async move {
            let (layout, query, params) = prepared?;
            let rows = blocking::unblock(move || backend.query(&layout, &query, &params)).await?;
            Ok(rows
                .into_iter()
                .map(|values| Observation { values })
                .collect())
        })
    }
}

impl<T: HasKey, P: Provider> Write<T> for Collection<T, P> {
    fn write(&self, proposal: Proposal<'_, T>) -> BoxFuture<'static, Result<(), kor_data::Error>> {
        if proposal.retained() {
            return Box::pin(async { Err(kor_data::Error::Incompatible) });
        }
        let (partition, values, intent, policy) = proposal.into_parts();
        if !matches!(intent, Intent::Create | Intent::Replace) {
            return Box::pin(async { Err(kor_data::Error::Incompatible) });
        }
        let layout = self.resolve(&partition);
        let required = self.requirement(policy);
        let backend = self.provider.clone();
        Box::pin(async move {
            let layout = layout?;
            let required = required?;
            let coordinates: Vec<_> = layout
                .legacy_tenants
                .then_some(Scalar::I64(partition.tenant.unwrap_or_default().0))
                .into_iter()
                .chain(
                    partition
                        .keys
                        .iter()
                        .map(|(_, value)| Scalar::Bytes(value.as_bytes().to_vec())),
                )
                .collect();
            layout.validate(&values)?;
            blocking::unblock(move || {
                backend.write(&layout, &required, &coordinates, intent, &values)
            })
            .await?;
            Ok(())
        })
    }
}
