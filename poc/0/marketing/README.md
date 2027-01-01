# Prepare a campaign

Give a campaign a headline. Use `poster` to make a layout from a supplied picture. That layout stands on its own. Rendering it saves nothing. The campaign's gallery applies when the campaign saves an original. A caller can override the destination for one save.

```rust
# async fn launch(draft: p7_poster::Picture, finished: p7_poster::Picture)
#     -> Result<(), Box<dyn std::error::Error>> {
use kor_media::library::Gallery;
use p7_marketing::Campaign;

let campaign = Campaign::new("Night Market").in_gallery(Gallery::named("press"));
let proofs = Gallery::named("proofs");
let layout = campaign.poster(draft);
let preview = layout.render().await?;
let proof = proofs.scope(layout.artwork.save()).await??;
let release = campaign.render_and_save_original(finished).await?;
let catalog_id = release.work.id;
let another_print = release.poster.render().await?;
# Ok(())
# }
```

Use `Campaign::new("Night Market")` to follow the application's ordinary placement, including inline storage. Any producer can supply a [picture](../../../pillars/kor-media/README.md#save-the-picture-or-the-work-that-owns-it).

The [campaign](src/lib.rs) asks [Poster](../poster/README.md) to render before it saves anything. It catalogs only the original artwork. Another contributor can use the returned page, poster or editable catalog entry independently. A failed render returns the proposed poster. A failed save returns the proposed artwork, including its generated ID. Reconcile an unknown commit by that ID before retrying.

## Offer to save originals

Call `campaign.poster(picture).render().await?` for a proof. Call `campaign.render_and_save_original(picture).await?` to keep the artwork as well. Both are ordinary Rust calls. A [studio without a catalog](../studio/tests/hosts/choice.rs) can still print a proof. A save returns `ReleaseError::Save` with the original picture and the reason. A [host that needs a catalog before opening](../studio/README.md#open-an-approved-catalog) can verify it explicitly.

## Check the boundary

The [outside host](tests/publish.rs) supplies pixels, an encoded PNG and a picture reopened from the catalog. It checks the page and original pixels, then inspects the recorded placements in SQLite and PostgreSQL. It also makes a render and a save fail separately.

Marketing chooses the headline, the fallback gallery and the order of operations. It says `poster.artwork.save_preferring(self.gallery)`. [Media](../../../pillars/kor-media/README.md#choose-a-gallery) accepts the optional gallery. Data checks the caller's choice when the future runs. The [lost reply test](tests/publish/acknowledgment.rs) lets the database commit, then drops the acknowledgment. A fresh host checks the proposed artwork ID and its content in the same partition. Database and file bindings live in the tests. An observed picture can open twice, once for rendering and once to save an independent copy. The caller can avoid a second read by supplying a picture with bytes already in memory.

```sh
cargo test --locked --manifest-path poc/0/Cargo.toml -p p7-marketing
python -B scripts/check_postgres.py cargo test --locked --manifest-path poc/0/Cargo.toml -p p7-marketing --all-features
cargo tree --locked --manifest-path poc/0/Cargo.toml -p p7-marketing --edges normal,build
```
