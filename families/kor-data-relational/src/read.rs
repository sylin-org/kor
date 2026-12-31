//! Resolve private SQL aliases after the shared managed field mapping.

use crate::Error;
use crate::mapping::check_name;
use kor_data::provider::{Selection, Stored, managed};
use linqr::ir::Scalar;
use linqr::{Fetch, HasKey, Queryable};
use linqr_store::PhysicalTemplate;
use linqr_store::sql::column_name;
use std::collections::HashSet;

fn refusal(error: managed::Error) -> Error {
    match error {
        managed::Error::Schema => Error::Schema,
        managed::Error::Unsupported => Error::Unsupported,
    }
}

// Flattening and column overrides can introduce collisions. SQLite folds
// ASCII case even for quoted column names.
fn check_aliases<T: HasKey>() -> Result<(), Error> {
    let mut names = HashSet::new();
    for column in &Stored::<T>::schema().columns {
        let name = column_name(column);
        check_name(&name)?;
        if !names.insert(name.to_ascii_lowercase()) {
            return Err(Error::Schema);
        }
    }
    Ok(())
}

/// Private metadata aliases and public model aliases, each in decoder order.
pub(crate) fn fields<T: HasKey>() -> Result<(Vec<String>, Vec<String>), Error> {
    let (meta, value) = managed::fields::<T>().map_err(refusal)?;
    check_aliases::<T>()?;
    let schema = Stored::<T>::schema();
    let name = |id| column_name(schema.col(id));
    Ok((
        meta.into_iter().map(name).collect(),
        value.into_iter().map(name).collect(),
    ))
}

pub(crate) fn lower<T: HasKey>(
    tenant: impl Into<Option<i64>>,
    rows: Option<kor_data::provider::Rows>,
    visible: Option<&linqr::Rule<T>>,
    question: &dyn Selection<T>,
    fetch: Fetch,
    tracked: bool,
) -> Result<(PhysicalTemplate, Vec<Scalar>), Error> {
    check_aliases::<T>()?;
    let (plan, params) =
        managed::lower(tenant, rows, visible, question, fetch, tracked).map_err(refusal)?;
    if plan.is_multi_relation() {
        return Err(Error::Unsupported);
    }
    Ok((plan, params))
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
        assert_eq!(meta, ["left_tenant", "left_revision", "left_archived"]);
        assert_eq!(value, ["right_id", "right_title", "right_done"]);
        let open = Task::plan().query(|t| !t.done).order_by(|t| t.id).take(3);
        let rows = lower(42, None, None, &open.all(), Fetch::All, true).unwrap();
        let titles = lower(
            42,
            None,
            None,
            &open.select(|t| t.title).all(),
            Fetch::All,
            false,
        )
        .unwrap();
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
        let complete = lower(8, None, Some(&visible), &first.all(), Fetch::All, true).unwrap();
        let scalar = lower(
            8,
            None,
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
    fn a_narrow_question_adds_only_the_required_membership_and_permission_fields() {
        use kor_data::provider::Rows;
        let visible = Task::rule(|t| t.id == 17);
        let question = Task::plan()
            .order_by(|t| t.title)
            .take(1)
            .select(|t| t.title)
            .all();
        assert_eq!(question.plan().needed_fields(false), [Task::F_TITLE]);
        for rows in [Rows::Live, Rows::Archived, Rows::All] {
            let (plan, _) =
                lower(8, Some(rows), Some(&visible), &question, Fetch::All, false).unwrap();
            let inputs = plan.map_inputs(|_, _, _| ());
            let [input] = inputs.as_slice() else {
                panic!("expected one relation")
            };
            let needed: HashSet<_> = input
                .demanded_columns
                .iter()
                .map(|&i| column_name(&input.schema.columns[i]))
                .collect();
            let mut expected = HashSet::from([
                "left_tenant".to_owned(),
                "right_id".to_owned(),
                "right_title".to_owned(),
            ]);
            if rows != Rows::All {
                expected.insert("left_archived".into());
            }
            assert_eq!(needed, expected);
            assert_eq!(plan.output_types().len(), 1);
        }
    }

    #[test]
    fn keyed_reads_preserve_an_unrelated_entity_and_its_key_type() {
        assert_eq!(fields::<Country>().unwrap().1, ["right_code", "right_name"]);
        let (template, params) = lower(
            9,
            None,
            None,
            &Country::plan().find("BR"),
            Fetch::First,
            true,
        )
        .unwrap();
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
    fn projected_and_merged_answers_cannot_be_stamped() {
        let title = Task::plan().select(|t| t.title).all();
        assert!(matches!(
            lower(1, None, None, &title, Fetch::All, true),
            Err(Error::Unsupported)
        ));
        let distinct = Task::plan().distinct().all();
        assert!(matches!(
            lower(1, None, None, &distinct, Fetch::All, true),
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
        assert!(lower(2, None, None, &Route::plan().find(12), Fetch::First, true).is_ok());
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
            lower(1, None, None, &Alias::plan().all(), Fetch::All, true),
            Err(Error::Schema)
        ));
    }
}
