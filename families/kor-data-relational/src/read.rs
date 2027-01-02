//! Check the SQL compiler against the original entity.
use crate::{Dialect, Value};
use kor_data::provider::managed::{Error, Lowered, lower};
use linqr::{Fetch, Queryable};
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
fn visibility_precedes_the_window_and_only_model_fields_are_projected() {
    let open = Task::plan().query(|t| !t.done).order_by(|t| t.id).take(3);
    let visible = Task::rule(|t| t.id == 42);
    let rows = lower((), Some(&visible), open.all().plan(), Fetch::All, true).unwrap();
    let titles = lower(
        (),
        Some(&visible),
        open.select(|t| t.title).all().plan(),
        Fetch::All,
        false,
    )
    .unwrap();
    for (
        Lowered {
            plan: template,
            params,
            ..
        },
        projection,
    ) in [
        (rows, r#"_q0."id", _q0."title", _q0."done""#),
        (titles, r#"_q0."title""#),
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
            assert!(sql.contains(r#"_q0."id" = "#));
            assert!(sql.contains(r#"NOT (_q0."done")"#));
            assert!(sql.contains(r#"_q0."id" ASC NULLS FIRST LIMIT"#));
            assert_eq!(params, [Value::I64(42), Value::I64(3)]);
        }
    }
}

#[test]
fn keyed_reads_preserve_an_unrelated_entity_and_its_key_type() {
    let Lowered {
        plan: template,
        params,
        ..
    } = lower(
        (),
        None,
        Country::plan().find("BR").plan(),
        Fetch::First,
        true,
    )
    .unwrap();
    let dialect = Dialect::Postgres;
    let compiled = compile_relational(&template, dialect, false).unwrap();
    let sql = compiled
        .render_sql_with_tables(dialect.capabilities().placeholder_style, &["countries"])
        .unwrap();
    assert!(sql.starts_with(r#"SELECT _q0."code", _q0."name" FROM "#));
    assert!(sql.contains(r#"_q0."code" COLLATE "C") = $1"#));
    assert_eq!(
        bind_relational_params(&compiled.binds, &params, dialect).unwrap(),
        [Value::Text("BR".into()), Value::I64(1)]
    );
}

#[test]
fn projected_and_merged_answers_cannot_be_whole_records() {
    let title = Task::plan().select(|t| t.title).all();
    assert!(matches!(
        lower((), None, title.plan(), Fetch::All, true),
        Err(Error::Unsupported)
    ));
    let distinct = Task::plan().distinct().all();
    assert!(matches!(
        lower((), None, distinct.plan(), Fetch::All, true),
        Err(Error::Unsupported)
    ));
}
