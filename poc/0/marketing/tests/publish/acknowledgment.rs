use super::*;
use kor_data::Tenant;
use kor_data_relational::{Column, Error as SqlError, Session};

pub(super) async fn reconcile(db: Database, root: &Path) -> Test {
    let tenant = Tenant(29);
    let interrupted = db.clone().wrap_sessions(|real| LoseReply {
        real,
        inserted: false,
    });
    let press = kor_storage_file::open(root.join("press")).await?;
    let proofs = kor_storage_file::open(root.join("proofs")).await?;
    let works = interrupted
        .named_table::<Artwork>("unconfirmed_artworks")?
        .libraries(|a| a.image.bytes, [(PRESS, press), (PROOFS, proofs)])?;
    works.ensure().await?;
    let writer = App::builder().store(works).context(PROOFS).build()?;
    let picture = Picture::encode("Unconfirmed", &pixels(BLUE))?;
    let original = picture.bytes.clone();
    let campaign = Campaign::new(HEADLINE).in_gallery(PRESS);
    let Err(ReleaseError::Save(refused)) = writer
        .scope(campaign.render_and_save_original(picture))
        .with(tenant)
        .await?
    else {
        panic!("the campaign lost the commit reply")
    };
    assert!(matches!(refused.reason, Error::UnknownCommit));
    let proposed = refused.proposal;
    assert_eq!(proposed.image.title, "Unconfirmed");
    assert_eq!(proposed.image.bytes.destination(), Some("press"));
    assert_ne!(proposed.image.bytes.version(), original.version());
    assert_eq!(proposed.image.bytes.open().await?, original.open().await?);
    drop(writer);

    // Reconcile by ID without rendering or saving again. Only the campaign's
    // library is available to this host, so a redirect to proofs cannot pass.
    let press = kor_storage_file::open(root.join("press")).await?;
    let works = db
        .named_table::<Artwork>("unconfirmed_artworks")?
        .libraries(|a| a.image.bytes, [(PRESS, press)])?;
    let reader = App::builder().store(works).build()?;
    assert!(reader.scope(Artwork::find(proposed.id)).await??.is_none());
    let saved = reader
        .scope(Artwork::require(proposed.id))
        .with(tenant)
        .await??;
    assert_eq!(saved.image.title, proposed.image.title);
    assert_eq!(saved.image.bytes.version(), proposed.image.bytes.version());
    assert_eq!(saved.image.bytes.open().await?, original.open().await?);
    assert_eq!(saved.image.open().await?, pixels(BLUE));
    let rows = reader
        .scope(Artwork::records().all())
        .with(tenant)
        .await??;
    assert_eq!(rows.len(), 1);
    Ok(())
}

struct LoseReply {
    real: Box<dyn Session>,
    inserted: bool,
}

impl Session for LoseReply {
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, SqlError> {
        let rows = self.real.query(sql, params)?;
        // Ignore commits that provision the catalog or inventory the library.
        if sql.starts_with(r#"INSERT INTO "unconfirmed_artworks" "#) {
            self.inserted = true;
        }
        Ok(rows)
    }

    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, SqlError> {
        let changed = self.real.execute(sql, params)?;
        if self.inserted && sql == "COMMIT" {
            return Err(SqlError::Driver("lost reply after commit"));
        }
        Ok(changed)
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, SqlError> {
        self.real.columns(table)
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, SqlError> {
        self.real.unique_keys(table)
    }
}
