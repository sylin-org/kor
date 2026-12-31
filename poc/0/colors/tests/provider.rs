#![forbid(unsafe_code)]
#![cfg(feature = "vector")]

use futures_executor::block_on;
use kor_data_pgvector::pgvector;
use kor_data_postgres::postgres;
use kor_data_relational::Value;
use kor_data_vector::{Error, Index, Tenant, Uuid, Vector};

type Test = Result<(), Box<dyn std::error::Error>>;

#[test]
fn only_ensure_installs_pgvector_and_every_call_checks_the_native_shape() -> Test {
    block_on(async {
        // Keep extension installation independent of the gallery's database.
        p1_relational::postgres()
            .run(|s| s.execute("CREATE DATABASE vector_provider", &[]))
            .await?;
        let config = format!(
            "{} dbname=vector_provider",
            std::env::var("KOR_TEST_POSTGRES")?
        );
        let db = postgres(config.clone());
        let index = pgvector(config);
        let tenant = Tenant(7);
        let origin = Vector::new([0., 0., 0.]);
        let key = Uuid::from_u128(65);

        for invalid in ["", "Alias", "9name", "a.b", "two words", &"x".repeat(41)] {
            assert!(matches!(
                Index::<3>::ensure(&index, invalid).await,
                Err(Error::InvalidValue)
            ));
        }
        assert!(matches!(
            Index::<16001>::ensure(&index, "huge").await,
            Err(Error::Unsupported)
        ));
        assert!(matches!(
            index.put("probe", tenant, key, origin).await,
            Err(Error::Incompatible)
        ));
        assert!(matches!(
            index.nearest("probe", tenant, origin, &[key], 1).await,
            Err(Error::Incompatible)
        ));
        let extensions = db
            .run(|s| {
                s.query(
                    "SELECT EXISTS (SELECT FROM pg_extension WHERE extname='vector')",
                    &[],
                )
            })
            .await?;
        assert_eq!(extensions, [vec![Value::Bool(false)]]);

        Index::<3>::ensure(&index, "probe").await?;
        assert!(matches!(
            Index::<2>::ensure(&index, "probe").await,
            Err(Error::Incompatible)
        ));
        index
            .put("probe", tenant, key, Vector::new([65., 0., 0.]))
            .await?;
        db.run(|s| {
            s.execute(
                "INSERT INTO public.__kor_vector_probe (tenant, key, point)
                 SELECT 7, lpad(to_hex(n), 32, '0')::uuid, ARRAY[n,0,0]::real[]::vector
                 FROM generate_series(1,64) AS n",
                &[],
            )?;
            s.execute(
                "CREATE INDEX ON public.__kor_vector_probe USING hnsw (point vector_l2_ops)",
                &[],
            )
        })
        .await?;
        // The presence of an approximate index must not truncate exact results.
        let allowed: Vec<_> = (1..=65).rev().map(Uuid::from_u128).collect();
        let hits = index.nearest("probe", tenant, origin, &allowed, 65).await?;
        let expected: Vec<_> = (1..=65_u32)
            .map(|n| (Uuid::from_u128(n.into()), f64::from(n)))
            .collect();
        assert_eq!(hits, expected);

        db.run(|s| {
            s.execute(
                "ALTER TABLE public.__kor_vector_probe ALTER COLUMN point DROP NOT NULL",
                &[],
            )
        })
        .await?;
        assert!(matches!(
            Index::<3>::ensure(&index, "probe").await,
            Err(Error::Incompatible)
        ));
        assert!(matches!(
            index.put("probe", tenant, key, origin).await,
            Err(Error::Incompatible)
        ));
        assert!(matches!(
            index.nearest("probe", tenant, origin, &[key], 1).await,
            Err(Error::Incompatible)
        ));
        Ok(())
    })
}
