//! Check native admission and scoped indexes before using a collection.
use crate::{codec, driver};
use kor_data_document::{Error, Field, Layout, Requirement, SchemaChange, Shape};
use linqr::ir::ValueKind;
use mongodb::IndexModel;
use mongodb::bson::{Bson, Document, doc};
use mongodb::options::{IndexOptions, ValidationAction, ValidationLevel};
use mongodb::sync::Database;

pub(super) const WRITERS: &str = "__kor_writers";

fn object(fields: &[Field]) -> Result<Document, Error> {
    let mut properties = Document::new();
    let mut required = Vec::new();
    for field in fields {
        let mut spec = match &field.shape {
            Shape::Leaf(_, kind) => match kind {
                ValueKind::I64 => doc! {"bsonType":"long"},
                ValueKind::U64 => doc! {"bsonType":"long","minimum":0_i64},
                ValueKind::Str => doc! {"bsonType":"string"},
                ValueKind::Bool => doc! {"bsonType":"bool"},
                ValueKind::Uuid | ValueKind::Bytes => doc! {"bsonType":"binData"},
                _ => return Err(Error::Unsupported),
            },
            Shape::Object(children) => object(children)?,
        };
        if field.optional {
            let kind = spec.remove("bsonType").ok_or(Error::Schema)?;
            spec.insert("bsonType", vec![kind, Bson::String("null".into())]);
        } else {
            required.push(field.name);
        }
        properties.insert(field.name, spec);
    }
    let mut spec = doc! {"bsonType":"object","properties":properties,"additionalProperties":false};
    if !required.is_empty() {
        spec.insert("required", required);
    }
    Ok(spec)
}

fn validator(layout: &Layout) -> Result<Document, Error> {
    let mut required = Vec::new();
    let mut properties = Document::new();
    for (name, kind) in &layout.scope {
        let bson = match kind {
            ValueKind::I64 => "long",
            ValueKind::Bytes => "binData",
            _ => return Err(Error::Unsupported),
        };
        required.push(name.as_str());
        properties.insert(name, doc! { "bsonType": bson });
    }
    required.push("revision");
    properties.insert("revision", doc! {"bsonType":"long","minimum":1_i64});
    Ok(doc! {"$jsonSchema":{
        "bsonType":"object","additionalProperties":false,
        "required":["left","right"],
        "properties":{
            "_id":{"bsonType":"objectId"},
            "left":{"bsonType":"object","required":required,"additionalProperties":false,
                "properties":properties},
            "right":object(&layout.fields)?
        }
    }})
}

pub(super) fn contract(layout: &Layout, required: &Requirement) -> Result<Document, Error> {
    let rule = codec::pipeline(&required.stages, &required.params)?;
    Ok(doc! {"_id":&layout.name,"schema":&layout.fingerprint,"unique":&layout.unique,"rule":rule})
}

fn installed(db: &Database, layout: &Layout) -> Result<Option<Document>, Error> {
    db.collection::<Document>(WRITERS)
        .find_one(doc! {"_id": &layout.name})
        .run()
        .map_err(driver)
}

/// Inspect both declarations without entering the creation path. MongoDB
/// lists validators and indexes separately. Writes recheck their own rules.
pub(super) fn inspect(
    db: &Database,
    layout: &Layout,
    required: Option<&Requirement>,
) -> Result<(), Error> {
    verify(db, layout)?;
    if let Some(required) = required
        && installed(db, layout)? != Some(contract(layout, required)?)
    {
        return Err(Error::Incompatible);
    }
    Ok(())
}

pub(super) fn ensure(
    db: &Database,
    layout: &Layout,
    required: &Requirement,
) -> Result<SchemaChange, Error> {
    let spec = validator(layout)?;
    let proposal = contract(layout, required)?;
    let collection = db.collection::<Document>(&layout.name);
    let change = if let Some(old) = installed(db, layout)? {
        if old != proposal {
            return Err(Error::Incompatible);
        }
        SchemaChange::Unchanged
    } else {
        // Never adopt an existing collection or repair it as a side effect.
        if db
            .list_collection_names()
            .filter(doc! {"name":&layout.name})
            .run()
            .map_err(driver)?
            .is_empty()
        {
            db.create_collection(&layout.name)
                .validator(spec)
                .validation_level(ValidationLevel::Strict)
                .validation_action(ValidationAction::Error)
                .run()
                .map_err(driver)?;
            for unique in &layout.unique {
                let keys = unique
                    .iter()
                    .map(|path| (path.clone(), Bson::Int32(1)))
                    .collect::<Document>();
                let index = IndexModel::builder()
                    .keys(keys)
                    .options(IndexOptions::builder().unique(true).build())
                    .build();
                collection.create_index(index).run().map_err(driver)?;
            }
        } else {
            return Err(Error::Incompatible);
        }
        verify(db, layout)?;
        db.collection::<Document>(WRITERS)
            .insert_one(proposal)
            .run()
            .map_err(driver)?;
        return Ok(SchemaChange::Created);
    };
    verify(db, layout)?;
    Ok(change)
}

pub(super) fn verify(db: &Database, layout: &Layout) -> Result<(), Error> {
    let info = db
        .list_collections()
        .filter(doc! {"name":&layout.name})
        .run()
        .map_err(driver)?
        .next()
        .transpose()
        .map_err(driver)?
        .ok_or(Error::Schema)?;
    let opts = info.options;
    if opts.validator != Some(validator(layout)?)
        || opts.validation_level != Some(ValidationLevel::Strict)
        || opts.validation_action != Some(ValidationAction::Error)
        || opts.collation.is_some()
    {
        return Err(Error::Schema);
    }
    let mut expected = layout.unique.clone();
    for item in db
        .collection::<Document>(&layout.name)
        .list_indexes()
        .run()
        .map_err(driver)?
    {
        let index = item.map_err(driver)?;
        let Some(opts) = index.options else { continue };
        if opts.unique != Some(true) {
            continue;
        }
        if opts.sparse == Some(true)
            || opts.partial_filter_expression.is_some()
            || opts.collation.is_some()
            || !index.keys.values().all(|v| *v == Bson::Int32(1))
        {
            return Err(Error::Schema);
        }
        let pos = expected
            .iter()
            .position(|key| key.iter().eq(index.keys.keys()))
            .ok_or(Error::Schema)?;
        expected.remove(pos);
    }
    if expected.is_empty() {
        Ok(())
    } else {
        Err(Error::Schema)
    }
}
