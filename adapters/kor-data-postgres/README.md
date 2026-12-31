# KoR PostgreSQL adapter

`kor_data_postgres::postgres(config)` returns a relational database. It opens a fresh PostgreSQL connection for each operation on the relational family's worker. The family owns mapping, SQL, transactions and rollback.

This Prelude adapter uses `postgres::NoTls`. Use a trusted local test server. The adapter reports connection failure without including the configuration string or server error text.

Unique index inspection uses PostgreSQL 15 or later. The shared cases run on PostgreSQL 17.

Each session narrows its search path to the initial `current_schema()`. Inspection accepts ordinary permanent tables and rejects inherited tables, generated or identity columns and deferrable primary keys. Declare text columns as `TEXT COLLATE "C"` to match the relational family's ordering. A different collation fails verification.

The adapter binds and reads `BOOLEAN`, `BIGINT`, `TEXT`, `BYTEA` and `UUID`. A nullable parameter uses the type PostgreSQL determines when preparing the statement.
