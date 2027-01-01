//! Lower a question over a model to one observation of its value and metadata.
//! The provider chooses how to represent these fields in its own store.

use super::{Meta, Selection, Stored, Visible};
use linqr::ir::{FieldId, LogicalStage, Scalar};
use linqr::{Fetch, HasKey, Queryable};
use linqr_store::{PhysicalTemplate, StorageRelation, lower_relation_to_physical};
use std::collections::HashMap;
use std::fmt;
use std::marker::PhantomData;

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
    if columns.len() != paths.len() || columns.len() > u16::MAX as usize {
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

/// Metadata and model fields of [`Stored`], each in decoder order.
/// Check path and provenance before assigning any provider-specific names.
pub fn fields<T: HasKey>() -> Result<(Vec<FieldId>, Vec<FieldId>), Error> {
    let columns = &Stored::<T>::schema().columns;
    if columns.len() != Stored::<T>::LEAVES || columns.len() > u16::MAX as usize {
        return Err(Error::Schema);
    }
    let mut paths = HashMap::new();
    for (i, column) in columns.iter().enumerate() {
        let (&branch, path) = column.path.split_first().ok_or(Error::Schema)?;
        if path.is_empty() || paths.insert((branch, path), FieldId(i as u16)).is_some() {
            return Err(Error::Schema);
        }
    }
    Ok((
        side::<T, Meta>("left", &paths)?,
        side::<T, T>("right", &paths)?,
    ))
}

fn side<T: HasKey, Q: Queryable>(
    branch: &'static str,
    paths: &HashMap<(&str, &[&str]), FieldId>,
) -> Result<Vec<FieldId>, Error> {
    let expected = Q::schema();
    let stored = Stored::<T>::schema();
    if expected.columns.len() != Q::LEAVES {
        return Err(Error::Schema);
    }
    expected
        .columns
        .iter()
        .enumerate()
        .map(|(i, column)| {
            let id = *paths
                .get(&(branch, column.path.as_slice()))
                .ok_or(Error::Schema)?;
            let (source, local) = Stored::<T>::source_leaf(id);
            let physical = stored.col(id);
            // Stored adds one segment above the nearest optional parent.
            let required_in = match column.required_in() {
                Some(depth) if (1..column.path.len()).contains(&depth) => Some(depth + 1),
                Some(_) => return Err(Error::Schema),
                None => None,
            };
            if !std::ptr::eq(source, expected)
                || usize::from(local.0) != i
                || physical.value_type() != column.value_type()
                || physical.domain != column.domain
                || physical.validates != column.validates
                || physical.notes != column.notes
                || physical.required_in() != required_in
            {
                return Err(Error::Schema);
            }
            Ok(id)
        })
        .collect()
}

/// Apply tenant and visibility constraints before caller stages. A whole
/// read projects every model field. A plain read
/// keeps exactly the caller's projection.
pub fn lower<T: HasKey>(
    tenant: impl Into<Option<i64>>,
    rows: Option<super::Rows>,
    visible: Option<&linqr::Rule<T>>,
    question: &dyn Selection<T>,
    fetch: Fetch,
    whole: bool,
) -> Result<(PhysicalTemplate, Vec<Scalar>), Error> {
    let (meta, value) = fields::<T>()?;
    // Runtime-selected fields and saved questions can bypass the typed
    // proxy. Only the complete observation below may request a version.
    let content = super::content_fields::<T>();
    if !content.is_empty() {
        let mut exposed = false;
        let mut check = |field, _| exposed |= content.contains(&field);
        question.plan().visit_columns(!whole, &mut check);
        if let Some(rule) = visible {
            rule.visit_columns(false, check);
        }
        if exposed {
            return Err(Error::Unsupported);
        }
    }
    let mut relation = StorageRelation::from_table::<Stored<T>>((), None);
    let tenant = tenant.into();
    // A column-only permit carries an empty row rule. Count the actual
    // predicates so the empty case and a dropped restriction stay distinct.
    let expected = usize::from(tenant.is_some())
        + usize::from(matches!(
            rows,
            Some(super::Rows::Live | super::Rows::Archived)
        ))
        + visible.map_or(0, |rule| rule.stages().len());
    if let Some(tenant) = tenant {
        let rule = Meta::try_rule(|m| m.tenant == tenant).map_err(|_| Error::Unsupported)?;
        let scope = Stored::<T>::plan()
            .select(|_| Visible::<Meta>(&meta, PhantomData))
            .then(&rule);
        relation.push_mandatory_scope(&scope);
    }
    if let Some(super::Rows::Live | super::Rows::Archived) = rows {
        let archived = rows == Some(super::Rows::Archived);
        let membership =
            Meta::try_rule(|m| m.archived == archived).map_err(|_| Error::Unsupported)?;
        let active = Stored::<T>::plan()
            .select(|_| Visible::<Meta>(&meta, PhantomData))
            .then(&membership);
        relation.push_mandatory_scope(&active);
    }
    if let Some(visible) = visible {
        // Keep both restrictions on the relation itself. Later user stages
        // cannot move a window or an alternative ahead of either filter.
        let allowed = Stored::<T>::plan()
            .select(|_| Visible::<T>(&value, PhantomData))
            .then(visible);
        relation.push_mandatory_scope(&allowed);
    }
    let mapped = question.over(&value);
    let output = if whole {
        // Only a complete, unmerged model can bind content readers.
        if !question.plan().projections().is_empty()
            || question.plan().stages().iter().any(|stage| {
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
        relation.push_plan(&mapped);
        Stored::<T>::plan()
            .select_fields(&value)
            .map_err(|_| Error::Schema)?
            .into()
    } else {
        mapped
    };
    let (template, params, _) =
        lower_relation_to_physical(&relation, &output, fetch).map_err(|_| Error::Unsupported)?;
    if template.mandatory_scope.len() != expected {
        return Err(Error::Unsupported);
    }
    Ok((template, params))
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn matching_paths_and_types_are_insufficient_for_an_unrelated_schema() {
        #[derive(Queryable)]
        struct Currency {
            #[linqr(key)]
            code: String,
            name: String,
        }
        let paths = Country::schema()
            .columns
            .iter()
            .map(|column| ("right", column.path.as_slice()))
            .zip(fields::<Country>().unwrap().1)
            .collect();
        assert_eq!(
            side::<Country, Currency>("right", &paths),
            Err(Error::Schema)
        );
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

        let (_, value) = fields::<Route>().unwrap();
        let stored = Stored::<Route>::schema();
        let boundaries: Vec<_> = value
            .iter()
            .map(|&id| stored.col(id).required_in())
            .collect();
        assert_eq!(boundaries, [None, Some(2), Some(3), Some(3), None]);
        let (plan, _) = lower(1, None, None, &Route::plan().find(8), Fetch::First, true).unwrap();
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
        let (plan, _) = lower(3, None, None, &full, Fetch::All, true).unwrap();
        assert_eq!(plan.output_types(), model_types::<Document>());
        let titles = Document::plan().select(|d| d.title).all();
        let (plan, _) = lower(3, None, None, &titles, Fetch::All, false).unwrap();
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
            lower(3, None, None, &full, Fetch::All, false),
            lower(3, None, None, &by_index, Fetch::All, false),
            lower(3, None, None, &by_type, Fetch::All, false),
            lower(3, None, None, &ordered, Fetch::All, true),
            lower(3, None, None, &restricted.all(), Fetch::All, true),
            lower(3, None, Some(&restricted), &titles, Fetch::All, false),
        ] {
            assert!(matches!(result, Err(Error::Unsupported)));
        }
    }
}
