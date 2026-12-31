#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use kor_data_vector::{Error, Index, Tenant, Uuid, Vector};
use postgres::error::SqlState;
use postgres::{Client, NoTls, Transaction};
use std::sync::Arc;
use uuid::Uuid as NativeId;

/// Open a fresh non-TLS session for each operation on a trusted local server.
pub fn pgvector(config: impl Into<String>) -> PgVector {
    PgVector(config.into().into())
}

/// Exact Euclidean search over the caller's eligible keys.
#[derive(Clone)]
pub struct PgVector(Arc<str>);

fn driver(error: postgres::Error) -> Error {
    match error.code() {
        Some(&SqlState::FEATURE_NOT_SUPPORTED | &SqlState::UNDEFINED_FILE) => Error::Unsupported,
        Some(
            &SqlState::UNDEFINED_TABLE
            | &SqlState::UNDEFINED_OBJECT
            | &SqlState::UNDEFINED_COLUMN
            | &SqlState::DATATYPE_MISMATCH
            | &SqlState::WRONG_OBJECT_TYPE,
        ) => Error::Incompatible,
        Some(code) if code.code().starts_with("22") => Error::InvalidValue,
        _ => Error::Provider("PostgreSQL vector operation failed.".into()),
    }
}

// Space is the only caller input used in an identifier. Bind all values,
// including the point as a binary real[] and the candidate keys as uuid[].
fn relation<const N: usize>(space: &str) -> Result<String, Error> {
    if !(1..=16_000).contains(&N) {
        return Err(Error::Unsupported);
    }
    if space.len() > 40
        || !space.starts_with(|c: char| c.is_ascii_lowercase())
        || !space
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err(Error::InvalidValue);
    }
    Ok(format!(r#"public."__kor_vector_{space}""#))
}

impl PgVector {
    async fn run<const N: usize, R: Send + 'static>(
        &self,
        space: &str,
        ensure: bool,
        operation: impl FnOnce(&mut Transaction<'_>, &str) -> Result<R, Error> + Send + 'static,
    ) -> Result<R, Error> {
        let table = relation::<N>(space)?;
        let config = self.0.clone();
        blocking::unblock(move || {
            let mut client = Client::connect(&config, NoTls)
                .map_err(|_| Error::Provider("Unable to connect to PostgreSQL.".into()))?;
            let mut tx = client.transaction().map_err(driver)?;
            if ensure {
                tx.batch_execute(&format!(
                    "CREATE EXTENSION IF NOT EXISTS vector WITH SCHEMA public;
                     CREATE TABLE IF NOT EXISTS {table} (
                         tenant bigint NOT NULL, key uuid NOT NULL,
                         point public.vector({N}) NOT NULL, PRIMARY KEY (tenant, key)
                     )"
                ))
                .map_err(driver)?;
            }
            // Keep the inspected shape stable until this operation finishes.
            tx.batch_execute(&format!("LOCK TABLE ONLY {table} IN ACCESS SHARE MODE"))
                .map_err(driver)?;
            verify(&mut tx, &table, N as i32)?;
            let result = operation(&mut tx, &table)?;
            tx.commit().map_err(driver)?;
            Ok(result)
        })
        .await
    }
}

fn verify(tx: &mut Transaction<'_>, table: &str, dimensions: i32) -> Result<(), Error> {
    tx.query_opt(
        "SELECT FROM pg_catalog.pg_class c
         JOIN pg_catalog.pg_constraint p ON p.conrelid = c.oid AND p.contype = 'p'
         WHERE c.oid = pg_catalog.to_regclass($1::text)
           AND c.relkind = 'r' AND c.relpersistence = 'p'
           AND NOT p.condeferrable AND p.conkey = ARRAY[1, 2]::smallint[]
           AND NOT EXISTS (SELECT FROM pg_catalog.pg_index i
                           WHERE i.indrelid = c.oid AND NOT i.indisprimary
                             AND (i.indisunique OR i.indisexclusion))
           AND NOT EXISTS (SELECT FROM pg_catalog.pg_inherits
                           WHERE inhrelid = c.oid OR inhparent = c.oid)
           AND EXISTS (SELECT FROM pg_catalog.pg_extension
                       WHERE extname = 'vector' AND extnamespace = 'public'::regnamespace)
           AND (SELECT count(*) = 3 AND bool_and(
                  a.attnotnull AND a.attgenerated = '' AND a.attidentity = '' AND
                  CASE a.attnum
                    WHEN 1 THEN a.attname = 'tenant' AND a.atttypid = 'bigint'::regtype
                    WHEN 2 THEN a.attname = 'key' AND a.atttypid = 'uuid'::regtype
                    WHEN 3 THEN a.attname = 'point' AND a.atttypid = 'public.vector'::regtype
                                AND a.atttypmod = $2
                    ELSE false
                  END)
                FROM pg_catalog.pg_attribute a
                WHERE a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped)",
        &[&table, &dimensions],
    )
    .map_err(driver)?
    .ok_or(Error::Incompatible)?;
    Ok(())
}

impl<const N: usize> Index<N> for PgVector {
    async fn ensure(&self, space: &str) -> Result<(), Error> {
        self.run::<N, _>(space, true, |_, _| Ok(())).await
    }

    async fn put(
        &self,
        space: &str,
        tenant: Tenant,
        key: Uuid,
        point: Vector<N>,
    ) -> Result<(), Error> {
        self.run::<N, _>(space, false, move |tx, table| {
            let key = NativeId::from_u128(key.as_u128());
            let sql = format!(
                "INSERT INTO {table} (tenant, key, point) VALUES ($1, $2, $3::real[]::public.vector)
                 ON CONFLICT (tenant, key) DO UPDATE SET point = excluded.point"
            );
            let written = tx
                .execute(&sql, &[&tenant.0, &key, &point.as_slice()])
                .map_err(driver)?;
            if written != 1 {
                return Err(Error::Incompatible);
            }
            Ok(())
        })
        .await
    }

    async fn nearest(
        &self,
        space: &str,
        tenant: Tenant,
        point: Vector<N>,
        allowed: &[Uuid],
        take: usize,
    ) -> Result<Vec<(Uuid, f64)>, Error> {
        let limit = i64::try_from(take.min(allowed.len())).map_err(|_| Error::InvalidValue)?;
        let keys: Vec<_> = allowed
            .iter()
            .map(|key| NativeId::from_u128(key.as_u128()))
            .collect();
        self.run::<N, _>(space, false, move |tx, table| {
            // Rank the exact distances only after eligibility. An approximate
            // nearest-neighbor index cannot supply a truncated candidate set.
            let sql = format!(
                "WITH eligible AS MATERIALIZED (
                     SELECT key, point OPERATOR(public.<->) $3::real[]::public.vector AS distance
                     FROM {table} WHERE tenant = $1 AND key = ANY($2::uuid[])
                 )
                 SELECT key, distance FROM eligible ORDER BY distance, key LIMIT $4"
            );
            let rows = tx
                .query(&sql, &[&tenant.0, &keys, &point.as_slice(), &limit])
                .map_err(driver)?;
            rows.into_iter()
                .map(|row| {
                    let key: NativeId = row.try_get(0).map_err(driver)?;
                    let distance: f64 = row.try_get(1).map_err(driver)?;
                    if !distance.is_finite() {
                        return Err(Error::InvalidValue);
                    }
                    Ok((Uuid::from_u128(key.as_u128()), distance))
                })
                .collect()
        })
        .await
    }
}
