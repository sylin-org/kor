#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use linqr::{ColumnType, HasKey, entity::ColType, ir::Scalar};
pub use linqr::{Uuid, Vector};
use std::{collections::BTreeSet, fmt, marker::PhantomData};

/// Turn the resolved resource name into the vector family's physical index name.
pub fn index_name(resource: &str) -> String {
    format!("__kor_vector_{resource}")
}

/// The provider owns its native format and operations. Rank the entire
/// eligible set by ascending Euclidean distance, then UUID, before limiting.
pub trait Index<const N: usize>: Send + Sync {
    fn ensure(&self, space: &str) -> impl Future<Output = Result<(), Error>> + Send;
    fn put(
        &self,
        space: &str,
        key: Uuid,
        point: Vector<N>,
    ) -> impl Future<Output = Result<(), Error>> + Send;
    fn nearest(
        &self,
        space: &str,
        point: Vector<N>,
        allowed: &[Uuid],
        take: usize,
    ) -> impl Future<Output = Result<Vec<(Uuid, f64)>, Error>> + Send;
}

/// One independently maintained comparison for a model with UUID keys.
/// Schema setup runs outside the app. A fixed space can serve only an unpartitioned source.
pub struct Space<T, const N: usize, I> {
    name: String,
    index: I,
    record: PhantomData<fn() -> T>,
}

impl<T: HasKey, const N: usize, I: Index<N>> Space<T, N, I>
where
    T::Key: ColumnType,
{
    pub fn new(name: impl Into<String>, index: I) -> Result<Self, Error> {
        let name = name.into();
        if name.trim().is_empty() || name.contains('\0') {
            return Err(Error::InvalidValue);
        }
        if T::Key::COL != ColType::Uuid || T::Key::NULLABLE {
            return Err(Error::Unsupported);
        }
        Ok(Self {
            name: index_name(&name),
            index,
            record: PhantomData,
        })
    }

    /// Create the space if absent and check the native shape.
    pub async fn ensure(&self) -> Result<(), Error> {
        self.index.ensure(&self.name).await
    }

    /// Publish or replace an independent point for this record.
    pub async fn put(&self, key: T::Key, point: Vector<N>) -> Result<(), Error> {
        check_source::<T>()?;
        self.index.put(&self.name, uuid(&key)?, point).await
    }

    /// Rank only the supplied keys. The owner of the record must decide
    /// eligibility and check permission again when reopening the results.
    pub async fn nearest(
        &self,
        point: Vector<N>,
        allowed: &[T::Key],
        take: usize,
    ) -> Result<Vec<(T::Key, f64)>, Error> {
        check_source::<T>()?;
        if take == 0 || allowed.is_empty() {
            return Ok(Vec::new());
        }
        let mut keys = allowed.iter().map(uuid).collect::<Result<Vec<_>, _>>()?;
        keys.sort_unstable();
        keys.dedup();
        let limit = take.min(keys.len());
        let hits = self.index.nearest(&self.name, point, &keys, limit).await?;
        if hits.len() > limit {
            return Err(Error::Incompatible);
        }
        let mut seen = BTreeSet::new();
        let mut previous = None;
        hits.into_iter()
            .map(|(id, distance)| {
                if !distance.is_finite()
                    || distance < 0.0
                    || keys.binary_search(&id).is_err()
                    || !seen.insert(id)
                    || previous.is_some_and(|last| last > (distance, id))
                {
                    return Err(Error::Incompatible);
                }
                previous = Some((distance, id));
                let key = T::Key::try_from_scalar(Scalar::Uuid(id.as_u128()))
                    .map_err(|_| Error::Incompatible)?;
                Ok((key, distance))
            })
            .collect()
    }
}

fn check_source<T: HasKey>() -> Result<(), Error> {
    if kor_data::uses_containers::<T>().map_err(|error| Error::Provider(Box::new(error)))?
        || kor_data::uses_named_stores::<T>()
    {
        return Err(Error::Unsupported);
    }
    Ok(())
}

fn uuid(key: &impl ColumnType) -> Result<Uuid, Error> {
    match key.to_scalar() {
        Scalar::Uuid(value) => Ok(Uuid::from_u128(value)),
        _ => Err(Error::InvalidValue),
    }
}

#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    InvalidValue,
    Incompatible,
    Unsupported,
    Provider(Box<dyn std::error::Error + Send + Sync>),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidValue => {
                f.write_str("Check the space name, record key and vector coordinates.")
            }
            Self::Incompatible => {
                f.write_str("The index shape or result does not match the requested space.")
            }
            Self::Unsupported => f.write_str("This index cannot supply the requested comparison."),
            Self::Provider(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Provider(error) => Some(error.as_ref()),
            _ => None,
        }
    }
}

/// This library supplies family contracts. Only adapters install a provider.
pub use kor_data::provider::family as module;
