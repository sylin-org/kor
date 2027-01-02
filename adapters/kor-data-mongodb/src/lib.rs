#![forbid(unsafe_code)]
//! MongoDB sessions, BSON values and native collection checks for KoR Prelude.

mod catalog;
mod codec;
mod write;

use kor_data::provider::{Adapter, Intent, Settings};
use kor_data_document::{Database, Error};
use kor_data_document::{Layout, Provider, Requirement, SchemaChange};
use linqr::ir::Scalar;
use linqr_store::doc::{DocDialect, DocPipeline, DocumentResult};
use mongodb::bson::{Bson, Document};
use mongodb::error::{ErrorKind, WriteFailure};
use mongodb::sync::Client;

use std::sync::LazyLock;

/// Offer MongoDB to the host. The target database is independent of the URI's auth database.
pub fn module() -> Adapter<Database<Mongo>> {
    Adapter::new("mongodb", 10, |settings: &Settings| {
        let name = settings.database().ok_or(Error::InvalidValue)?;
        if name.is_empty()
            || name.len() > 63
            || name.contains(['\0', '/', '\\', '.', ' ', '"', '$'])
        {
            return Err(Error::InvalidValue.into());
        }
        mongodb::options::ConnectionString::parse(settings.address())
            .map_err(|_| Error::InvalidValue)?;
        Ok(mongodb(settings.address(), name))
    })
    .read_ahead()
    .locations(
        "mongodb",
        |s| s.database().map(String::from),
        |a, b| !a.eq_ignore_ascii_case(b),
    )
}

/// Select a database without opening a connection.
pub fn mongodb(uri: impl Into<String>, name: impl Into<String>) -> Database<Mongo> {
    let uri = uri.into();
    Mongo::open(name, move || {
        Client::with_uri_str(uri).map_err(|_| Error::Unavailable)
    })
}

/// Reuse a caller's connection pool, authentication and command monitoring.
pub fn from_client(client: Client, name: impl Into<String>) -> Database<Mongo> {
    Mongo::open(name, move || Ok(client))
}

type Open = Box<dyn FnOnce() -> Result<Client, Error> + Send + Sync>;

pub struct Mongo {
    name: String,
    client: LazyLock<Result<Client, Error>, Open>,
}

impl Mongo {
    fn open(
        name: impl Into<String>,
        open: impl FnOnce() -> Result<Client, Error> + Send + Sync + 'static,
    ) -> Database<Self> {
        Database::new(Self {
            name: name.into(),
            client: LazyLock::new(Box::new(open)),
        })
    }

    fn client(&self) -> Result<&Client, Error> {
        self.client.as_ref().map_err(|e| *e)
    }
}

fn driver(error: mongodb::error::Error) -> Error {
    if error.contains_label("TransientTransactionError") {
        return Error::Conflict;
    }
    let code = match error.kind.as_ref() {
        ErrorKind::Write(WriteFailure::WriteError(e)) => e.code,
        ErrorKind::Command(e) => e.code,
        _ => return Error::Unavailable,
    };
    match code {
        11000 | 112 => Error::Conflict,
        121 => Error::InvalidValue,
        26 | 48 | 85 | 86 => Error::Schema,
        _ => Error::Unavailable,
    }
}

impl Provider for Mongo {
    const DIALECT: DocDialect = DocDialect::MONGODB;

    fn verify(&self, layout: &Layout, required: Option<&Requirement>) -> Result<(), Error> {
        catalog::inspect(&self.client()?.database(&self.name), layout, required)
    }

    fn ensure(&self, layout: &Layout, required: &Requirement) -> Result<SchemaChange, Error> {
        catalog::ensure(&self.client()?.database(&self.name), layout, required)
    }

    fn query(
        &self,
        layout: &Layout,
        query: &DocPipeline,
        params: &[Scalar],
    ) -> Result<Vec<Vec<Scalar>>, Error> {
        let mut rows = Vec::new();
        self.scan(layout, query, params, &mut |row| {
            rows.push(row);
            true
        })?;
        Ok(rows)
    }

    fn scan(
        &self,
        layout: &Layout,
        query: &DocPipeline,
        params: &[Scalar],
        emit: &mut dyn FnMut(Vec<Scalar>) -> bool,
    ) -> Result<(), Error> {
        let stages = codec::pipeline(&query.stages, params)?;
        let db = self.client()?.database(&self.name);
        catalog::verify(&db, layout)?;
        let mut cursor = db
            .collection::<Document>(&layout.name)
            .aggregate(stages)
            .batch_size(32)
            .run()
            .map_err(driver)?;
        if query.result == DocumentResult::Count {
            // MongoDB omits the count document for an empty input.
            let count = match cursor.next().transpose().map_err(driver)? {
                None => 0,
                Some(row) => match row.get("n") {
                    Some(Bson::Int32(n)) => i64::from(*n),
                    Some(Bson::Int64(n)) => *n,
                    _ => return Err(Error::Decode),
                },
            };
            emit(vec![Scalar::U64(
                count.try_into().map_err(|_| Error::Decode)?,
            )]);
            return Ok(());
        }
        let columns: Vec<_> = query.columns().collect();
        for result in cursor {
            let row = result.map_err(driver)?;
            if !emit(
                columns
                    .iter()
                    .map(|(name, ty)| codec::decode(row.get(name), *ty))
                    .collect::<Result<_, _>>()?,
            ) {
                break;
            }
        }
        Ok(())
    }

    fn write(
        &self,
        layout: &Layout,
        required: &Requirement,
        coordinates: &[Scalar],
        intent: Intent,
        values: &[Scalar],
    ) -> Result<(), Error> {
        write::submit(self, layout, required, coordinates, intent, values)
    }
}
