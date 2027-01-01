#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use kor_data::{Blob, Error, Outcome, Reaction, Record, transaction, while_matching};
use kor_media::{png, thumbnail};
use p6_attachments::Attachment;

/// Keep one request for each screenshot that still needs its preview.
pub fn work() -> Reaction<Attachment> {
    while_matching("preview", Attachment::awaiting_preview())
}

/// Keep the source image and the rendered preview, leaving other edits to the owner.
pub struct Prepared {
    id: i64,
    source: Blob,
    preview: Blob,
}

async fn requested(id: i64) -> Result<Option<Attachment>, Error> {
    Attachment::query(Attachment::awaiting_preview().test())
        .query(|a| a.id == id)
        .first()
        .await
}

/// Recheck the current request before fetching any image bytes.
pub async fn prepare(id: i64) -> Result<Option<Prepared>, Error> {
    let Some(source) = requested(id).await? else {
        return Ok(None);
    };
    let bytes = source.content.open().await?;
    let rendered = png::decode(&bytes)
        .and_then(|image| thumbnail(&image, 320))
        .and_then(|small| png::encode(&small))
        .map_err(|error| Error::Provider(Box::new(error)))?;
    Ok(Some(Prepared {
        id,
        source: source.content,
        preview: rendered.into(),
    }))
}

impl Prepared {
    /// Publish only if this image still needs a preview and permission still holds.
    pub async fn publish(self) -> Result<(), Error> {
        let outcome = transaction(async {
            let mut file = requested(self.id).await?.ok_or(Error::Conflict)?;
            if file.content.version() != self.source.version() {
                return Err(Error::Conflict);
            }
            // Keep the original handle so the store also verifies the image's owner.
            file.content = self.source;
            file.preview = self.preview;
            file.ready = true;
            file.save().await?;
            Ok(())
        })
        .await?;
        match outcome {
            Outcome::Committed(()) => Ok(()),
            Outcome::RolledBack(reason) => Err(Error::RollbackRequested(reason)),
        }
    }
}
