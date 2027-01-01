# PostgreSQL vector search

`kor_data_pgvector::pgvector(config)` supplies a [vector index](../../families/kor-data-vector/README.md) for a trusted local PostgreSQL server. It opens one non-TLS connection per operation on a blocking worker.

Only `ensure` requests the `vector` extension and creates missing tables. Use a PostgreSQL installation that supplies pgvector and a role allowed to create the extension in `public`.

**Placement gap.** The prototype constructs `public.__kor_vector_covers` directly for a space called `covers`. Its key combines a legacy numeric tenant with a UUID. This bypasses the framework’s contributor choices for names and partitions. The [vector family](../../families/kor-data-vector/README.md) rejects unsupported mappings. The adapter needs the resolved index name and partition before it can support those deployments.

For the supported layout, each operation checks the shape. Putting the same key again replaces its point. Search computes pgvector's Euclidean distance for every eligible key, then orders by distance and UUID before limiting the answer. The query materializes the eligible distances so an approximate index cannot narrow the candidates.

Coordinates are single precision. Two very close distances can tie in pgvector even when a calculation that accumulates in double precision distinguishes them. UUID order resolves these ties.

The [provider checks](../../poc/0/colors/tests/provider.rs) exercise schema drift and a space with an HNSW index. Run them with the locally cached `pgvector/pgvector:pg17-trixie` image. Without `--vector`, the helper starts ordinary PostgreSQL 17.

```sh
python -B scripts/check_postgres.py --vector cargo test --locked --manifest-path poc/0/Cargo.toml -p p6-colors --features vector --test provider
```
