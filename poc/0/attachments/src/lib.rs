#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use kor::prelude::*;
use kor_data::Blob;

#[entity]
#[derive(Clone)]
pub struct Attachment {
    pub id: i64,
    pub filename: String,
    pub screenshot: bool,
    pub content: Blob,
    pub preview: Blob,
    pub ready: bool,
    pub allowed: bool,
    pub note: String,
}

impl Attachment {
    /// Start with a screenshot that may be previewed.
    pub fn new(id: i64, filename: impl Into<String>, bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            id,
            filename: filename.into(),
            screenshot: true,
            content: Blob::from(bytes.into()),
            preview: Vec::new().into(),
            ready: false,
            allowed: true,
            note: String::new(),
        }
    }

    /// A preview belongs to the original it was made from.
    pub fn replace(&mut self, bytes: impl Into<Vec<u8>>) {
        self.content = Blob::from(bytes.into());
        self.preview = Vec::new().into();
        self.ready = false;
    }

    pub fn awaiting_preview() -> linqr::Rule<Self> {
        Self::rule(|a| a.screenshot && a.allowed && !a.ready)
    }
}
