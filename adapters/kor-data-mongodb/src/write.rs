//! Native conditional writes and writer requirements share a transaction.
use crate::{Mongo, catalog, codec, driver};
use kor_data::provider::Intent;
use kor_data_document::{Error, Field, Layout, Requirement, Shape};
use linqr::ir::Scalar;
use mongodb::bson::{Bson, Document, doc};
use mongodb::options::ReturnDocument;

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
) -> Result<i64, Error> {
    if !matches!(intent, Intent::Create | Intent::Replace | Intent::Edit(_)) {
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
    if let Intent::Edit(revision) = intent {
        filter.insert("left.revision", revision);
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
        if intent == Intent::Create {
            left.insert("revision", 1_i64);
            let record = doc! {"left":left,"right":right};
            records
                .insert_one(record)
                .session(&mut session)
                .run()
                .map_err(driver)?;
            return Ok(1);
        }
        // The equality filter supplies the identity on an upsert. An edit
        // changes the payload and revision without rewriting scope fields.
        let update = doc! {"$set":{"right":right},"$inc":{"left.revision":1_i64}};
        let saved = records
            .find_one_and_update(filter, update)
            .projection(doc! {"_id":0,"left.revision":1})
            .upsert(intent == Intent::Replace)
            .return_document(ReturnDocument::After)
            .session(&mut session)
            .run()
            .map_err(driver)?
            .ok_or(Error::Conflict)?;
        saved
            .get_document("left")
            .and_then(|m| m.get_i64("revision"))
            .map_err(|_| Error::Decode)
    })();
    let stamp = match result {
        Ok(stamp) => stamp,
        Err(error) => {
            let _ = session.abort_transaction().run();
            return Err(error);
        }
    };
    session.commit_transaction().run().map_err(|e| {
        if e.contains_label("TransientTransactionError") {
            Error::Conflict
        } else {
            Error::UnknownCommit
        }
    })?;
    Ok(stamp)
}
