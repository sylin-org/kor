//! An optional, persistent cache of points for authorized search inputs.
//! The host approves an index for one managed store. Its public provider
//! interface can rank content IDs independently of the record key type.

use crate::{Engine, Error, Ranking};
use kor_data::Entity;
use kor_data::{Store, resource};
use kor_data_vector::{Index, Uuid, Vector};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, sync::Arc};

/// Install in the same scope as the store assignment. The first search
/// with eligible inputs may create the vector space. The host must reserve
/// this namespace for one audience, keep store identities stable across
/// restarts, and version the engine whenever the meaning of text changes.
/// Old points remain stored until the host removes them.
pub fn indexed<T: Entity, const N: usize>(
    store: Store,
    index: impl Index<N> + 'static,
) -> Ranking<T> {
    let index = Arc::new(index);
    Ranking::new(move |engine, query, texts| {
        let index = index.clone();
        let store = store.clone();
        Box::pin(async move { distances::<T, N>(&store, &*index, engine, query, texts).await })
    })
}

async fn distances<T: Entity, const N: usize>(
    store: &Store,
    index: &impl Index<N>,
    engine: &Engine,
    query: &[f32],
    texts: &[String],
) -> Result<Vec<f64>, Error> {
    let source = resource::<T>().map_err(|_| Error::Index)?;
    // Data reports the layout but deliberately omits discriminator values.
    // Refuse a shared space when we cannot identify its audience.
    if source.store.as_ref() != store || !source.partition.keys.is_empty() {
        return Err(Error::Index);
    }
    let name = source.name.as_deref().ok_or(Error::Index)?;
    let space = kor_data_vector::index_name(&format!("semantic_{N}_{name}"));
    let profile = engine.profile().ok_or(Error::Index)?;
    let query = Vector::<N>::from_slice(query).map_err(|_| Error::Index)?;

    // A late writer can only populate its own inputs. Include the store
    // even when two allocations share an index and the same relation name.
    let mut namespace = Sha256::new();
    for part in [source.provider, store.name(), &space, profile] {
        namespace.update((part.len() as u64).to_be_bytes());
        namespace.update(part.as_bytes());
    }
    let mut inputs = BTreeMap::new();
    let mut keys = Vec::with_capacity(texts.len());
    for text in texts {
        let digest = namespace.clone().chain_update(text.as_bytes()).finalize();
        let id = Uuid::from_bytes(digest[..16].try_into().unwrap());
        if inputs.insert(id, text).is_some_and(|prior| prior != text) {
            return Err(Error::Index);
        }
        keys.push(id);
    }
    let allowed: Vec<_> = inputs.keys().copied().collect();
    index.ensure(&space).await.map_err(|_| Error::Index)?;
    let read = async || {
        let hits = index
            .nearest(&space, query, &allowed, allowed.len())
            .await
            .map_err(|_| Error::Index)?;
        let mut found = BTreeMap::new();
        for (id, distance) in hits {
            if !distance.is_finite()
                || distance < 0.0
                || !inputs.contains_key(&id)
                || found.insert(id, distance).is_some()
            {
                return Err(Error::Index);
            }
        }
        Ok(found)
    };
    let mut found = read().await?;
    if found.len() < inputs.len() {
        let mut missing = Vec::with_capacity(inputs.len() - found.len());
        for (&id, text) in &inputs {
            if !found.contains_key(&id) {
                let point = engine.point(text).await?;
                let vector = Vector::from_slice(&point).map_err(|_| Error::Index)?;
                missing.push((id, vector));
            }
        }
        // A failed inference must not publish a prefix of the batch.
        // A provider failure during publication may still leave valid points.
        for (id, vector) in missing {
            index
                .put(&space, id, vector)
                .await
                .map_err(|_| Error::Index)?;
        }
        found = read().await?;
    }
    // Restore one distance per candidate, including repeated texts. Only
    // the caller can break ties between records and apply the requested limit.
    keys.iter()
        .map(|id| found.get(id).copied().ok_or(Error::Index))
        .collect()
}
