//! Native writes and writer requirements share a transaction.
use crate::{Mongo, catalog, codec, driver};
use kor_data::provider::Intent;
use kor_data_document::{Error, Field, Layout, Requirement, Shape};
use linqr::ir::Scalar;
use mongodb::bson::{Bson, Document, doc};

fn object(fields: &[Field], values: &[Scalar]) -> Result<Document, Error> {
    let mut object_doc = Document::new();
    for field in fields {
        let value = match &field.shape {
            Shape::Leaf(i, _) => codec::encode(values.get(*i).ok_or(Error::InvalidValue)?)?,
            Shape::Object(_) if field.absent(values) => Bson::Null,
            Shape::Object(children) => Bson::Document(object(children, values)?),
        };
        object_doc.insert(field.name, value);
    }
    Ok(object_doc)
}

pub(super) fn submit(
    mongo: &Mongo,
    layout: &Layout,
    required: &Requirement,
    coordinates: &[Scalar],
    intent: Intent,
    values: &[Scalar],
) -> Result<(), Error> {
    if !matches!(intent, Intent::Create | Intent::Replace) {
        return Err(Error::Incompatible);
    }
    let right = object(&layout.fields, values)?;
    let expected = catalog::contract(layout, required)?;
    if coordinates.len() != layout.scope.len() {
        return Err(Error::Incompatible);
    }
    let mut left = Document::new();
    let mut filter = Document::new();
    for ((name, _), value) in layout.scope.iter().zip(coordinates) {
        let value = codec::encode(value)?;
        filter.insert(format!("left.{name}"), value.clone());
        left.insert(name, value);
    }
    for &i in &layout.keys {
        filter.insert(layout.key_path(i), codec::encode(&values[i])?);
    }
    let client = mongo.client()?;
    let db = client.database(&mongo.name);
    catalog::verify(&db, layout)?;
    let records = db.collection::<Document>(&layout.name);
    let mut session = client.start_session().run().map_err(driver)?;
    session.start_transaction().run().map_err(driver)?;
    let result = (|| {
        let current = db
            .collection::<Document>(catalog::WRITERS)
            .find_one(doc! {"_id":&layout.name})
            .session(&mut session)
            .run()
            .map_err(driver)?;
        if current.as_ref() != Some(&expected) {
            return Err(Error::Incompatible);
        }
        let record = doc! {"left":left,"right":right};
        if intent == Intent::Create {
            records
                .insert_one(record)
                .session(&mut session)
                .run()
                .map_err(driver)?;
        } else {
            records
                .replace_one(filter, record)
                .upsert(true)
                .session(&mut session)
                .run()
                .map_err(driver)?;
        }
        Ok(())
    })();
    if let Err(error) = result {
        let _ = session.abort_transaction().run();
        return Err(error);
    }
    session.commit_transaction().run().map_err(|e| {
        if e.contains_label("TransientTransactionError") {
            Error::Conflict
        } else {
            Error::UnknownCommit
        }
    })?;
    Ok(())
}
