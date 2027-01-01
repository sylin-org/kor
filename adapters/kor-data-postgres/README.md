# KoR PostgreSQL adapter

`kor_data_postgres::postgres(config)` returns a relational database. A standalone operation opens a fresh PostgreSQL connection on a worker. Operations in one [Data transaction](../../pillars/kor-data/README.md#save-edits-together) share one session. The adapter executes the native statements and handles driver failures. Prelude currently shares SQL transaction sequencing in the [relational family](../../families/kor-data-relational/README.md#use-one-session-for-the-operation).

This Prelude adapter uses `postgres::NoTls`. Use a trusted local test server. The adapter reports connection failure without including the configuration string or server error text.

Unique index inspection uses PostgreSQL 15 or later. The shared cases run on PostgreSQL 17.

Each session narrows its search path to the initial `current_schema()`. Inspection accepts ordinary permanent tables and rejects inherited tables, generated or identity columns and deferrable primary keys. Declare text columns as `TEXT COLLATE "C"` to match the relational family's ordering. A different collation fails verification.

The adapter binds and reads `BOOLEAN`, `BIGINT`, `TEXT`, `BYTEA` and `UUID`. A nullable parameter uses the type PostgreSQL determines when preparing the statement.
