#![forbid(unsafe_code)]
//! Scoped collection bindings for KoR Prelude.

mod shape;
use kor_data::{
    Entity,
    provider::{
        Descriptor, Intent, Observation, Partition, Proposal, Read, Requirements, Selection, Write,
        managed, unique_fields,
    },
};
use linqr::{
    BoxFuture, HasKey,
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
            Error::Unavailable => Self::Unavailable,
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
}

impl<P: Provider> kor_data::provider::Database for Database<P> {
    type Binding = Collection<(), P>;
    fn bind(
        &self,
        model: Descriptor,
        partition: &Partition,
    ) -> Result<Self::Binding, kor_data::Error> {
        let mut binding = self.conventional(model)?;
        binding.layout = binding.resolve(partition)?;
        binding.bound = Some(Box::new(partition.clone()));
        Ok(binding)
    }
    fn identifier(binding: &Self::Binding) -> Option<String> {
        Some(binding.name().to_owned())
    }
    fn catalog(
        binding: Arc<Self::Binding>,
    ) -> Result<Arc<dyn kor_data::provider::Catalog>, kor_data::Error> {
        Ok(binding)
    }
    async fn provision(
        binding: &Self::Binding,
        partition: &Partition,
        policy: &dyn Requirements,
    ) -> Result<(), kor_data::Error> {
        binding
            .install(binding.admin_layout(partition)?, policy)
            .await?;
        Ok(())
    }
}

impl<P: Provider> Database<P> {
    pub fn new(provider: P) -> Self {
        Self {
            provider: Arc::new(provider),
        }
    }

    pub fn collection<T: Entity>(&self) -> Result<Collection<T, P>, Error> {
        self.conventional(Descriptor::of::<T>().map_err(|_| Error::Schema)?)
    }
    fn conventional<T>(&self, descriptor: Descriptor) -> Result<Collection<T, P>, Error> {
        let schema = descriptor.schema;
        // LinqR also honors a relational table declaration as the collection fallback.
        let fixed = schema.note(linqr_store::doc::OWNER, "collection").is_some()
            || schema.note("relational", "table").is_some();
        let mut name = linqr_store::doc::collection_name(schema);
        if !fixed && let Some(logical) = descriptor.name {
            name = logical.to_owned();
        }
        self.map(descriptor, name, fixed)
    }
    pub fn named_collection<T: Entity>(
        &self,
        name: impl Into<String>,
    ) -> Result<Collection<T, P>, Error> {
        self.map(
            Descriptor::of::<T>().map_err(|_| Error::Schema)?,
            name.into(),
            true,
        )
    }

    fn map<T>(
        &self,
        descriptor: Descriptor,
        name: String,
        fixed: bool,
    ) -> Result<Collection<T, P>, Error> {
        if name.to_ascii_lowercase().contains("__k_") {
            return Err(Error::Schema);
        }
        Ok(Collection {
            provider: self.provider.clone(),
            layout: Arc::new(Layout::new(descriptor, name)?),
            retained: descriptor.retained,
            bound: None,
            fixed,
            model: PhantomData,
        })
    }
}

impl<T: HasKey, P> kor_data::provider::Mapped<T> for Collection<T, P> {}
pub struct Collection<T, P> {
    retained: fn() -> Result<bool, kor_data::Error>,
    provider: Arc<P>,
    layout: Arc<Layout>,
    // A configured source receives the physical shape without row values.
    // Explicit collections still resolve against each operation's partition.
    bound: Option<Box<Partition>>,
    fixed: bool,
    model: PhantomData<fn() -> T>,
}

impl<P: Provider> kor_data::provider::Catalog for Collection<(), P> {
    fn verify<'a>(
        &'a self,
        partition: &'a Partition,
        policy: &'a dyn Requirements,
    ) -> BoxFuture<'a, Result<(), kor_data::Error>> {
        Box::pin(async move {
            let layout = self.admin_layout(partition)?;
            self.inspect(layout, Some(policy)).await?;
            Ok(())
        })
    }
}

impl<T, P: Provider> Collection<T, P> {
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
        if self.fixed && !partition.keys.is_empty() {
            return Err(kor_data::Error::Incompatible);
        }
        for field in unique_fields(self.layout.schema) {
            let axis = field.note("kor.data", "unique").ok_or(Error::Schema)?;
            if partition.is_split(axis) {
                return Err(kor_data::Error::Incompatible);
            }
        }
        let name = partition.identifier(self.name(), self.fixed, '#')?;
        if name == self.name() && partition.keys.is_empty() {
            return Ok(self.layout.clone());
        }
        Ok(Arc::new(self.layout.scoped(name, &partition.keys)?))
    }

    fn requirement(&self, policy: &dyn Requirements) -> Result<Requirement, Error> {
        let (plan, params) = policy.lower().map_err(|_| Error::Unsupported)?;
        let pipeline = DocumentCompiler::compile_with_dialect(&plan, P::DIALECT, false)
            .map_err(|_| Error::Unsupported)?;
        Ok(Requirement {
            stages: pipeline.stages,
            params,
        })
    }

    fn admin_layout(&self, partition: &Partition) -> Result<Arc<Layout>, kor_data::Error> {
        if (self.retained)()? {
            return Err(kor_data::Error::Incompatible);
        }
        self.resolve(partition)
    }
}
impl<T: HasKey, P: Provider> Collection<T, P> {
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
}
impl<T, P: Provider> Collection<T, P> {
    async fn inspect(
        &self,
        layout: Arc<Layout>,
        policy: Option<&dyn Requirements>,
    ) -> Result<(), Error> {
        let required = policy.map(|p| self.requirement(p)).transpose()?;
        let backend = self.provider.clone();
        blocking::unblock(move || backend.verify(&layout, required.as_ref())).await
    }
}
impl<T: HasKey, P: Provider> Collection<T, P> {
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
}
impl<T, P: Provider> Collection<T, P> {
    async fn install(
        &self,
        layout: Arc<Layout>,
        policy: &dyn Requirements,
    ) -> Result<SchemaChange, Error> {
        let required = self.requirement(policy)?;
        let backend = self.provider.clone();
        blocking::unblock(move || backend.ensure(&layout, &required)).await
    }
}

fn prepare(
    dialect: DocDialect,
    layout: &Layout,
    selection: Selection<'_>,
) -> Result<(DocPipeline, Vec<Scalar>), Error> {
    let whole = selection.whole;
    let managed::Lowered {
        plan,
        mut params,
        input,
    } = selection.single().map_err(|_| Error::Unsupported)?;
    if input.rows.is_some() {
        return Err(Error::Incompatible);
    }
    let mut compiled = DocumentCompiler::compile_with_dialect(&plan, dialect, false)
        .map_err(|_| Error::Unsupported)?;
    if compiled.relation_slots != 1
        || !matches!(
            compiled.result,
            DocumentResult::Projected | DocumentResult::Count
        )
        || (whole && compiled.outputs.len() != layout.schema.columns.len())
    {
        return Err(Error::Unsupported);
    }
    // Contributed coordinates delimit the source, before permits, filters and windows.
    if layout.scope.len() != input.partition.keys.len() {
        return Err(Error::Schema);
    }
    if !input.partition.keys.is_empty() {
        let mut fields = Vec::new();
        for (name, (_, value)) in layout.scope.iter().zip(input.partition.keys.iter()) {
            let id = ParamId(params.len().try_into().map_err(|_| Error::Unsupported)?);
            params.push(Scalar::Bytes(value.as_bytes().to_vec()));
            fields.push((name.clone().into(), DocVal::Param(id)));
        }
        compiled
            .stages
            .insert(0, DocVal::Doc(vec![("$match".into(), DocVal::Doc(fields))]));
    }
    for stage in &compiled.stages {
        let DocVal::Doc(entries) = stage else {
            return Err(Error::Unsupported);
        };
        if !matches!(entries.as_slice(),[(name,_)] if matches!(name.as_ref(),"$match"|"$sort"|"$addFields"|"$unset"|"$limit"|"$skip"|"$project"|"$count"|"$group"|"$set"))
        {
            return Err(Error::Unsupported);
        }
    }
    Ok((compiled, params))
}

impl<T: 'static, P: Provider> Read for Collection<T, P> {
    fn scan(
        &self,
        selection: Selection<'_>,
    ) -> Result<kor_data::provider::Cursor, kor_data::Error> {
        if kor_data::provider::in_transaction() {
            return Err(kor_data::Error::Incompatible);
        }
        let layout = self.resolve(selection.scope.partition)?;
        let (query, params) = prepare(P::DIALECT, &layout, selection)?;
        let backend = self.provider.clone();
        kor_data::provider::cursor(move |emit| {
            Ok(backend.scan(&layout, &query, &params, &mut |values| {
                emit(Observation { values })
            })?)
        })
    }

    fn read(
        &self,
        selection: Selection<'_>,
    ) -> BoxFuture<'static, Result<Vec<Observation>, kor_data::Error>> {
        let prepared = self.resolve(selection.scope.partition).and_then(|layout| {
            let (query, params) = prepare(P::DIALECT, &layout, selection)?;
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

impl<T: 'static, P: Provider> Write for Collection<T, P> {
    fn write(&self, proposal: Proposal<'_>) -> BoxFuture<'static, Result<(), kor_data::Error>> {
        if proposal.retained() {
            return Box::pin(async { Err(kor_data::Error::Incompatible) });
        }
        let (partition, values, intent, policy) = proposal.into_parts();
        if !matches!(intent, Intent::Create | Intent::Replace | Intent::Delete) {
            return Box::pin(async { Err(kor_data::Error::Incompatible) });
        }
        let layout = self.resolve(&partition);
        let required = self.requirement(policy);
        let backend = self.provider.clone();
        Box::pin(async move {
            let layout = layout?;
            let required = required?;
            let coordinates: Vec<_> = partition
                .keys
                .iter()
                .map(|(_, value)| Scalar::Bytes(value.as_bytes().to_vec()))
                .collect();
            if intent == Intent::Delete {
                if values.len() != layout.keys.len() {
                    return Err(kor_data::Error::InvalidValue);
                }
            } else {
                layout.validate(&values)?;
            }
            blocking::unblock(move || {
                backend.write(&layout, &required, &coordinates, intent, &values)
            })
            .await?;
            Ok(())
        })
    }
}

/// This library supplies family contracts. Only adapters install a provider.
pub use kor_data::provider::family as module;
