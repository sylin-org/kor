# KoR SQLite adapter

`kor_data_sqlite::sqlite(path)` selects a file. Supply the resulting [database](../../families/kor-data-relational/README.md) to the same [host](../../poc/0/relational/README.md) you would use for PostgreSQL.

Each operation opens its own connection to the file through bundled SQLite. Empty paths and `:memory:` would create different stores on successive calls and are refused. Connections enable foreign keys and wait up to five seconds for a busy writer.

The family starts writes with `BEGIN IMMEDIATE`. The adapter verifies ordinary `STRICT` tables, binary collation on columns and primary keys, and the declared key positions. Boolean values use integers and UUIDs use 16-byte blobs. A mismatch stops the operation. Correct the mapping or migrate the file explicitly.
