#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use kor_data::{Error, Reaction, Record, Tracked, while_matching};
use kor_media::{png, thumbnail};
use p6_attachments::Attachment;

/// Keep one request for each screenshot that still needs its preview.
pub fn work() -> Reaction<Attachment> {
    while_matching("preview", Attachment::awaiting_preview())
}

/// A rendered preview tied to the exact source observation.
pub struct Prepared(Tracked<Attachment>);

/// Recheck the current request before fetching any image bytes.
pub async fn prepare(id: i64) -> Result<Option<Prepared>, Error> {
    let Some(mut source) = Attachment::query(Attachment::awaiting_preview().test())
        .query(|a| a.id == id)
        .first()
        .await?
    else {
        return Ok(None);
    };
    let bytes = source.content.open().await?;
    let rendered = png::decode(&bytes)
        .and_then(|image| thumbnail(&image, 320))
        .and_then(|small| png::encode(&small))
        .map_err(|error| Error::Provider(Box::new(error)))?;
    source.preview = rendered.into();
    source.ready = true;
    Ok(Some(Prepared(source)))
}

impl Prepared {
    /// A changed source, including a permission edit, makes this result stale.
    pub async fn publish(mut self) -> Result<(), Error> {
        self.0.save().await
    }
}
