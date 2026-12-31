//! Bind the document compiler's ordered stages directly to BSON.

use kor_data_document::Error;
use linqr::ir::{ParamId, Scalar, ValueKind, ValueType};
use linqr_store::doc::{DocVal, escape_regex_prefix, escape_regex_suffix};
use mongodb::bson::{Binary, Bson, Document, spec::BinarySubtype};

pub(super) fn encode(value: &Scalar) -> Result<Bson, Error> {
    Ok(match value {
        Scalar::Null => Bson::Null,
        Scalar::Bool(b) => Bson::Boolean(*b),
        Scalar::I64(n) => Bson::Int64(*n),
        Scalar::U64(n) => Bson::Int64((*n).try_into().map_err(|_| Error::InvalidValue)?),
        Scalar::Str(s) if !s.contains('\0') => Bson::String(s.clone()),
        Scalar::Bytes(bytes) => Bson::Binary(Binary {
            subtype: BinarySubtype::Generic,
            bytes: bytes.clone(),
        }),
        Scalar::Uuid(id) => Bson::Binary(Binary {
            subtype: BinarySubtype::Uuid,
            bytes: id.to_be_bytes().to_vec(),
        }),
        Scalar::Str(_) | Scalar::Invalid(_) => return Err(Error::InvalidValue),
        _ => return Err(Error::Unsupported),
    })
}

pub(super) fn decode(value: Option<&Bson>, ty: ValueType) -> Result<Scalar, Error> {
    let Some(value) = value.filter(|v| !matches!(v, Bson::Null)) else {
        return ty.nullable.then_some(Scalar::Null).ok_or(Error::Decode);
    };
    Ok(match (ty.kind, value) {
        (ValueKind::Bool, Bson::Boolean(b)) => Scalar::Bool(*b),
        (ValueKind::I64, Bson::Int64(n)) => Scalar::I64(*n),
        (ValueKind::U64, Bson::Int64(n)) => {
            Scalar::U64((*n).try_into().map_err(|_| Error::Decode)?)
        }
        (ValueKind::Str, Bson::String(s)) if !s.contains('\0') => Scalar::Str(s.clone()),
        (ValueKind::Bytes, Bson::Binary(b)) if b.subtype == BinarySubtype::Generic => {
            Scalar::Bytes(b.bytes.clone())
        }
        (ValueKind::Uuid, Bson::Binary(b)) if b.subtype == BinarySubtype::Uuid => Scalar::Uuid(
            u128::from_be_bytes(b.bytes.as_slice().try_into().map_err(|_| Error::Decode)?),
        ),
        _ => return Err(Error::Decode),
    })
}

pub(super) fn pipeline(stages: &[DocVal], params: &[Scalar]) -> Result<Vec<Document>, Error> {
    stages
        .iter()
        .map(|stage| match bind(stage, params)? {
            Bson::Document(doc) if doc.len() == 1 => Ok(doc),
            _ => Err(Error::Unsupported),
        })
        .collect()
}

fn bind(value: &DocVal, params: &[Scalar]) -> Result<Bson, Error> {
    let param = |id: ParamId| params.get(usize::from(id.0)).ok_or(Error::InvalidValue);
    Ok(match value {
        DocVal::Null => Bson::Null,
        DocVal::Bool(b) => Bson::Boolean(*b),
        DocVal::I32(n) => Bson::Int32(*n),
        DocVal::I64(n) => Bson::Int64(*n),
        DocVal::F64(n) if n.is_finite() => Bson::Double(*n),
        DocVal::F64(_) => return Err(Error::InvalidValue),
        DocVal::Str(s) => Bson::String(s.clone()),
        DocVal::Doc(fields) => {
            let mut doc = Document::new();
            for (name, item) in fields {
                if name.contains('\0') || doc.insert(name.as_ref(), bind(item, params)?).is_some() {
                    return Err(Error::Unsupported);
                }
            }
            Bson::Document(doc)
        }
        DocVal::Arr(items) => Bson::Array(
            items
                .iter()
                .map(|v| bind(v, params))
                .collect::<Result<_, _>>()?,
        ),
        DocVal::Param(id) => match param(*id)? {
            // Membership lists are query operands, never array-valued columns.
            Scalar::List(items) => Bson::Array(items.iter().map(encode).collect::<Result<_, _>>()?),
            scalar => encode(scalar)?,
        },
        DocVal::PrefixRegex(id) | DocVal::SuffixRegex(id) => {
            let Scalar::Str(pattern) = param(*id)? else {
                return Err(Error::InvalidValue);
            };
            if pattern.contains('\0') {
                return Err(Error::InvalidValue);
            }
            Bson::String(if matches!(value, DocVal::PrefixRegex(_)) {
                escape_regex_prefix(pattern)
            } else {
                escape_regex_suffix(pattern)
            })
        }
        DocVal::Relation(_) => return Err(Error::Unsupported),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use linqr_store::doc::RelationSlot;
    use mongodb::bson::doc;

    #[test]
    fn only_nullable_slots_allow_absence_or_null() {
        for value in [None, Some(&Bson::Null)] {
            assert_eq!(
                decode(value, ValueType::of(ValueKind::Str, true)).unwrap(),
                Scalar::Null
            );
            assert!(matches!(decode(value, ValueType::BOOL), Err(Error::Decode)));
        }
    }

    #[test]
    fn unsigned_values_must_fit_a_nonnegative_bson_long() {
        let ty = ValueType::of(ValueKind::U64, false);
        let max = Scalar::U64(i64::MAX as u64);
        let stored = encode(&max).unwrap();
        assert_eq!(stored, Bson::Int64(i64::MAX));
        assert_eq!(decode(Some(&stored), ty).unwrap(), max);
        assert!(matches!(
            encode(&Scalar::U64(u64::MAX)),
            Err(Error::InvalidValue)
        ));
        for bad in [Bson::Int64(-1), Bson::Int32(1), Bson::String("1".into())] {
            assert!(matches!(decode(Some(&bad), ty), Err(Error::Decode)));
        }
    }

    #[test]
    fn uuid_and_bytes_keep_distinct_binary_subtypes() {
        let key = Scalar::Uuid(0x0102030405060708090a0b0c0d0e0f10);
        let raw = Scalar::Bytes((1..=16).collect());
        let uuid = ValueType::of(ValueKind::Uuid, false);
        let bytes = ValueType::of(ValueKind::Bytes, false);
        let native = encode(&key).unwrap();
        assert_eq!(
            native,
            Bson::Binary(Binary {
                subtype: BinarySubtype::Uuid,
                bytes: (1..=16).collect(),
            })
        );
        let payload = encode(&raw).unwrap();
        assert_eq!(decode(Some(&native), uuid).unwrap(), key);
        assert_eq!(decode(Some(&payload), bytes).unwrap(), raw);
        let short = Bson::Binary(Binary {
            subtype: BinarySubtype::Uuid,
            bytes: vec![0; 15],
        });
        for (value, ty) in [(&short, uuid), (&payload, uuid), (&native, bytes)] {
            assert!(matches!(decode(Some(value), ty), Err(Error::Decode)));
        }
    }

    fn field(key: &'static str, value: DocVal) -> DocVal {
        DocVal::Doc(vec![(key.into(), value)])
    }

    #[test]
    fn binds_slots_by_index_and_keeps_sort_priority() {
        use DocVal::{Arr, Doc, I32, Param, PrefixRegex, SuffixRegex};
        let pattern = ParamId(1);
        let stages = [
            field(
                "$match",
                field(
                    "$and",
                    Arr(vec![
                        field("right.title", field("$regex", PrefixRegex(pattern))),
                        field("right.note", field("$regex", SuffixRegex(pattern))),
                        field("right.id", field("$in", Param(ParamId(2)))),
                    ]),
                ),
            ),
            field(
                "$sort",
                Doc(vec![("right.z".into(), I32(-1)), ("_id".into(), I32(1))]),
            ),
            field("$limit", Param(ParamId(0))),
        ];
        let params = [
            Scalar::U64(3),
            Scalar::Str("a.$".into()),
            Scalar::List(vec![Scalar::I64(8)]),
        ];
        let bound = pipeline(&stages, &params).unwrap();
        assert_eq!(
            bound[0],
            doc! { "$match": { "$and": [
                { "right.title": { "$regex": r"^a\.\$" } },
                { "right.note": { "$regex": r"a\.\$\z" } },
                { "right.id": { "$in": [8_i64] } }
            ] } }
        );
        let sort = bound[1].get_document("$sort").unwrap();
        assert!(sort.keys().map(String::as_str).eq(["right.z", "_id"]));
        assert_eq!(bound[2], doc! { "$limit": 3_i64 });
    }

    #[test]
    fn rejects_missing_slots_invalid_patterns_and_foreign_relations() {
        let params = [Scalar::I64(1)];
        for hole in [DocVal::Param(ParamId(1)), DocVal::PrefixRegex(ParamId(0))] {
            assert!(matches!(bind(&hole, &params), Err(Error::InvalidValue)));
        }
        let lookup = field("$lookup", field("from", DocVal::Relation(RelationSlot(1))));
        assert!(matches!(
            pipeline(&[lookup], &params),
            Err(Error::Unsupported)
        ));
    }

    #[test]
    fn dollar_prefixed_strings_stay_literal_in_matchers_and_expressions() {
        use linqr::{Fetch, Queryable, ir::LogicalPlan};
        use linqr_store::doc::{DocDialect, DocumentCompiler};

        #[derive(Queryable)]
        struct Note {
            title: String,
        }

        let filter = |query: &LogicalPlan<Note>| {
            let (plan, params) = linqr_store::lower_to_physical(None, query, Fetch::All).unwrap();
            let compiled =
                DocumentCompiler::compile_with_dialect(&plan, DocDialect::MONGODB, false).unwrap();
            let stages = pipeline(&compiled.stages, &params).unwrap();
            stages[0].get_document("$match").unwrap().clone()
        };
        let eq = filter(&Note::plan().query(|n| n.title == "$other"));
        assert_eq!(eq, doc! { "title": { "$eq": "$other" } });
        let expr = filter(&Note::plan().query(|n| n.title.trim() == "$other"));
        let args = expr
            .get_document("$expr")
            .unwrap()
            .get_array("$eq")
            .unwrap();
        assert_eq!(args[1], Bson::Document(doc! { "$literal": "$other" }));
        let names = ["$other".to_owned(), "$$ROOT".to_owned()];
        let direct = filter(&Note::plan().query(|n| n.title.is_in(&names)));
        assert_eq!(direct, doc! { "title": { "$in": ["$other", "$$ROOT"] } });
        let computed = filter(&Note::plan().query(|n| n.title.trim().is_in(&names)));
        let args = computed
            .get_document("$expr")
            .unwrap()
            .get_array("$in")
            .unwrap();
        assert_eq!(
            args[1],
            Bson::Document(doc! { "$literal": ["$other", "$$ROOT"] })
        );
    }
}
