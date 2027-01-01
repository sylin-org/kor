# PoC 0 / P4 · Who owns the picture?

A handbill owns its picture. Saving the handbill leaves the artwork catalog empty. To exhibit a picture independently, save the picture itself. The exhibition can then refer to the resulting work by `Id<Artwork>`.

```rust
let work = picture.save().await?;
exhibition.featured = work.id;
exhibition.save().await?;
```

Two works can have identical PNGs and different titles. Edit the title on the returned `Artwork` and call `save()` to rename it. Changing the exhibition's selection leaves both works available.

The [test](tests/pictures.rs) saves, edits and verifies in three separate processes. A catalog reader can filter by dimensions and project titles or widths while a permit withholds the complete work. The [driver observer](tests/observe/mod.rs) counts payload selections. Editing a title and reading labels require zero. Opening the pictures checks the exact PNG bytes and every RGBA pixel.

Run from the repository root. The first command uses SQLite alone. The second adds a file library and moves a cover there while its proof stays inline. The third repeats both layouts on SQLite and a disposable PostgreSQL 17 instance through Docker.

```sh
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p4-assets
cargo test --frozen --manifest-path poc/0/Cargo.toml -p p4-assets --features storage
python -B scripts/check_postgres.py cargo test --frozen --manifest-path poc/0/Cargo.toml -p p4-assets --all-features
```

## Choose the library for a new picture

With `storage` enabled, [the second application](tests/destinations.rs) saves the same picture to two galleries. It changes the host default after restart. Look at `create` for the choices the author makes and `routes` for what each database actually recorded. The [host](../../../families/kor-data-relational/README.md#offer-several-destinations) owns the names. Call `save_to` for an exception or [give several saves a shared default](../../../pillars/kor-media/README.md#choose-a-gallery).

The test interleaves scopes, cancels one, retries a create after an ID conflict and edits an earlier work after restart. Renaming a work leaves its bytes in the original gallery. Saving a replacement picture creates a new artwork ID and a new object ID for its bytes in the selected gallery. Both images remain available. A missing gallery refuses the save before reading the source payload.

## Reuse a picture

[Two views of one image](recipe.md) shows how to use one decode for a preview and for analysis. The caller can keep either result, replace one branch or finish without saving.
