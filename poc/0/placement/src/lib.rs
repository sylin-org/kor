#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use kor::prelude::*;
use kor_data::Blob;

#[entity]
pub struct Document {
    pub title: String,
    pub content: Blob,
}

/// The default host keeps the title and the bytes in one database.
pub fn documents(
    db: &kor_data_relational::Database,
) -> Result<kor_data_relational::Table<Document>, kor_data_relational::Error> {
    db.table::<Document>()
}

/// The only choice this file-backed host adds to the inline one.
#[cfg(feature = "storage")]
pub async fn archive(
    database: &kor_data_relational::Database,
    directory: &std::path::Path,
) -> Result<kor_data_relational::Table<Document>, Box<dyn std::error::Error>> {
    let library: kor_storage::Library = kor_storage_file::open(directory).await?;
    Ok(documents(database)?.external(|d| d.content, library)?)
}
