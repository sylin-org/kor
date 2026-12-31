# PostgreSQL vector search

`kor_data_pgvector::pgvector(config)` supplies a [vector index](../../families/kor-data-vector/README.md) for a trusted local PostgreSQL server. It opens one non-TLS connection per operation on a blocking worker.

Only `ensure` requests the `vector` extension and creates missing tables. Use a PostgreSQL installation that supplies pgvector and a role allowed to create the extension in `public`. A space named `covers` uses `public.__kor_vector_covers` with one native `vector(N)` per tenant and UUID. Each operation checks that shape. Putting the same key again replaces its point within that tenant.

Search computes pgvector's Euclidean distance for every allowed key in the requested tenant. It orders those results by distance and UUID before limiting the answer. The query materializes the eligible distances so an approximate index cannot narrow the candidates.

Coordinates are single precision. Two very close distances can tie in pgvector even when a calculation that accumulates in double precision distinguishes them. UUID order resolves these ties.

The [provider checks](../../poc/0/colors/tests/provider.rs) exercise schema drift and a space with an HNSW index. Run them with the locally cached `pgvector/pgvector:pg17-trixie` image. Without `--vector`, the helper starts ordinary PostgreSQL 17.

```sh
python -B scripts/check_postgres.py --vector cargo test --locked --manifest-path poc/0/Cargo.toml -p p6-colors --features vector --test provider
```
