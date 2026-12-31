//! Native conditional writes and writer requirements share a transaction.
use crate::{Mongo, catalog, codec, driver};
use kor_data::{Tenant, provider::Intent};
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
    tenant: Tenant,
    intent: Intent,
    values: &[Scalar],
) -> Result<i64, Error> {
    let right = object(&layout.fields, values)?;
    let expected = catalog::contract(layout, required)?;
    let mut filter = doc! {"left.tenant":tenant.0};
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
            let record = doc! {"left":{"tenant":tenant.0,"revision":1_i64},"right":right};
            records
                .insert_one(record)
                .session(&mut session)
                .run()
                .map_err(driver)?;
            return Ok(1);
        }
        let update =
            doc! {"$set":{"right":right,"left.tenant":tenant.0},"$inc":{"left.revision":1_i64}};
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
