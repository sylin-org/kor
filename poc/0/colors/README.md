# P6 · Find artwork by color

The [gallery](tests/gallery.rs) saves PNGs in PostgreSQL and opens them through a fresh host. Enable `vector` to add [color search](tests/gallery/vector.rs) to the same catalog. The search compares the proportions of pixels in eight RGB bins. It measures color similarity only.

```rust
let allowed = Artwork::records().under(&permit)
    .select(|a| a.id).all().await?;
let hits = colors.nearest(point, &allowed, 3).await?;
let works = Artwork::find_many(hits.iter().map(|hit| hit.0))
    .under(&permit).await?;
```

The SQL query selects eligible IDs before ranking. A closer private picture cannot take one of the three places. This [vector space](../../../families/kor-data-vector/README.md) still uses a legacy numeric key and a locally chosen table name. It cannot follow contributed index names or the full set of Data partitions. Reopening the hits through Data checks permission again. If access changed, the corresponding slot is empty.

The proof decodes the permitted PNGs and compares the result with direct Euclidean distances. The samples use proportions in sixteenths. Their squared distances are exactly representable in single precision. Two pictures tie even when the limit cuts through the tie. The lower UUID wins. The [provider checks](tests/provider.rs) also exercise schema changes and exact search with an approximate index present.

## What commits together

The [record adapter](../../../adapters/kor-data-postgres/README.md) and [vector adapter](../../../adapters/kor-data-pgvector/README.md) open independent connections to the same server. When the application requires one commit, it asks for one operation that owns both writes. Neither adapter provides it. `app.run` reports the missing dependency, and both stores remain empty for that ID.

The application can choose separate commits. A newly saved picture then stays out of the results until the caller indexes it. A replacement picture gets a new artwork ID and needs its own point. Hiding the earlier work removes it from the permitted ranking immediately. This example refreshes explicitly. It has no automatic repair or ordering of competing refreshes.

## Run the two configurations

Use the local Docker images `postgres:17-alpine` and `pgvector/pgvector:pg17-trixie`. Each command starts a fresh disposable server.

```sh
python -B scripts/check_postgres.py cargo test --frozen --manifest-path poc/0/Cargo.toml -p p6-colors
python -B scripts/check_postgres.py --vector cargo test --frozen --manifest-path poc/0/Cargo.toml -p p6-colors --features vector
```

The default dependency tree omits both vector crates. In the second run, record operations still leave the extension absent. Only `colors.ensure().await?` requests it. After dropping the indexed host, the gallery repeats the same record operations with a fresh record-only host.
