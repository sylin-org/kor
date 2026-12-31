# PoC 0 / P4 · Who owns the picture?

A handbill owns its picture. Saving the handbill leaves the artwork catalog empty. To exhibit a picture independently, save the picture itself. The exhibition can then refer to the resulting work by `Id<Artwork>`.

```rust
let work = picture.save().await?;
exhibition.featured = work.id;
exhibition.save().await?;
```

Two works can have identical PNGs and different titles. Edit the tracked work to rename it. Changing the exhibition's selection leaves both works available.

The [test](tests/pictures.rs) saves, edits and verifies in three separate processes. A catalog reader can filter by dimensions and project titles or widths while a permit withholds the complete work. The [driver observer](tests/observe/mod.rs) counts payload selections. Editing a title and reading labels require zero. Opening the pictures checks the exact PNG bytes and every RGBA pixel.

Run from the repository root. The first command uses SQLite alone. The second adds a file library and moves a cover there while its proof stays inline. The third repeats both layouts on SQLite and a disposable PostgreSQL 17 instance through Docker.

```sh
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p4-assets
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p4-assets --features storage
python -B scripts/check_postgres.py cargo test --frozen --manifest-path poc/0/Cargo.toml -p p4-assets --all-features
```
