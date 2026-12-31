//! Map public questions onto a single managed table. Pair supplies column
//! provenance and a typed shape here. No join or second read is involved.

use crate::Error;
use crate::mapping::check_name;
use kor_data::provider::{Meta, Selection, Stored, Visible};
use linqr::ir::{FieldId, LogicalStage, Scalar};
use linqr::{Fetch, HasKey, Queryable};
use linqr_store::sql::column_name;
use linqr_store::{PhysicalTemplate, StorageRelation, lower_relation_to_physical};
use std::collections::{HashMap, HashSet};
use std::marker::PhantomData;

struct Layout {
    meta: Vec<FieldId>,
    value: Vec<FieldId>,
}

// Validate paths before flattening, and names after flattening and column
// overrides. SQLite folds ASCII case even for quoted column names.
fn layout<T: HasKey>() -> Result<Layout, Error> {
    let columns = &Stored::<T>::schema().columns;
    if columns.len() != Stored::<T>::LEAVES || columns.len() > u16::MAX as usize {
        return Err(Error::Schema);
    }
    let mut paths = HashMap::new();
    let mut names = HashSet::new();
    for (i, column) in columns.iter().enumerate() {
        let name = column_name(column);
        check_name(&name)?;
        let (&branch, path) = column.path.split_first().ok_or(Error::Schema)?;
        if !names.insert(name.to_ascii_lowercase())
            || paths.insert((branch, path), FieldId(i as u16)).is_some()
        {
            return Err(Error::Schema);
        }
    }
    Ok(Layout {
        meta: side::<T, Meta>("left", &paths)?,
        value: side::<T, T>("right", &paths)?,
    })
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
            if !std::ptr::eq(source, expected)
                || usize::from(local.0) != i
                || physical.value_type() != column.value_type()
                || physical.domain != column.domain
                || physical.notes != column.notes
                || physical.required_in() != column.required_in().map(|depth| depth + 1)
            {
                return Err(Error::Schema);
            }
            Ok(id)
        })
        .collect()
}

/// Private metadata aliases and public model aliases, each in decoder order.
pub(crate) fn fields<T: HasKey>() -> Result<(Vec<String>, Vec<String>), Error> {
    let Layout { meta, value } = layout::<T>()?;
    let schema = Stored::<T>::schema();
    let name = |id| column_name(schema.col(id));
    Ok((
        meta.into_iter().map(name).collect(),
        value.into_iter().map(name).collect(),
    ))
}

pub(crate) fn lower<T: HasKey>(
    tenant: i64,
    visible: Option<&linqr::Rule<T>>,
    question: &dyn Selection<T>,
    fetch: Fetch,
    tracked: bool,
) -> Result<(PhysicalTemplate, Vec<Scalar>), Error> {
    let Layout { meta, mut value } = layout::<T>()?;
    let rule = Meta::try_rule(|m| m.tenant == tenant).map_err(|_| Error::Unsupported)?;
    let scope = Stored::<T>::plan()
        .select(|_| Visible::<Meta>(&meta, PhantomData))
        .then(&rule);
    let mut relation = StorageRelation::from_table::<Stored<T>>((), Some(&scope));
    if let Some(visible) = visible {
        // Keep both restrictions on the relation itself. Later user stages
        // cannot move a window or an alternative ahead of either filter.
        let allowed = Stored::<T>::plan()
            .select(|_| Visible::<T>(&value, PhantomData))
            .then(visible);
        relation.push_mandatory_scope(&allowed);
    }
    let mapped = question.over(&value);
    if !tracked {
        let (template, params, _) = lower_relation_to_physical(&relation, &mapped, fetch)
            .map_err(|_| Error::Unsupported)?;
        return Ok((template, params));
    }
    // with_plan imports stages only. Never replace a caller's projection
    // or attach a revision to a result that can merge multiple rows.
    if !question.plan().projections().is_empty()
        || question.plan().stages().iter().any(|stage| {
            matches!(
                stage,
                LogicalStage::Group(_) | LogicalStage::GroupWindow(_) | LogicalStage::Analytic(_)
            )
        })
    {
        return Err(Error::Unsupported);
    }
    let relation = relation.with_plan(&mapped);
    value.push(meta[usize::from(Meta::F_REVISION.0)]);
    let output = Stored::<T>::plan()
        .select_fields(&value)
        .map_err(|_| Error::Schema)?;
    let (template, params, _) =
        lower_relation_to_physical(&relation, &output, fetch).map_err(|_| Error::Unsupported)?;
    Ok((template, params))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Dialect, Value};
    use linqr_store::sql::{bind_relational_params, compile_relational};

    #[derive(Queryable)]
    struct Task {
        #[linqr(key)]
        id: i64,
        title: String,
        done: bool,
    }

    #[derive(Queryable)]
    struct Country {
        #[linqr(key)]
        code: String,
        name: String,
    }

    #[test]
    fn tenant_precedes_the_window_and_only_whole_rows_get_a_stamp() {
        let (meta, value) = fields::<Task>().unwrap();
        assert_eq!(meta, ["left_tenant", "left_revision"]);
        assert_eq!(value, ["right_id", "right_title", "right_done"]);
        let open = Task::plan().query(|t| !t.done).order_by(|t| t.id).take(3);
        let rows = lower(42, None, &open.all(), Fetch::All, true).unwrap();
        let titles = lower(42, None, &open.select(|t| t.title).all(), Fetch::All, false).unwrap();
        for ((template, params), projection) in [
            (
                rows,
                r#"_q0."right_id", _q0."right_title", _q0."right_done", _q0."left_revision""#,
            ),
            (titles, r#"_q0."right_title""#),
        ] {
            assert_eq!(template.mandatory_scope.len(), 1);
            assert!(template.join.is_none());
            for dialect in [Dialect::SqliteHeadless, Dialect::Postgres] {
                let compiled = compile_relational(&template, dialect, false).unwrap();
                let sql = compiled
                    .render_sql_with_tables(dialect.capabilities().placeholder_style, &["tasks"])
                    .unwrap();
                let params = bind_relational_params(&compiled.binds, &params, dialect).unwrap();
                assert!(sql.starts_with(&format!(
                    r#"SELECT {projection} FROM "tasks" AS _q0 WHERE "#
                )));
                assert!(sql.contains(r#"_q0."left_tenant" = "#));
                assert!(sql.contains(r#"NOT (_q0."right_done")"#));
                assert!(sql.contains(r#"_q0."right_id" ASC NULLS FIRST LIMIT"#));
                assert_eq!(params, [Value::I64(42), Value::I64(3)]);
            }
        }
    }

    #[test]
    fn both_restrictions_precede_the_window_for_either_result_shape() {
        let visible = Task::rule(|t| t.id == 17);
        let first = Task::plan().order_by(|t| t.title).take(1);
        let complete = lower(8, Some(&visible), &first.all(), Fetch::All, true).unwrap();
        let scalar = lower(
            8,
            Some(&visible),
            &first.select(|t| t.title).all(),
            Fetch::All,
            false,
        )
        .unwrap();
        for (plan, params) in [complete, scalar] {
            assert_eq!(plan.mandatory_scope.len(), 2);
            for dialect in [Dialect::SqliteHeadless, Dialect::Postgres] {
                let sql = compile_relational(&plan, dialect, false).unwrap();
                assert_eq!(
                    bind_relational_params(&sql.binds, &params, dialect).unwrap(),
                    [Value::I64(8), Value::I64(17), Value::I64(1)]
                );
            }
        }
    }

    #[test]
    fn keyed_reads_preserve_an_unrelated_entity_and_its_key_type() {
        assert_eq!(fields::<Country>().unwrap().1, ["right_code", "right_name"]);
        let (template, params) =
            lower(9, None, &Country::plan().find("BR"), Fetch::First, true).unwrap();
        let dialect = Dialect::Postgres;
        let compiled = compile_relational(&template, dialect, false).unwrap();
        let sql = compiled
            .render_sql_with_tables(dialect.capabilities().placeholder_style, &["countries"])
            .unwrap();
        assert!(sql.starts_with(
            r#"SELECT _q0."right_code", _q0."right_name", _q0."left_revision" FROM "#
        ));
        assert!(sql.contains(r#"_q0."right_code" COLLATE "C") = $2"#));
        assert_eq!(
            bind_relational_params(&compiled.binds, &params, dialect).unwrap(),
            [Value::I64(9), Value::Text("BR".into()), Value::I64(1)]
        );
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
            .zip(layout::<Country>().unwrap().value)
            .collect();
        assert_eq!(
            side::<Country, Currency>("right", &paths),
            Err(Error::Schema)
        );
    }

    #[test]
    fn projected_and_merged_answers_cannot_be_stamped() {
        let title = Task::plan().select(|t| t.title).all();
        assert!(matches!(
            lower(1, None, &title, Fetch::All, true),
            Err(Error::Unsupported)
        ));
        let distinct = Task::plan().distinct().all();
        assert!(matches!(
            lower(1, None, &distinct, Fetch::All, true),
            Err(Error::Unsupported)
        ));
    }

    #[test]
    fn nested_paths_keep_their_origin_even_when_the_leaves_have_the_same_names() {
        #[derive(Queryable)]
        struct Route {
            #[linqr(key)]
            id: i64,
            from: Country,
            to: Option<Country>,
        }
        assert_eq!(
            fields::<Route>().unwrap().1,
            [
                "right_id",
                "right_from_code",
                "right_from_name",
                "right_to_code",
                "right_to_name"
            ]
        );
        assert!(lower(2, None, &Route::plan().find(12), Fetch::First, true).is_ok());
    }

    #[test]
    fn flattened_paths_and_column_overrides_cannot_shadow_another_column() {
        #[derive(Queryable)]
        struct Address {
            #[linqr(key)]
            id: i64,
            country: Country,
            country_code: String,
        }
        #[derive(Queryable)]
        struct Alias {
            #[linqr(key)]
            id: i64,
            #[linqr(note("relational", "column", "LEFT_REVISION"))]
            version: i64,
        }
        assert_eq!(fields::<Address>(), Err(Error::Schema));
        assert_eq!(fields::<Alias>(), Err(Error::Schema));
        assert!(matches!(
            lower(1, None, &Alias::plan().all(), Fetch::All, true),
            Err(Error::Schema)
        ));
    }
}
