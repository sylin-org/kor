#![forbid(unsafe_code)]

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::error::Error;
use std::fs::{self, File};
use std::io::Write;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn create(db: &Connection, key: &str, title: &str, body: &[u8]) -> Result<i64> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS documents (
            id TEXT PRIMARY KEY, title TEXT NOT NULL, body BLOB NOT NULL,
            revision INTEGER NOT NULL DEFAULT 1
         ) STRICT;",
    )?;
    db.query_row(
        "INSERT INTO documents (id, title, body) VALUES (?1, ?2, ?3)
         ON CONFLICT(id) DO NOTHING RETURNING revision",
        params![key, title, body],
        |row| row.get(0),
    )
    .optional()?
    .ok_or_else(|| "document already exists".into())
}

struct Document {
    revision: i64,
    title: String,
    body: Vec<u8>,
}

fn read(db: &Connection, key: &str) -> rusqlite::Result<Document> {
    db.query_row(
        "SELECT revision, title, body FROM documents WHERE id = ?1",
        [key],
        |row| {
            Ok(Document {
                revision: row.get(0)?,
                title: row.get(1)?,
                body: row.get(2)?,
            })
        },
    )
}

fn rename(db: &Connection, key: &str, expected: i64, title: &str) -> Result<i64> {
    db.query_row(
        "UPDATE documents SET title = ?1, revision = revision + 1
         WHERE id = ?2 AND revision = ?3 RETURNING revision",
        params![title, key, expected],
        |row| row.get(0),
    )
    .optional()?
    .ok_or_else(|| "stale or missing document".into())
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [path, action, key, title, input] if action == "create" => {
            let body = fs::read(input)?;
            let db = Connection::open(path)?;
            println!("{}", create(&db, key, title, &body)?);
        }
        [path, action, key, output] if action == "read" => {
            let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            let doc = read(&db, key)?;
            File::create_new(output)?.write_all(&doc.body)?;
            println!("{}\t{}", doc.revision, doc.title);
        }
        [path, action, key, expected, title] if action == "rename" => {
            let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
            println!("{}", rename(&db, key, expected.parse()?, title)?);
        }
        _ => return Err(
            "p0-document DB (create KEY TITLE INPUT | read KEY OUTPUT | rename KEY REVISION TITLE)"
                .into(),
        ),
    }
    Ok(())
}
