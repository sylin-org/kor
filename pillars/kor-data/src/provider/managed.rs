//! Lower the domain plan directly. Physical choices travel with the input,
//! outside the schema and the reusable template.
use linqr::ir::{FieldId, LogicalPlan, LogicalStage, Scalar};
use linqr::{Fetch, HasKey};
use linqr_store::{PhysicalTemplate, StorageRelation, lower_relation_to_physical};
use std::fmt;

/// A refusal before any request reaches the store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// A field lost its identity or type in the stored shape.
    Schema,
    /// The question cannot produce the requested kind of observation.
    Unsupported,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Schema => "The stored shape does not preserve the model's fields.",
            Self::Unsupported => "The question cannot produce this kind of managed observation.",
        })
    }
}

impl std::error::Error for Error {}

/// Check that a mapping can account for every declared leaf, including
/// fields omitted by the query derive. The returned columns are owned
/// content. A provider must preserve their bytes or refuse the mapping.
pub fn owned_content<T: crate::Entity>() -> Result<Vec<FieldId>, Error> {
    let columns = &T::schema().columns;
    let paths = T::declared_paths();
    if columns.len() != T::LEAVES
        || columns.len() != paths.len()
        || columns.len() > u16::MAX as usize
    {
        return Err(Error::Schema);
    }
    let content = super::content_fields::<T>();
    for (index, (column, declared)) in columns.iter().zip(&paths).enumerate() {
        // A physical provider may separate a verified binary slot from its
        // bytes. A UUID with a matching name alone never earns that right.
        let path = if content.contains(&FieldId(index as u16)) {
            declared.strip_suffix(&["bytes"]).ok_or(Error::Schema)?
        } else {
            declared.as_slice()
        };
        if !path
            .iter()
            .copied()
            .eq(column.path.iter().map(|s| s.trim_start_matches("r#")))
        {
            return Err(Error::Schema);
        }
    }
    Ok(content)
}

/// The single input consumed by the current managed record families.
/// Compilers may reuse the template. They must bind the returned input anew.
pub struct Lowered<M> {
    pub plan: PhysicalTemplate,
    pub params: Vec<Scalar>,
    pub input: M,
}

/// Seal visible rows before caller stages. Families apply the physical
/// restrictions in `input` at the native source, before this plan.
pub fn lower<T: HasKey, M: Clone>(
    input: M,
    visible: Option<&linqr::Rule<T>>,
    question: &LogicalPlan<T>,
    fetch: Fetch,
    whole: bool,
) -> Result<Lowered<M>, Error> {
    // LinqR appends cursor expressions to a complete page. Only the
    // unmodified entity prefix can receive lazy content readers.
    let page = whole && !question.cursor_keys().is_empty();
    if whole {
        let complete = if page {
            question.projections().len() == T::LEAVES + question.cursor_keys().len()
                && question.projection_origins().take(T::LEAVES).enumerate().all(|(i, origin)|
                    matches!(origin, linqr::ir::ColumnOrigin::Direct{field,..} if field == FieldId(i as u16)))
        } else {
            question.projections().is_empty()
        };
        if !complete
            || question.stages().iter().any(|stage| {
                matches!(
                    stage,
                    LogicalStage::Group(_)
                        | LogicalStage::GroupWindow(_)
                        | LogicalStage::Analytic(_)
                )
            })
        {
            return Err(Error::Unsupported);
        }
    }
    let content = super::content_fields::<T>();
    if !content.is_empty() {
        let mut exposed = false;
        question.visit_columns(!whole, |field, usage| {
            if !page || usage != linqr::ir::ColumnUsage::Project {
                exposed |= content.contains(&field);
            }
        });
        if let Some(rule) = visible {
            rule.visit_columns(false, |field, _| exposed |= content.contains(&field));
        }
        if exposed {
            return Err(Error::Unsupported);
        }
    }
    let mut relation = StorageRelation::from_table::<T>(input, None);
    let expected = visible.map_or(0, |rule| rule.stages().len());
    if let Some(visible) = visible {
        relation.push_mandatory_scope(visible);
    }
    let output;
    let trailing = if whole && !page {
        relation.push_plan(question);
        let fields: Vec<_> = (0..T::LEAVES).map(|i| FieldId(i as u16)).collect();
        output = T::plan()
            .select_fields(&fields)
            .map_err(|_| Error::Schema)?;
        &*output
    } else {
        question
    };
    let (plan, params, mut inputs) =
        lower_relation_to_physical(&relation, trailing, fetch).map_err(|_| Error::Unsupported)?;
    if plan.mandatory_scope.len() != expected || plan.is_multi_relation() || inputs.len() != 1 {
        return Err(Error::Unsupported);
    }
    Ok(Lowered {
        plan,
        params,
        input: inputs.pop().ok_or(Error::Unsupported)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use linqr::Queryable;

    fn model_types<T: Queryable>() -> Vec<linqr::ir::ValueType> {
        T::schema()
            .columns
            .iter()
            .map(|column| column.value_type())
            .collect()
    }

    #[derive(Queryable)]
    struct Country {
        #[linqr(key)]
        code: String,
        name: String,
    }

    #[test]
    fn nested_optional_objects_keep_their_own_required_children() {
        #[derive(Queryable)]
        struct Address {
            city: String,
            country: Option<Country>,
            unit: Option<String>,
        }

        #[derive(Queryable)]
        struct Route {
            #[linqr(key)]
            id: i64,
            destination: Option<Address>,
        }

        let boundaries: Vec<_> = Route::schema()
            .columns
            .iter()
            .map(|col| col.required_in())
            .collect();
        assert_eq!(boundaries, [None, Some(1), Some(2), Some(2), None]);
        let Lowered { plan, input, .. } = lower(
            "north",
            None,
            Route::plan().find(8).plan(),
            Fetch::First,
            true,
        )
        .unwrap();
        assert_eq!(input, "north");
        assert_eq!(plan.output_types(), model_types::<Route>());
    }

    #[cfg(feature = "blob")]
    #[test]
    fn only_complete_observations_may_request_a_content_version() {
        use linqr::{Uuid, capture::Val};

        #[kor::entity]
        struct Document {
            id: i64,
            title: String,
            content: crate::Blob,
        }

        let full = Document::plan().all();
        let Lowered { plan, .. } = lower((), None, full.plan(), Fetch::All, true).unwrap();
        assert_eq!(plan.output_types(), model_types::<Document>());
        let titles = Document::plan().select(|d| d.title).all();
        let Lowered { plan, .. } = lower((), None, titles.plan(), Fetch::All, false).unwrap();
        assert_eq!(
            plan.output_types(),
            [Document::schema().col(Document::F_TITLE).value_type()]
        );

        let by_index = Document::plan()
            .select_fields(&[Document::F_CONTENT])
            .unwrap()
            .all();
        let version = || Val::<Uuid>::field(Document::F_CONTENT);
        let by_type = Document::plan().select(|_| version()).all();
        let ordered = Document::plan().order_by(|_| version()).all();
        let restricted = Document::try_rule(|_| version().is_in([Uuid::NIL])).unwrap();
        for result in [
            lower((), None, full.plan(), Fetch::All, false),
            lower((), None, by_index.plan(), Fetch::All, false),
            lower((), None, by_type.plan(), Fetch::All, false),
            lower((), None, ordered.plan(), Fetch::All, true),
            lower((), None, restricted.all().plan(), Fetch::All, true),
            lower((), Some(&restricted), titles.plan(), Fetch::All, false),
        ] {
            assert!(matches!(result, Err(Error::Unsupported)));
        }
    }
}
